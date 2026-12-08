use crate::{
    core::{
        db::{configured_cache_limit_mb, open_manifest, DbState},
        paths::{cache_directory, image_extension, library_photo_path, modified_at, worker_count},
    },
    models::{CacheStatus, PreviewFailure, PreviewSource, ThumbnailVariant},
};
use fast_image_resize as fir;
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ImageDecoder, ImageEncoder,
};
use rayon::{ThreadPool, ThreadPoolBuilder};
use rusqlite::Connection;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock,
    },
    time::SystemTime,
};

#[cfg(target_os = "macos")]
use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const THUMBNAIL_CACHE_LIMIT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
static THUMBNAIL_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static THUMBNAIL_PRUNE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub static THUMBNAIL_POOL: LazyLock<ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(4))
        .thread_name(|index| format!("cadris-thumbnail-{index}"))
        .build()
        .expect("建立 Cadris 縮圖工作池失敗")
});

pub fn thumbnail_path(
    root: &Path,
    relative_path: &str,
    size: u64,
    modified_at: u64,
    variant: ThumbnailVariant,
    profile: &str,
) -> PathBuf {
    let mut hasher = blake3::Hasher::new();
    hasher.update(relative_path.as_bytes());
    hasher.update(b"\0");
    hasher.update(&size.to_le_bytes());
    hasher.update(&modified_at.to_le_bytes());
    hasher.update(variant.cache_key().as_bytes());
    hasher.update(b"\0");
    hasher.update(profile.as_bytes());
    let digest = hasher.finalize();
    let hex = digest.to_hex();
    cache_directory(root).join(format!("{}.{}", &hex[..32], variant.cache_extension()))
}

fn thumbnail_dimensions(width: u32, height: u32, edge: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= edge {
        return (width, height);
    }
    let scale = edge as f64 / longest as f64;
    (
        (width as f64 * scale).round().max(1.0) as u32,
        (height as f64 * scale).round().max(1.0) as u32,
    )
}

fn resize_for_thumbnail(
    decoded: image::DynamicImage,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<image::DynamicImage, String> {
    let preserve_alpha =
        matches!(variant, ThumbnailVariant::Original) && decoded.color().has_alpha();
    if preserve_alpha {
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        let (thumbnail_width, thumbnail_height) = variant
            .edge(profile)
            .map(|edge| thumbnail_dimensions(width, height, edge))
            .unwrap_or((width, height));
        if (width, height) == (thumbnail_width, thumbnail_height) {
            return Ok(image::DynamicImage::ImageRgba8(rgba));
        }
        let source =
            fir::images::Image::from_vec_u8(width, height, rgba.into_raw(), fir::PixelType::U8x4)
                .map_err(|error| format!("無法準備縮圖像素：{error}"))?;
        let mut target =
            fir::images::Image::new(thumbnail_width, thumbnail_height, fir::PixelType::U8x4);
        let options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3));
        fir::Resizer::new()
            .resize(&source, &mut target, &options)
            .map_err(|error| format!("無法縮放縮圖：{error}"))?;
        let image =
            image::RgbaImage::from_raw(thumbnail_width, thumbnail_height, target.into_vec())
                .ok_or_else(|| "無法建立縮放後的縮圖".to_string())?;
        return Ok(image::DynamicImage::ImageRgba8(image));
    }

    let rgb = decoded.to_rgb8();
    let (width, height) = rgb.dimensions();
    let (thumbnail_width, thumbnail_height) = variant
        .edge(profile)
        .map(|edge| thumbnail_dimensions(width, height, edge))
        .unwrap_or((width, height));
    if (width, height) == (thumbnail_width, thumbnail_height) {
        return Ok(image::DynamicImage::ImageRgb8(rgb));
    }
    let source =
        fir::images::Image::from_vec_u8(width, height, rgb.into_raw(), fir::PixelType::U8x3)
            .map_err(|error| format!("無法準備縮圖像素：{error}"))?;
    let mut target =
        fir::images::Image::new(thumbnail_width, thumbnail_height, fir::PixelType::U8x3);
    let options = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3));
    fir::Resizer::new()
        .resize(&source, &mut target, &options)
        .map_err(|error| format!("無法縮放縮圖：{error}"))?;
    let image = image::RgbImage::from_raw(thumbnail_width, thumbnail_height, target.into_vec())
        .ok_or_else(|| "無法建立縮放後的縮圖".to_string())?;
    Ok(image::DynamicImage::ImageRgb8(image))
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

fn write_preview_image(
    decoded: image::DynamicImage,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<bool, String> {
    let thumbnail = resize_for_thumbnail(decoded, variant, profile)?;
    let file =
        fs::File::create(temporary_path).map_err(|error| format!("無法建立縮圖：{error}"))?;
    match variant {
        ThumbnailVariant::Original => {
            PngEncoder::new_with_quality(file, CompressionType::Fast, FilterType::Sub)
                .write_image(
                    thumbnail.as_bytes(),
                    thumbnail.width(),
                    thumbnail.height(),
                    thumbnail.color().into(),
                )
                .map_err(|error| format!("無法寫入原始尺寸預覽：{error}"))?
        }
        ThumbnailVariant::Grid | ThumbnailVariant::Detail => {
            image::codecs::jpeg::JpegEncoder::new_with_quality(file, variant.jpeg_quality(profile))
                .encode_image(&thumbnail)
                .map_err(|error| format!("無法寫入縮圖：{error}"))?
        }
    }
    Ok(true)
}

fn create_rust_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<bool, String> {
    let Ok(reader) = image::ImageReader::open(photo_path) else {
        return Ok(false);
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return Ok(false);
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return Ok(false);
    };
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let Ok(mut decoded) = image::DynamicImage::from_decoder(decoder) else {
        return Ok(false);
    };
    decoded.apply_orientation(orientation);
    write_preview_image(decoded, temporary_path, variant, profile)
}

#[cfg(target_os = "macos")]
fn create_platform_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<bool, String> {
    const SIPS_TIMEOUT: Duration = Duration::from_secs(30);
    let mut command = Command::new("/usr/bin/sips");
    let format = if matches!(variant, ThumbnailVariant::Original) {
        "png"
    } else {
        "jpeg"
    };
    command
        .args(["-s", "format", format])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(edge) = variant.edge(profile) {
        command.args(["-Z", &edge.to_string()]);
    }
    let mut child = command
        .arg(photo_path)
        .arg("--out")
        .arg(temporary_path)
        .spawn()
        .map_err(|error| format!("無法啟動 macOS 影像預覽：{error}"))?;
    let deadline = Instant::now() + SIPS_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success() && temporary_path.is_file()),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("macOS 影像預覽轉換逾時".into());
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("無法等待 macOS 影像預覽：{error}"));
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn create_platform_thumbnail(
    _: &Path,
    _: &Path,
    _: ThumbnailVariant,
    _: &str,
) -> Result<bool, String> {
    Ok(false)
}

pub fn valid_thumbnail_cache(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() || metadata.len() == 0 {
        return false;
    }
    let Ok(reader) = image::ImageReader::open(path) else {
        return false;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return false;
    };
    reader.into_dimensions().is_ok()
}

fn original_image_mime(extension: &str) -> Option<&'static str> {
    match extension {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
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

pub fn touch_thumbnail_cache(path: &Path) {
    let _ = fs::File::open(path).and_then(|file| file.set_modified(SystemTime::now()));
}

pub fn prune_thumbnail_cache(root: &Path, db: Option<&DbState>, protected: Option<&Path>) {
    let cache = cache_directory(root);
    let limit = db
        .and_then(|state| {
            state
                .with_manifest(root, |connection, _| {
                    Ok(configured_cache_limit_mb(connection) * 1024 * 1024)
                })
                .ok()
        })
        .or_else(|| {
            open_manifest(root)
                .ok()
                .map(|connection| configured_cache_limit_mb(&connection) * 1024 * 1024)
        })
        .unwrap_or(THUMBNAIL_CACHE_LIMIT_BYTES);
    prune_thumbnail_cache_to_limit(&cache, limit, protected);
}

pub fn prune_thumbnail_cache_to_limit(cache: &Path, limit_bytes: u64, protected: Option<&Path>) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    let protected = protected.map(Path::to_path_buf);
    let mut files = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let file_name = path.file_name()?.to_str()?;
            if file_name.contains(".tmp.") {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            (metadata.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| matches!(extension.to_str(), Some("jpg" | "png"))))
            .then_some((path, metadata.len(), metadata.modified().ok()))
        })
        .collect::<Vec<_>>();
    let mut total = files.iter().map(|(_, size, _)| *size).sum::<u64>();
    if total <= limit_bytes {
        return;
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    for (path, size, _) in files {
        if total <= limit_bytes {
            break;
        }
        if protected.as_ref().is_some_and(|value| value == &path) {
            continue;
        }
        if fs::remove_file(path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

pub fn build_thumbnail(
    root: &Path,
    relative_path: &str,
    variant: ThumbnailVariant,
    profile: &str,
    cache_only: bool,
    db: Option<&DbState>,
) -> Result<Option<String>, String> {
    let photo_path = library_photo_path(root, relative_path)?;
    let metadata =
        fs::metadata(&photo_path).map_err(|error| format!("無法讀取影像資料：{error}"))?;
    let cached_path = thumbnail_path(
        root,
        relative_path,
        metadata.len(),
        modified_at(&metadata),
        variant,
        profile,
    );
    if valid_thumbnail_cache(&cached_path) {
        touch_thumbnail_cache(&cached_path);
        return Ok(Some(cached_path.to_string_lossy().into()));
    }
    if cached_path.exists() {
        let _ = fs::remove_file(&cached_path);
    }
    if cache_only {
        return Ok(None);
    }
    let parent = cached_path
        .parent()
        .ok_or_else(|| "無法建立縮圖快取位置".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("無法建立縮圖快取：{error}"))?;
    let temporary_path = temporary_thumbnail_path(&cached_path);
    let created = match create_rust_thumbnail(&photo_path, &temporary_path, variant, profile) {
        Ok(true) => true,
        Ok(false) => {
            match create_platform_thumbnail(&photo_path, &temporary_path, variant, profile) {
                Ok(created) => created,
                Err(error) => {
                    let _ = fs::remove_file(&temporary_path);
                    return Err(error);
                }
            }
        }
        Err(error) => {
            let _ = fs::remove_file(&temporary_path);
            return Err(error);
        }
    };
    if !created {
        let _ = fs::remove_file(&temporary_path);
        return Ok(None);
    }
    if let Err(error) = fs::rename(&temporary_path, &cached_path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(format!("無法完成縮圖快取：{error}"));
    }
    touch_thumbnail_cache(&cached_path);
    if THUMBNAIL_PRUNE_SEQUENCE
        .fetch_add(1, Ordering::Relaxed)
        .is_multiple_of(32)
    {
        prune_thumbnail_cache(root, db, Some(&cached_path));
    }
    Ok(Some(cached_path.to_string_lossy().into()))
}

pub fn cache_status_for(root: &Path, connection: &Connection) -> Result<CacheStatus, String> {
    let mut bytes = 0;
    let mut files = 0;
    if let Ok(entries) = fs::read_dir(cache_directory(root)) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains(".tmp."))
            {
                continue;
            }
            if let Ok(metadata) = entry.metadata() {
                if metadata.is_file() {
                    bytes += metadata.len();
                    files += 1;
                }
            }
        }
    }
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, error, updated_at FROM preview_failures ORDER BY updated_at DESC LIMIT 100",
        )
        .map_err(|error| format!("無法讀取預覽失敗紀錄：{error}"))?;
    let failures = statement
        .query_map([], |row| {
            Ok(PreviewFailure {
                relative_path: row.get(0)?,
                error: row.get(1)?,
                updated_at: row.get(2)?,
            })
        })
        .map_err(|error| format!("無法讀取預覽失敗紀錄：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("無法讀取預覽失敗紀錄：{error}"))?;
    Ok(CacheStatus {
        bytes,
        files,
        limit_mb: configured_cache_limit_mb(connection),
        available_bytes: fs2::available_space(root).ok(),
        failures,
    })
}
