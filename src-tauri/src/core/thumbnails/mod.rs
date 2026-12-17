mod cache;
mod decode;
mod raw_preview;

pub use cache::{
    cache_mime_for_path, cache_status_from_disk, has_cached_thumbnail,
    prune_thumbnail_cache_to_limit, resolve_cached_thumbnail_path, scan_cache_directory,
    thumbnail_path, touch_thumbnail_cache, valid_thumbnail_cache,
};
#[cfg(target_os = "macos")]
#[cfg(test)]
pub(crate) use decode::create_macos_imageio_thumbnail;
#[cfg(test)]
pub(crate) use decode::create_rust_thumbnail;
#[cfg(target_os = "windows")]
#[cfg(test)]
pub(crate) use decode::create_windows_wic_thumbnail;
#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
pub(crate) use decode::GeneratedFormat;
pub use raw_preview::extract_embedded_jpeg_preview;
pub(crate) use raw_preview::{read_bounded_exif, read_raw_exif_orientation};

use crate::{
    core::{
        db::DbState,
        paths::{image_extension, library_photo_path, modified_at, worker_count},
        protocol::PreviewState,
    },
    models::{PreviewSource, ThumbnailVariant},
};
use cache::{
    ensure_safe_cache_directory, spawn_background_prune_thumbnail_cache,
    touch_thumbnail_cache_if_stale,
};
use decode::generate_thumbnail_file;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Condvar, LazyLock, Mutex,
    },
};

static THUMBNAIL_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static THUMBNAIL_PRUNE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static FOREGROUND_THUMBNAIL_ACTIVE: AtomicUsize = AtomicUsize::new(0);

static INFLIGHT_THUMBNAILS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Limits concurrent foreground thumbnail tasks without using a Rayon work-stealing pool.
///
/// Running `thumbnail_for` inside a Rayon pool allowed `rawler` / `jxl-oxide` parallel work
/// (which also uses Rayon) to steal another `thumbnail_for` task onto the same thread while an
/// `ImagePermit` was held, causing a permanent nested-permit deadlock on `image_budget`.
struct ThumbnailConcurrencyLimiter {
    limit: usize,
    active: Mutex<usize>,
    available: Condvar,
}

impl ThumbnailConcurrencyLimiter {
    fn new(limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            active: Mutex::new(0),
            available: Condvar::new(),
        }
    }

    fn acquire(&'static self) -> ThumbnailSlotGuard {
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let mut active = self
            .available
            .wait_while(active, |count| *count >= self.limit)
            .unwrap_or_else(|e| e.into_inner());
        *active += 1;
        ThumbnailSlotGuard { limiter: self }
    }
}

pub struct ThumbnailSlotGuard {
    limiter: &'static ThumbnailConcurrencyLimiter,
}

impl Drop for ThumbnailSlotGuard {
    fn drop(&mut self) {
        let mut active = self
            .limiter
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *active = active.saturating_sub(1);
        self.limiter.available.notify_one();
    }
}

static THUMBNAIL_LIMITER: LazyLock<ThumbnailConcurrencyLimiter> =
    LazyLock::new(|| ThumbnailConcurrencyLimiter::new(worker_count(6)));

pub fn acquire_thumbnail_slot() -> ThumbnailSlotGuard {
    THUMBNAIL_LIMITER.acquire()
}

pub fn warmup_worker_count() -> usize {
    worker_count(2)
}

pub struct ForegroundThumbnailGuard;

impl ForegroundThumbnailGuard {
    pub fn enter() -> Self {
        FOREGROUND_THUMBNAIL_ACTIVE.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for ForegroundThumbnailGuard {
    fn drop(&mut self) {
        FOREGROUND_THUMBNAIL_ACTIVE.fetch_sub(1, Ordering::AcqRel);
    }
}

pub fn foreground_thumbnails_active() -> bool {
    FOREGROUND_THUMBNAIL_ACTIVE.load(Ordering::Acquire) > 0
}

struct InflightThumbnailLock {
    key: PathBuf,
    mutex: Arc<Mutex<()>>,
}

impl InflightThumbnailLock {
    fn acquire(path: &Path) -> Self {
        let key = path.to_path_buf();
        let mutex = {
            let mut map = INFLIGHT_THUMBNAILS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            map.entry(key.clone())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        Self { key, mutex }
    }
}

impl Drop for InflightThumbnailLock {
    fn drop(&mut self) {
        if let Ok(mut map) = INFLIGHT_THUMBNAILS.lock() {
            if map.get(&self.key).is_some_and(|entry| {
                Arc::ptr_eq(entry, &self.mutex) && Arc::strong_count(entry) <= 2
            }) {
                map.remove(&self.key);
            }
        }
    }
}

fn temporary_thumbnail_path(cached_path: &Path) -> PathBuf {
    let sequence = THUMBNAIL_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let stem = cached_path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("thumbnail");
    let extension = cached_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("jpg");
    cached_path.with_file_name(format!(
        "{stem}-{}-{sequence}.tmp.{extension}",
        std::process::id()
    ))
}

fn original_image_mime(extension: &str) -> Option<&'static str> {
    match extension {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "avif" => Some("image/avif"),
        "mp4" => Some("video/mp4"),
        "mov" => Some("video/quicktime"),
        _ => None,
    }
}

pub fn original_video_source(
    root: &Path,
    relative_path: &str,
) -> Result<Option<PreviewSource>, String> {
    let photo_path = library_photo_path(root, relative_path)?;
    let Some(extension) = image_extension(&photo_path) else {
        return Ok(None);
    };
    let mime = match extension.as_str() {
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        _ => return Ok(None),
    };
    Ok(Some(PreviewSource {
        path: photo_path,
        mime,
    }))
}

pub fn original_image_source(
    root: &Path,
    relative_path: &str,
) -> Result<Option<PreviewSource>, String> {
    let photo_path = library_photo_path(root, relative_path)?;
    let Some(extension) = image_extension(&photo_path) else {
        return Ok(None);
    };
    let Some(mime) = original_image_mime(&extension) else {
        return Ok(None);
    };
    Ok(Some(PreviewSource {
        path: photo_path,
        mime,
    }))
}

pub fn build_thumbnail(
    root: &Path,
    relative_path: &str,
    variant: ThumbnailVariant,
    profile: &str,
    cache_only: bool,
    db: Option<&DbState>,
) -> Result<Option<String>, String> {
    build_thumbnail_with_refresh(
        root,
        relative_path,
        variant,
        profile,
        cache_only,
        db,
        None,
        false,
    )
}

/// Rebuild only the requested derivative. Keep the old file until the replacement succeeds.
#[allow(clippy::too_many_arguments)]
pub fn build_thumbnail_with_refresh(
    root: &Path,
    relative_path: &str,
    variant: ThumbnailVariant,
    profile: &str,
    cache_only: bool,
    db: Option<&DbState>,
    preview_state: Option<&PreviewState>,
    refresh: bool,
) -> Result<Option<String>, String> {
    let refresh = refresh && !cache_only;
    let photo_path = library_photo_path(root, relative_path)?;
    ensure_safe_cache_directory(root, false)?;
    let metadata =
        fs::metadata(&photo_path).map_err(|error| format!("無法讀取影像資料：{error}"))?;
    let file_size = metadata.len();
    let file_mtime = modified_at(&metadata);
    let cached_path = thumbnail_path(root, relative_path, file_size, file_mtime, variant, profile);
    if !refresh {
        if let Some(existing) = resolve_cached_thumbnail_path(
            root,
            relative_path,
            file_size,
            file_mtime,
            variant,
            profile,
        ) {
            touch_thumbnail_cache_if_stale(&existing);
            return Ok(Some(existing.to_string_lossy().into()));
        }
    }
    if cache_only {
        if cached_path.exists() {
            let _ = fs::remove_file(&cached_path);
        }
        if matches!(variant, ThumbnailVariant::Original) {
            let png_alt = cached_path.with_extension("png");
            if png_alt.exists() {
                let _ = fs::remove_file(&png_alt);
            }
        }
        return Ok(None);
    }

    let inflight = InflightThumbnailLock::acquire(&cached_path);
    let _guard = inflight
        .mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !refresh {
        if let Some(existing) = resolve_cached_thumbnail_path(
            root,
            relative_path,
            file_size,
            file_mtime,
            variant,
            profile,
        ) {
            touch_thumbnail_cache_if_stale(&existing);
            return Ok(Some(existing.to_string_lossy().into()));
        }
    }
    ensure_safe_cache_directory(root, true)?;
    let temporary_path = temporary_thumbnail_path(&cached_path);
    let format = match generate_thumbnail_file(&photo_path, &temporary_path, variant, profile) {
        Ok(Some(format)) => format,
        Ok(None) => {
            let _ = fs::remove_file(&temporary_path);
            return Ok(None);
        }
        Err(error) => {
            let _ = fs::remove_file(&temporary_path);
            return Err(error);
        }
    };
    let final_path = cached_path.with_extension(format.extension());
    if let Err(error) = fs::rename(&temporary_path, &final_path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(format!("無法完成縮圖快取：{error}"));
    }
    if matches!(variant, ThumbnailVariant::Original) {
        let stale_ext = match format {
            decode::GeneratedFormat::Jpeg => "png",
            decode::GeneratedFormat::Png => "jpg",
        };
        let stale_path = cached_path.with_extension(stale_ext);
        if stale_path.exists() {
            let _ = fs::remove_file(&stale_path);
        }
    }
    touch_thumbnail_cache(&final_path);
    if (THUMBNAIL_PRUNE_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1).is_multiple_of(64) {
        spawn_background_prune_thumbnail_cache(root, db, preview_state, &final_path);
    }
    Ok(Some(final_path.to_string_lossy().into()))
}

// Never create a library cache on a card or in the destination being inspected.
pub(crate) fn ingest_grid_preview(
    photo: &Path,
    cache: &Path,
) -> Result<Option<PreviewSource>, String> {
    let tmp = tempfile::Builder::new()
        .suffix(".jpg")
        .tempfile_in(cache)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    let Some(format) = generate_thumbnail_file(photo, &tmp, ThumbnailVariant::Grid, "balanced")?
    else {
        return Ok(None);
    };
    let mime = if format.extension() == "png" {
        "image/png"
    } else {
        "image/jpeg"
    };
    let path = tmp.keep().map_err(|e| e.to_string())?;
    Ok(Some(PreviewSource { path, mime }))
}
