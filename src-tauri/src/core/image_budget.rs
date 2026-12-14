//! Shared admission control for memory-heavy image work across independent pools.
//! This is an estimate, not a cap on process RSS or codec-internal allocations.
use std::sync::{Condvar, Mutex};

const MIB: u64 = 1024 * 1024;
const CAPACITY: u64 = 512 * MIB;
static BUDGET: Budget = Budget::new();

struct Budget {
    admission: Mutex<()>,
    available: Mutex<u64>,
    changed: Condvar,
}

impl Budget {
    const fn new() -> Self {
        Self {
            admission: Mutex::new(()),
            available: Mutex::new(CAPACITY),
            changed: Condvar::new(),
        }
    }

    fn reserve(&self, bytes: u64) -> ImagePermit<'_> {
        // A single large, supported request can run alone.
        // Prevent a stream of small jobs from starving a full-frame request.
        let _turn = self.admission.lock().unwrap_or_else(|e| e.into_inner());
        let bytes = bytes.min(CAPACITY);
        let available = self.available.lock().unwrap_or_else(|e| e.into_inner());
        let mut available = self
            .changed
            .wait_while(available, |free| *free < bytes)
            .unwrap_or_else(|e| e.into_inner());
        *available -= bytes;
        ImagePermit {
            budget: self,
            bytes,
        }
    }
}

/// Hold until the full-size pixel buffers are dropped. Never nest permits.
#[must_use]
pub(crate) struct ImagePermit<'a> {
    budget: &'a Budget,
    bytes: u64,
}

impl Drop for ImagePermit<'_> {
    fn drop(&mut self) {
        *self
            .budget
            .available
            .lock()
            .unwrap_or_else(|e| e.into_inner()) += self.bytes;
        self.budget.changed.notify_all();
    }
}

pub(crate) fn reserve(bytes: u64) -> ImagePermit<'static> {
    BUDGET.reserve(bytes)
}

fn decode_cost((w, h): (u32, u32), bytes: u64) -> Option<u64> {
    // A grayscale input may expand to RGB(A). Orientation can require a second buffer.
    let pixels = u64::from(w) * u64::from(h);
    if pixels == 0 || pixels > CAPACITY / 4 || bytes > CAPACITY {
        return None;
    }
    Some((bytes.max(pixels * 3) * 2).max(8 * MIB))
}

pub(crate) fn decode(
    decoder: impl image::ImageDecoder,
    orientation: image::metadata::Orientation,
) -> Option<(ImagePermit<'static>, image::DynamicImage)> {
    let mut cost = decode_cost(decoder.dimensions(), decoder.total_bytes())?;
    // An upright RGB8 frame reuses its pixel storage. Allow 20% for resize scratch.
    if decoder.color_type() == image::ColorType::Rgb8
        && orientation == image::metadata::Orientation::NoTransforms
    {
        cost = (cost * 3 / 5).max(8 * MIB);
    }
    let permit = reserve(cost);
    let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    Some((permit, image))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_or_oversized_dimensions_before_allocation() {
        assert_eq!(decode_cost((0, 1), 0), None);
        assert_eq!(decode_cost((u32::MAX, u32::MAX), u64::MAX), None);
        assert_eq!(decode_cost((10000, 8000), 640_000_000), None);
        assert_eq!(decode_cost((6000, 4000), 72_000_000), Some(144_000_000));
    }

    #[test]
    fn large_work_waits_for_capacity_and_returns_it() {
        let budget = Budget::new();
        let first = budget.reserve(CAPACITY / 2);
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let _all = budget.reserve(CAPACITY + 1);
                assert_eq!(*budget.available.lock().unwrap(), 0);
            });
            assert_eq!(*budget.available.lock().unwrap(), CAPACITY / 2);
            drop(first);
            worker.join().unwrap();
        });
        assert_eq!(*budget.available.lock().unwrap(), CAPACITY);
    }
}
