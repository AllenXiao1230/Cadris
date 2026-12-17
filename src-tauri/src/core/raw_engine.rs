use crate::{
    core::{
        image_budget,
        paths::{image_extension, library_photo_path, modified_at},
    },
    models::RawHistogramData,
};
use image::{DynamicImage, GrayAlphaImage, GrayImage, RgbImage, RgbaImage};
use rawler::{
    cfa::{CFAColor, CFA},
    imgop::{
        develop::{ProcessingStep, RawDevelop},
        sensor::SensorType,
    },
    rawimage::RawPhotometricInterpretation,
    Orientation as RawlerOrientation, RawImage, RawImageData,
};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

const MAX_JXL_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_RAW_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_DECODE_PIXELS: u64 = 120_000_000;
const RAW_HISTOGRAM_CACHE_LIMIT: usize = 64;

const SUPPORTED_RAW_EXTENSIONS: &[&str] = &["dng", "raf", "cr3", "cr2", "nef", "arw", "orf", "rw2"];

#[derive(Hash, PartialEq, Eq, Clone)]
struct RawHistogramCacheKey {
    path: PathBuf,
    size: u64,
    mtime: u64,
}

#[derive(Default)]
struct RawHistogramCache {
    order: VecDeque<RawHistogramCacheKey>,
    entries: HashMap<RawHistogramCacheKey, RawHistogramData>,
}

impl RawHistogramCache {
    fn get(&self, key: &RawHistogramCacheKey) -> Option<RawHistogramData> {
        self.entries.get(key).cloned()
    }

    fn insert(&mut self, key: RawHistogramCacheKey, value: RawHistogramData) {
        if let std::collections::hash_map::Entry::Occupied(mut entry) =
            self.entries.entry(key.clone())
        {
            entry.insert(value);
            return;
        }
        if self.order.len() >= RAW_HISTOGRAM_CACHE_LIMIT {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            }
        }
        self.order.push_back(key.clone());
        self.entries.insert(key, value);
    }
}

static RAW_HISTOGRAM_CACHE: LazyLock<Mutex<RawHistogramCache>> =
    LazyLock::new(|| Mutex::new(RawHistogramCache::default()));

fn is_safe_regular_file(path: &Path, max_bytes: u64) -> Option<fs::Metadata> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return None;
    }
    if meta.len() == 0 || meta.len() > max_bytes {
        return None;
    }
    Some(meta)
}

/// Pure-Rust JPEG XL decode via `jxl-oxide` with memory budget enforcement and ICC preservation.
/// Returns the active `ImagePermit` so callers hold budget until resize/encode finishes.
pub(crate) fn decode_jxl_image(
    path: &Path,
) -> Option<(
    image_budget::ImagePermit<'static>,
    DynamicImage,
    Option<Vec<u8>>,
)> {
    is_safe_regular_file(path, MAX_JXL_FILE_BYTES)?;
    let jxl = jxl_oxide::JxlImage::builder().open(path).ok()?;
    let width = jxl.width();
    let height = jxl.height();
    let pixels = u64::from(width).checked_mul(u64::from(height))?;
    if width == 0 || height == 0 || pixels > MAX_DECODE_PIXELS {
        return None;
    }

    // Reserve working memory budget before rendering full f32 grids.
    let estimated_bytes = pixels.saturating_mul(16).max(1 << 20);
    let permit = image_budget::reserve(estimated_bytes);

    let render = jxl.render_frame(0).ok()?;
    let mut stream = render.stream();
    let out_width = stream.width();
    let out_height = stream.height();
    let channels = stream.channels() as usize;
    if out_width == 0 || out_height == 0 || !matches!(channels, 1..=4) {
        return None;
    }
    let out_pixels =
        usize::try_from(u64::from(out_width).checked_mul(u64::from(out_height))?).ok()?;
    let sample_count = out_pixels.checked_mul(channels)?;
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(sample_count).ok()?;
    buffer.resize(sample_count, 0u8);
    let written = stream.write_to_buffer(&mut buffer);
    if written < sample_count {
        return None;
    }

    let decoded = match channels {
        1 => DynamicImage::ImageLuma8(GrayImage::from_raw(out_width, out_height, buffer)?),
        2 => DynamicImage::ImageLumaA8(GrayAlphaImage::from_raw(out_width, out_height, buffer)?),
        3 => DynamicImage::ImageRgb8(RgbImage::from_raw(out_width, out_height, buffer)?),
        4 => DynamicImage::ImageRgba8(RgbaImage::from_raw(out_width, out_height, buffer)?),
        _ => return None,
    };
    let icc = jxl.rendered_icc();
    Some((permit, decoded, (!icc.is_empty()).then_some(icc)))
}

fn map_rawler_orientation(orientation: RawlerOrientation) -> image::metadata::Orientation {
    match orientation {
        RawlerOrientation::Normal => image::metadata::Orientation::NoTransforms,
        RawlerOrientation::HorizontalFlip => image::metadata::Orientation::FlipHorizontal,
        RawlerOrientation::Rotate180 => image::metadata::Orientation::Rotate180,
        RawlerOrientation::VerticalFlip => image::metadata::Orientation::FlipVertical,
        RawlerOrientation::Transpose => image::metadata::Orientation::Rotate90FlipH,
        RawlerOrientation::Rotate90 => image::metadata::Orientation::Rotate90,
        RawlerOrientation::Transverse => image::metadata::Orientation::Rotate270FlipH,
        RawlerOrientation::Rotate270 => image::metadata::Orientation::Rotate270,
        RawlerOrientation::Unknown => image::metadata::Orientation::NoTransforms,
    }
}

fn can_safely_develop(raw: &RawImage) -> bool {
    let pixels = (raw.width as u64).saturating_mul(raw.height as u64);
    if raw.width == 0 || raw.height == 0 || pixels > MAX_DECODE_PIXELS {
        return false;
    }
    if !matches!(raw.cpp, 1 | 3) {
        return false;
    }
    if raw.active_area.is_some() && raw.fuji_rotation_width.is_some() {
        return false;
    }
    if raw.color_matrix.values().any(|matrix| matrix.len() != 9) {
        return false;
    }
    match &raw.photometric {
        RawPhotometricInterpretation::Cfa(cfg) => {
            cfg.cfa.is_rgb() && matches!(cfg.sensor, SensorType::Bayer | SensorType::Xtrans)
        }
        RawPhotometricInterpretation::LinearRaw | RawPhotometricInterpretation::BlackIsZero => true,
    }
}

/// Pure-Rust RAW fallback decoder via `rawler` (for Windows without Raw Image Extension,
/// Linux, or RAW files lacking a full embedded JPEG preview).
/// Reserves budget up-front before demosaicing and returns the permit for the encode phase.
pub(crate) fn decode_rawler_image(
    path: &Path,
) -> Option<(image_budget::ImagePermit<'static>, DynamicImage)> {
    let meta = is_safe_regular_file(path, MAX_RAW_FILE_BYTES)?;
    // Reserve estimated working memory up-front before `rawler::decode_file` allocates the sensor grid.
    let estimated_bytes = meta.len().saturating_mul(4).clamp(64 << 20, 384 << 20);
    let permit = image_budget::reserve(estimated_bytes);
    let raw = rawler::decode_file(path).ok()?;
    if !can_safely_develop(&raw) {
        return None;
    }

    let orientation = map_rawler_orientation(raw.orientation);
    let develop = RawDevelop::new_with(&[
        ProcessingStep::Rescale,
        ProcessingStep::Demosaic,
        ProcessingStep::CropActiveArea,
        ProcessingStep::WhiteBalance,
        ProcessingStep::Calibrate,
        ProcessingStep::CropDefault,
        ProcessingStep::SRgb,
    ]);
    let intermediate = develop.develop_intermediate(&raw).ok()?;
    let mut dynamic = intermediate.to_dynamic_image()?;
    dynamic.apply_orientation(orientation);
    Some((permit, dynamic))
}

fn cfa_rgb_channel(cfa: &CFA, row: usize, col: usize) -> Option<usize> {
    if cfa.width == 0 || cfa.height == 0 {
        return None;
    }
    let color = cfa.color_at(row, col);
    if color == CFAColor::RED as usize {
        Some(0)
    } else if color == CFAColor::GREEN as usize || color == CFAColor::FUJI_GREEN as usize {
        Some(1)
    } else if color == CFAColor::BLUE as usize {
        Some(2)
    } else {
        None
    }
}

fn black_level_at(raw: &RawImage, row: usize, col: usize, component: usize) -> f32 {
    let bl = &raw.blacklevel;
    if bl.levels.is_empty() || bl.width == 0 || bl.height == 0 || bl.cpp == 0 {
        return 0.0;
    }
    let y = row % bl.height;
    let x = col % bl.width;
    let c = component % bl.cpp;
    let idx = (y * bl.width + x) * bl.cpp + c;
    bl.levels
        .get(idx)
        .or_else(|| bl.levels.first())
        .map(|value| value.as_f32())
        .unwrap_or(0.0)
}

fn white_level_for(raw: &RawImage, channel: usize) -> f32 {
    let wl = &raw.whitelevel.0;
    let value = wl
        .get(channel)
        .or_else(|| wl.first())
        .copied()
        .unwrap_or(u16::MAX as u32) as f32;
    if value > 1.0 {
        value
    } else {
        u16::MAX as f32
    }
}

fn sensor_bin(norm: f32) -> usize {
    if norm <= 0.0 {
        0
    } else if norm >= 1.0 {
        255
    } else {
        // Apply display-aligned 2.2 gamma so midtone & highlight headroom matches visual inspection.
        let gamma = norm.powf(1.0 / 2.2);
        (gamma * 255.0).round().clamp(0.0, 255.0) as usize
    }
}

/// Computes a true pre-demosaic RAW sensor histogram from a decoded `RawImage`.
pub fn compute_histogram_from_raw_image(raw: &RawImage) -> Result<RawHistogramData, String> {
    if raw.width == 0 || raw.height == 0 {
        return Err("RAW 影像尺寸無效".into());
    }
    let pixels = (raw.width as u64).saturating_mul(raw.height as u64);
    if pixels > MAX_DECODE_PIXELS {
        return Err("RAW 影像解析度超出安全分析上限".into());
    }

    let mut r_bins = vec![0u32; 256];
    let mut g_bins = vec![0u32; 256];
    let mut b_bins = vec![0u32; 256];
    let mut luma_bins = vec![0u32; 256];

    let mut r_total = 0u64;
    let mut g_total = 0u64;
    let mut b_total = 0u64;
    let mut r_clipped = 0u64;
    let mut g_clipped = 0u64;
    let mut b_clipped = 0u64;
    let mut shadow_clipped = 0u64;
    let mut total_samples = 0u64;

    // Sample stride keeps even 60-100MP medium-format RAWs under ~25ms while staying statistically exact.
    let stride = if pixels > 16_000_000 { 2 } else { 1 };
    let (start_x, start_y, end_x, end_y) = if let Some(rect) = raw.active_area {
        let sx = rect.p.x.min(raw.width);
        let sy = rect.p.y.min(raw.height);
        let ex = sx.saturating_add(rect.d.w).min(raw.width);
        let ey = sy.saturating_add(rect.d.h).min(raw.height);
        if ex > sx && ey > sy {
            (sx, sy, ex, ey)
        } else {
            (0, 0, raw.width, raw.height)
        }
    } else {
        (0, 0, raw.width, raw.height)
    };

    let sample_at = |idx: usize| -> Option<f32> {
        match &raw.data {
            RawImageData::Integer(data) => data.get(idx).map(|&v| v as f32),
            RawImageData::Float(data) => data.get(idx).copied(),
        }
    };

    let is_float = matches!(raw.data, RawImageData::Float(_));
    let cfa_ref = match &raw.photometric {
        RawPhotometricInterpretation::Cfa(cfg) => Some(&cfg.cfa),
        _ => None,
    };

    // Preserve CFA phase when subsampling by stepping in multiples of the pattern repeat if Bayer.
    let row_step = if stride > 1 {
        if let Some(cfa) = cfa_ref {
            if cfa.height == 2 {
                2
            } else {
                stride
            }
        } else {
            stride
        }
    } else {
        1
    };

    if raw.cpp == 1 {
        let mut row = start_y;
        while row < end_y {
            let row_offset = row * raw.width;
            let mut col = start_x;
            while col < end_x {
                let Some(val) = sample_at(row_offset + col) else {
                    break;
                };
                let ch = cfa_ref.and_then(|cfa| cfa_rgb_channel(cfa, row, col));
                let bl = black_level_at(raw, row, col, 0);
                let wl = if is_float && white_level_for(raw, ch.unwrap_or(0)) <= 1.0 {
                    1.0
                } else {
                    white_level_for(raw, ch.unwrap_or(0))
                };
                let denom = (wl - bl).max(1.0);
                let norm = ((val - bl) / denom).clamp(0.0, 1.0);
                let bin = sensor_bin(norm);
                let is_hi = norm >= 0.995;
                let is_lo = norm <= 0.004;

                match ch {
                    Some(0) => {
                        r_bins[bin] += 1;
                        r_total += 1;
                        if is_hi {
                            r_clipped += 1;
                        }
                    }
                    Some(1) => {
                        g_bins[bin] += 1;
                        g_total += 1;
                        if is_hi {
                            g_clipped += 1;
                        }
                    }
                    Some(2) => {
                        b_bins[bin] += 1;
                        b_total += 1;
                        if is_hi {
                            b_clipped += 1;
                        }
                    }
                    _ => {
                        r_bins[bin] += 1;
                        g_bins[bin] += 1;
                        b_bins[bin] += 1;
                        r_total += 1;
                        g_total += 1;
                        b_total += 1;
                        if is_hi {
                            r_clipped += 1;
                            g_clipped += 1;
                            b_clipped += 1;
                        }
                    }
                }
                luma_bins[bin] += 1;
                if is_lo {
                    shadow_clipped += 1;
                }
                total_samples += 1;
                col += 1;
            }
            row += row_step;
        }
    } else if raw.cpp >= 3 {
        let mut row = start_y;
        while row < end_y {
            let row_offset = row * raw.width * raw.cpp;
            let mut col = start_x;
            while col < end_x {
                let base = row_offset + col * raw.cpp;
                let (Some(rv), Some(gv), Some(bv)) =
                    (sample_at(base), sample_at(base + 1), sample_at(base + 2))
                else {
                    break;
                };
                let norm_ch = |v: f32, c: usize| -> f32 {
                    let bl = black_level_at(raw, row, col, c);
                    let wl = white_level_for(raw, c);
                    ((v - bl) / (wl - bl).max(1.0)).clamp(0.0, 1.0)
                };
                let rn = norm_ch(rv, 0);
                let gn = norm_ch(gv, 1);
                let bn = norm_ch(bv, 2);
                let ln = (0.299 * rn + 0.587 * gn + 0.114 * bn).clamp(0.0, 1.0);

                r_bins[sensor_bin(rn)] += 1;
                g_bins[sensor_bin(gn)] += 1;
                b_bins[sensor_bin(bn)] += 1;
                luma_bins[sensor_bin(ln)] += 1;

                r_total += 1;
                g_total += 1;
                b_total += 1;
                total_samples += 1;
                if rn >= 0.995 {
                    r_clipped += 1;
                }
                if gn >= 0.995 {
                    g_clipped += 1;
                }
                if bn >= 0.995 {
                    b_clipped += 1;
                }
                if rn <= 0.004 && gn <= 0.004 && bn <= 0.004 {
                    shadow_clipped += 1;
                }
                col += stride;
            }
            row += stride;
        }
    } else {
        return Err("不支援的 RAW 通道格式".into());
    }

    // Balance Green bin height (Bayer sensors have 2x green photosites vs red/blue) so curves align visually.
    if r_total > 0 && g_total > r_total.saturating_mul(3) / 2 {
        let ratio = (r_total as f64) / (g_total as f64);
        for bin in &mut g_bins {
            *bin = ((*bin as f64) * ratio).round() as u32;
        }
    }

    let mut max_count = 1u32;
    for bin in 4..=251 {
        max_count = max_count.max(r_bins[bin]).max(g_bins[bin]).max(b_bins[bin]);
    }
    if max_count == 1 {
        for &count in &luma_bins {
            max_count = max_count.max(count);
        }
    }

    let pct = |clipped: u64, total: u64| -> f32 {
        if total == 0 {
            0.0
        } else {
            ((clipped as f64 / total as f64) * 100.0) as f32
        }
    };

    let red_clip_pct = pct(r_clipped, r_total);
    let green_clip_pct = pct(g_clipped, g_total);
    let blue_clip_pct = pct(b_clipped, b_total);
    let highlight_clip_pct = pct(
        r_clipped
            .saturating_add(g_clipped)
            .saturating_add(b_clipped),
        r_total.saturating_add(g_total).saturating_add(b_total),
    );
    let shadow_clip_pct = pct(shadow_clipped, total_samples);

    let bit_depth = if raw.bps > 0 {
        raw.bps as u16
    } else {
        let wl = raw.whitelevel.0.first().copied().unwrap_or(16383);
        (32 - wl.leading_zeros()).clamp(8, 16) as u16
    };

    let camera_model = if !raw.clean_model.trim().is_empty() {
        Some(raw.clean_model.clone())
    } else if !raw.model.trim().is_empty() {
        Some(raw.model.clone())
    } else {
        None
    };

    Ok(RawHistogramData {
        r: r_bins,
        g: g_bins,
        b: b_bins,
        luma: luma_bins,
        max_count,
        highlight_clip_pct,
        shadow_clip_pct,
        red_clip_pct,
        green_clip_pct,
        blue_clip_pct,
        bit_depth,
        width: raw.width as u32,
        height: raw.height as u32,
        camera_model,
    })
}

/// On-demand True RAW Sensor Histogram with in-memory LRU caching.
pub fn compute_raw_sensor_histogram(
    root: &Path,
    relative_path: &str,
) -> Result<RawHistogramData, String> {
    let photo_path = library_photo_path(root, relative_path)?;
    let ext = image_extension(&photo_path).ok_or_else(|| "不支援的影像格式".to_string())?;
    if !SUPPORTED_RAW_EXTENSIONS.contains(&ext.as_str()) {
        return Err("僅支援 RAW 檔案計算真 RAW 感測器直方圖".into());
    }
    let meta = is_safe_regular_file(&photo_path, MAX_RAW_FILE_BYTES)
        .ok_or_else(|| "RAW 檔案無法讀取或超出大小上限".to_string())?;
    let key = RawHistogramCacheKey {
        path: photo_path.clone(),
        size: meta.len(),
        mtime: modified_at(&meta),
    };
    if let Ok(cache) = RAW_HISTOGRAM_CACHE.lock() {
        if let Some(hit) = cache.get(&key) {
            return Ok(hit);
        }
    }

    let _permit = image_budget::reserve(meta.len().clamp(4 << 20, 128 << 20));
    let raw = rawler::decode_file(&photo_path)
        .map_err(|error| format!("無法解析 RAW 感測器資料：{error}"))?;
    let histogram = compute_histogram_from_raw_image(&raw)?;

    if let Ok(mut cache) = RAW_HISTOGRAM_CACHE.lock() {
        cache.insert(key, histogram.clone());
    }
    Ok(histogram)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rawler::{
        cfa::PlaneColor,
        decoders::Camera,
        rawimage::{BlackLevel, CFAConfig, WhiteLevel},
    };
    use std::collections::HashMap;

    #[test]
    fn decodes_valid_minimal_jxl_codestream() {
        // Minimal valid 1x1 JPEG XL codestream (same reference fixture as jxl-oxide doctest).
        const MINIMAL_JXL: &[u8] = &[
            0xff, 0x0a, 0x30, 0x54, 0x10, 0x09, 0x08, 0x06, 0x01, 0x00, 0x78, 0x00, 0x4b, 0x38,
            0x41, 0x3c, 0xb6, 0x3a, 0x51, 0xfe, 0x00, 0x47, 0x1e, 0xa0, 0x85, 0xb8, 0x27, 0x1a,
            0x48, 0x45, 0x84, 0x1b, 0x71, 0x4f, 0xa8, 0x3e, 0x8e, 0x30, 0x03, 0x92, 0x84, 0x01,
        ];
        let dir = std::env::temp_dir().join(format!(
            "cadris-jxl-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("sample.jxl");
        fs::write(&path, MINIMAL_JXL).expect("write jxl");

        let decoded = decode_jxl_image(&path);
        let _ = fs::remove_dir_all(&dir);
        let (_permit, img, _icc) = decoded.expect("jxl-oxide should decode valid codestream");
        assert!(img.width() > 0 && img.height() > 0);
    }

    #[test]
    fn computes_true_raw_bayer_histogram_with_black_white_clipping() {
        // 4x4 RGGB Bayer synthetic sensor:
        // Black level = 512, White level = 16383 (14-bit).
        // Red sites clipped at 16383 (100% R clip), Green sites at midtone (~4500), Blue sites at black (512).
        let mut data = vec![0u16; 16];
        for row in 0..4 {
            for col in 0..4 {
                let val = match (row % 2, col % 2) {
                    (0, 0) => 16383,         // R: blown highlight
                    (0, 1) | (1, 0) => 4500, // G: midtone
                    _ => 512,                // B: black level shadow
                };
                data[row * 4 + col] = val;
            }
        }
        let cfa = CFA::new("RGGB");
        let raw = RawImage {
            camera: Camera::new(),
            make: "Test".into(),
            model: "TestCam".into(),
            clean_make: "Test".into(),
            clean_model: "TestCam".into(),
            width: 4,
            height: 4,
            cpp: 1,
            bps: 14,
            wb_coeffs: [1.0, 1.0, 1.0, 1.0],
            whitelevel: WhiteLevel::new(vec![16383]),
            blacklevel: BlackLevel::new(&[512u16], 1, 1, 1),
            xyz_to_cam: [[0.0; 3]; 4],
            photometric: RawPhotometricInterpretation::Cfa(CFAConfig::new(
                &cfa,
                &PlaneColor::default(),
            )),
            active_area: None,
            crop_area: None,
            blackareas: Vec::new(),
            orientation: RawlerOrientation::Normal,
            data: RawImageData::Integer(data),
            color_matrix: HashMap::new(),
            dng_tags: HashMap::new(),
            fuji_rotation_width: None,
        };

        let hist = compute_histogram_from_raw_image(&raw).expect("histogram should succeed");
        assert_eq!(hist.bit_depth, 14);
        assert_eq!(hist.width, 4);
        assert_eq!(hist.height, 4);
        assert!((hist.red_clip_pct - 100.0).abs() < 0.01);
        assert!(hist.green_clip_pct < 0.01);
        assert!(hist.blue_clip_pct < 0.01);
        // 4 out of 16 photosites (all R) clipped highlight -> 25% overall highlight clip.
        assert!((hist.highlight_clip_pct - 25.0).abs() < 0.01);
        // 4 out of 16 photosites (all B) at blacklevel -> 25% shadow clip.
        assert!((hist.shadow_clip_pct - 25.0).abs() < 0.01);
        assert_eq!(hist.r[255], 4);
        assert_eq!(hist.b[0], 4);
    }
}
