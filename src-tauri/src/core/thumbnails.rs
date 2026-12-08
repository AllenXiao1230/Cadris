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
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    io::{BufReader, Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, LazyLock, Mutex,
    },
    thread,
    time::{Duration, SystemTime},
};

#[cfg(target_os = "macos")]
use std::{
    process::{Command, Stdio},
    time::Instant,
};

pub const THUMBNAIL_CACHE_LIMIT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const TOUCH_STALE_INTERVAL: Duration = Duration::from_secs(60);
const ORPHAN_TMP_MAX_AGE: Duration = Duration::from_secs(600);
static BACKGROUND_PRUNE_ACTIVE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static THUMB_RESIZER: RefCell<fir::Resizer> = RefCell::new(fir::Resizer::new());
}
const MAX_EMBEDDED_JPEG_BYTES: usize = 32 * 1024 * 1024;
const RAW_EXTENSIONS: &[&str] = &["dng", "raf", "cr3", "cr2", "nef", "arw", "orf", "rw2"];

static THUMBNAIL_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static THUMBNAIL_PRUNE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static FOREGROUND_THUMBNAIL_ACTIVE: AtomicUsize = AtomicUsize::new(0);

static INFLIGHT_THUMBNAILS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub static THUMBNAIL_POOL: LazyLock<ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(6))
        .thread_name(|index| format!("cadris-thumbnail-{index}"))
        .build()
        .expect("建立 Cadris 縮圖工作池失敗")
});

pub static WARMUP_POOL: LazyLock<ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(2))
        .thread_name(|index| format!("cadris-warmup-{index}"))
        .build()
        .expect("建立 Cadris 縮圖預熱工作池失敗")
});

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

pub fn has_cached_thumbnail(
    root: &Path,
    relative_path: &str,
    size: u64,
    modified_at: u64,
    variant: ThumbnailVariant,
    profile: &str,
) -> bool {
    let path = thumbnail_path(root, relative_path, size, modified_at, variant, profile);
    valid_thumbnail_cache(&path)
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

fn resize_options_for(variant: ThumbnailVariant, profile: &str) -> fir::ResizeOptions {
    let filter = match (variant, profile) {
        (ThumbnailVariant::Grid, "speed") => fir::FilterType::Bilinear,
        (ThumbnailVariant::Grid, "balanced") => fir::FilterType::CatmullRom,
        _ => fir::FilterType::Lanczos3,
    };
    fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(filter))
}

fn resize_for_thumbnail(
    decoded: image::DynamicImage,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<image::DynamicImage, String> {
    let preserve_alpha =
        matches!(variant, ThumbnailVariant::Original) && decoded.color().has_alpha();
    let options = resize_options_for(variant, profile);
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
        THUMB_RESIZER
            .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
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
    THUMB_RESIZER
        .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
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

fn read_u16_endian(bytes: &[u8], little_endian: bool) -> u16 {
    if little_endian {
        u16::from_le_bytes([bytes[0], bytes[1]])
    } else {
        u16::from_be_bytes([bytes[0], bytes[1]])
    }
}

fn read_u32_endian(bytes: &[u8], little_endian: bool) -> u32 {
    if little_endian {
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    } else {
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }
}

fn read_tiff_u32_value(
    file: &mut fs::File,
    field_type: u16,
    count: u32,
    value_bytes: &[u8; 4],
    little_endian: bool,
) -> Option<u32> {
    if count == 0 {
        return None;
    }
    match field_type {
        3 => {
            if count == 1 {
                Some(read_u16_endian(&value_bytes[0..2], little_endian) as u32)
            } else {
                let offset = read_u32_endian(value_bytes, little_endian) as u64;
                file.seek(SeekFrom::Start(offset)).ok()?;
                let mut buf = [0u8; 2];
                file.read_exact(&mut buf).ok()?;
                Some(read_u16_endian(&buf, little_endian) as u32)
            }
        }
        4 => {
            if count == 1 {
                Some(read_u32_endian(value_bytes, little_endian))
            } else {
                let offset = read_u32_endian(value_bytes, little_endian) as u64;
                file.seek(SeekFrom::Start(offset)).ok()?;
                let mut buf = [0u8; 4];
                file.read_exact(&mut buf).ok()?;
                Some(read_u32_endian(&buf, little_endian))
            }
        }
        _ => None,
    }
}

fn read_tiff_u32_values(
    file: &mut fs::File,
    field_type: u16,
    count: u32,
    value_bytes: &[u8; 4],
    little_endian: bool,
) -> Vec<u32> {
    if !matches!(field_type, 4 | 13) || count == 0 || count > 16 {
        return Vec::new();
    }
    if count == 1 {
        return vec![read_u32_endian(value_bytes, little_endian)];
    }
    let offset = read_u32_endian(value_bytes, little_endian) as u64;
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return Vec::new();
    }
    let mut buf = vec![0u8; (count as usize) * 4];
    if file.read_exact(&mut buf).is_err() {
        return Vec::new();
    }
    buf.as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| read_u32_endian(chunk, little_endian))
        .collect()
}

fn collect_tiff_jpeg_ranges(file: &mut fs::File, file_len: u64) -> Vec<(u64, usize)> {
    let mut header = [0u8; 8];
    if file.seek(SeekFrom::Start(0)).is_err() || file.read_exact(&mut header).is_err() {
        return Vec::new();
    }
    let little_endian = match &header[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return Vec::new(),
    };
    let magic = read_u16_endian(&header[2..4], little_endian);
    if !matches!(magic, 42 | 0x0055 | 0x4F52 | 0x5352) {
        return Vec::new();
    }
    let first_ifd = read_u32_endian(&header[4..8], little_endian) as u64;
    let mut pending = vec![first_ifd];
    let mut visited = HashSet::new();
    let mut ranges = Vec::new();

    while let Some(ifd_offset) = pending.pop() {
        if ifd_offset == 0 || ifd_offset >= file_len || !visited.insert(ifd_offset) {
            continue;
        }
        if visited.len() > 24 {
            break;
        }
        if file.seek(SeekFrom::Start(ifd_offset)).is_err() {
            continue;
        }
        let mut count_buf = [0u8; 2];
        if file.read_exact(&mut count_buf).is_err() {
            continue;
        }
        let raw_entry_count = read_u16_endian(&count_buf, little_endian) as usize;
        let entry_count = raw_entry_count.min(256);
        let mut entries_buf = vec![0u8; entry_count * 12];
        if file.read_exact(&mut entries_buf).is_err() {
            continue;
        }
        let next_ifd_offset = ifd_offset
            .saturating_add(2)
            .saturating_add((raw_entry_count as u64).saturating_mul(12));
        let mut next_buf = [0u8; 4];
        if next_ifd_offset + 4 <= file_len
            && file.seek(SeekFrom::Start(next_ifd_offset)).is_ok()
            && file.read_exact(&mut next_buf).is_ok()
        {
            let next_ifd = read_u32_endian(&next_buf, little_endian) as u64;
            if next_ifd > 0 && next_ifd < file_len {
                pending.push(next_ifd);
            }
        }

        let mut jpeg_offset: Option<u64> = None;
        let mut jpeg_length: Option<usize> = None;
        let mut strip_offset: Option<u64> = None;
        let mut strip_length: Option<usize> = None;

        for entry in entries_buf.as_chunks::<12>().0 {
            let tag = read_u16_endian(&entry[0..2], little_endian);
            let field_type = read_u16_endian(&entry[2..4], little_endian);
            let count = read_u32_endian(&entry[4..8], little_endian);
            let value_bytes: [u8; 4] = [entry[8], entry[9], entry[10], entry[11]];

            match tag {
                0x0201 => {
                    jpeg_offset =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(u64::from);
                }
                0x0202 => {
                    jpeg_length =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(|value| value as usize);
                }
                0x0111 if count == 1 => {
                    strip_offset =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(u64::from);
                }
                0x0117 if count == 1 => {
                    strip_length =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(|value| value as usize);
                }
                0x014A => {
                    for sub_ifd in
                        read_tiff_u32_values(file, field_type, count, &value_bytes, little_endian)
                    {
                        pending.push(u64::from(sub_ifd));
                    }
                }
                _ => {}
            }
        }

        for (offset, length) in [(jpeg_offset, jpeg_length), (strip_offset, strip_length)] {
            if let (Some(offset), Some(length)) = (offset, length) {
                if (1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&length)
                    && offset
                        .checked_add(length as u64)
                        .is_some_and(|end| end <= file_len)
                {
                    ranges.push((offset, length));
                }
            }
        }
    }
    ranges
}

fn read_raf_jpeg_range(file: &mut fs::File, file_len: u64) -> Option<(u64, usize)> {
    let mut header = [0u8; 92];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut header).ok()?;
    if &header[0..16] != b"FUJIFILMCCD-RAW " {
        return None;
    }
    let offset = u32::from_be_bytes([header[84], header[85], header[86], header[87]]) as u64;
    let length = u32::from_be_bytes([header[88], header[89], header[90], header[91]]) as usize;
    if !(1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&length) {
        return None;
    }
    offset
        .checked_add(length as u64)
        .filter(|end| *end <= file_len)?;
    Some((offset, length))
}

pub(crate) fn read_raw_exif_orientation(photo_path: &Path) -> Option<image::metadata::Orientation> {
    let file = fs::File::open(photo_path).ok()?;
    let exif = exif::Reader::new()
        .read_from_container(&mut BufReader::with_capacity(64 * 1024, file))
        .ok()?;
    let value = exif
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
        .value
        .get_uint(0)?;
    image::metadata::Orientation::from_exif(value as u8)
}

const CANON_CR3_META_UUID: [u8; 16] = [
    0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x66, 0x36,
];
const CANON_CR3_PRVW_UUID: [u8; 16] = [
    0xEA, 0xF4, 0x2B, 0x5E, 0x1C, 0x98, 0x4B, 0x88, 0xB9, 0xFB, 0xB7, 0xDC, 0x40, 0x6E, 0x4D, 0x16,
];

fn read_isobmff_box_header(
    file: &mut fs::File,
    pos: u64,
    limit: u64,
) -> Option<([u8; 4], u64, u64)> {
    if pos.checked_add(8)? > limit {
        return None;
    }
    file.seek(SeekFrom::Start(pos)).ok()?;
    let mut header = [0u8; 8];
    file.read_exact(&mut header).ok()?;
    let size32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as u64;
    let box_type = [header[4], header[5], header[6], header[7]];
    let (total_size, header_len) = match size32 {
        0 => (limit.checked_sub(pos)?, 8_u64),
        1 => {
            if pos.checked_add(16)? > limit {
                return None;
            }
            let mut ext = [0u8; 8];
            file.read_exact(&mut ext).ok()?;
            (u64::from_be_bytes(ext), 16_u64)
        }
        other => (other, 8_u64),
    };
    if total_size < header_len {
        return None;
    }
    let end = pos.checked_add(total_size)?.min(limit);
    Some((box_type, pos + header_len, end))
}

fn scan_cr3_prvw_box(
    file: &mut fs::File,
    payload_start: u64,
    payload_end: u64,
    ranges: &mut Vec<(u64, usize)>,
) {
    let payload_len = payload_end.saturating_sub(payload_start);
    if payload_len < 32 {
        return;
    }
    let probe_len = payload_len.min(64) as usize;
    if file.seek(SeekFrom::Start(payload_start)).is_err() {
        return;
    }
    let mut probe = vec![0u8; probe_len];
    if file.read_exact(&mut probe).is_err() {
        return;
    }
    if let Some(rel_soi) = probe
        .windows(3)
        .position(|window| window == [0xFF, 0xD8, 0xFF])
    {
        let jpeg_offset = payload_start + rel_soi as u64;
        let jpeg_len = payload_end.saturating_sub(jpeg_offset) as usize;
        if (1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&jpeg_len) {
            ranges.push((jpeg_offset, jpeg_len));
        }
    }
}

fn scan_cr3_stbl_box(
    file: &mut fs::File,
    start: u64,
    end: u64,
    file_len: u64,
    ranges: &mut Vec<(u64, usize)>,
) {
    let mut chunk_offset: Option<u64> = None;
    let mut sample_size: Option<usize> = None;
    let mut pos = start;
    let mut visited = 0_usize;
    while pos < end && visited < 64 {
        visited += 1;
        let Some((box_type, body_start, box_end)) = read_isobmff_box_header(file, pos, end) else {
            break;
        };
        match &box_type {
            b"stco" if box_end.saturating_sub(body_start) >= 12 => {
                if file.seek(SeekFrom::Start(body_start)).is_ok() {
                    let mut buf = [0u8; 12];
                    if file.read_exact(&mut buf).is_ok() {
                        let count = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
                        if count >= 1 {
                            chunk_offset =
                                Some(u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]) as u64);
                        }
                    }
                }
            }
            b"co64" if box_end.saturating_sub(body_start) >= 16 => {
                if file.seek(SeekFrom::Start(body_start)).is_ok() {
                    let mut buf = [0u8; 16];
                    if file.read_exact(&mut buf).is_ok() {
                        let count = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
                        if count >= 1 {
                            chunk_offset = Some(u64::from_be_bytes([
                                buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14],
                                buf[15],
                            ]));
                        }
                    }
                }
            }
            b"stsz"
                if box_end.saturating_sub(body_start) >= 12
                    && file.seek(SeekFrom::Start(body_start)).is_ok() =>
            {
                let mut buf = [0u8; 16];
                let avail = (box_end - body_start).min(16) as usize;
                if file.read_exact(&mut buf[..avail]).is_ok() {
                    let fixed = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
                    if fixed > 0 {
                        sample_size = Some(fixed);
                    } else if avail >= 16 {
                        let count = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]);
                        if count >= 1 {
                            sample_size =
                                Some(u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]])
                                    as usize);
                        }
                    }
                }
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }

    if let (Some(offset), Some(length)) = (chunk_offset, sample_size) {
        if (1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&length)
            && offset
                .checked_add(length as u64)
                .is_some_and(|tail| tail <= file_len)
        {
            ranges.push((offset, length));
        }
    }
}

fn scan_cr3_container(
    file: &mut fs::File,
    start: u64,
    end: u64,
    file_len: u64,
    depth: u8,
    budget: &mut usize,
    ranges: &mut Vec<(u64, usize)>,
) {
    if depth > 8 {
        return;
    }
    let mut pos = start;
    while pos < end && *budget > 0 {
        *budget -= 1;
        let Some((box_type, body_start, box_end)) = read_isobmff_box_header(file, pos, end) else {
            break;
        };
        match &box_type {
            b"PRVW" | b"THMB" => scan_cr3_prvw_box(file, body_start, box_end, ranges),
            b"stbl" => scan_cr3_stbl_box(file, body_start, box_end, file_len, ranges),
            b"moov" | b"trak" | b"mdia" | b"minf" => {
                scan_cr3_container(
                    file,
                    body_start,
                    box_end,
                    file_len,
                    depth + 1,
                    budget,
                    ranges,
                );
            }
            b"uuid"
                if box_end.saturating_sub(body_start) >= 16
                    && file.seek(SeekFrom::Start(body_start)).is_ok() =>
            {
                let mut uuid = [0u8; 16];
                if file.read_exact(&mut uuid).is_ok() {
                    if uuid == CANON_CR3_META_UUID {
                        scan_cr3_container(
                            file,
                            body_start + 16,
                            box_end,
                            file_len,
                            depth + 1,
                            budget,
                            ranges,
                        );
                    } else if uuid == CANON_CR3_PRVW_UUID {
                        scan_cr3_container(
                            file,
                            body_start + 16,
                            box_end,
                            file_len,
                            depth + 1,
                            budget,
                            ranges,
                        );
                        if box_end.saturating_sub(body_start + 24) >= 32 {
                            scan_cr3_container(
                                file,
                                body_start + 24,
                                box_end,
                                file_len,
                                depth + 1,
                                budget,
                                ranges,
                            );
                        }
                    }
                }
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
}

fn collect_cr3_jpeg_ranges(file: &mut fs::File, file_len: u64) -> Option<Vec<(u64, usize)>> {
    if file_len < 24 || file.seek(SeekFrom::Start(0)).is_err() {
        return None;
    }
    let mut head = [0u8; 24];
    file.read_exact(&mut head).ok()?;
    if &head[4..8] != b"ftyp" {
        return None;
    }
    let major = &head[8..12];
    let has_crx = major == b"crx " || head[16..24].windows(4).any(|brand| brand == b"crx ");
    if !has_crx {
        return None;
    }
    let mut ranges = Vec::new();
    let mut budget = 512_usize;
    scan_cr3_container(file, 0, file_len, file_len, 0, &mut budget, &mut ranges);
    Some(ranges)
}

pub fn extract_embedded_jpeg_preview(
    photo_path: &Path,
    min_longest_edge: u32,
    preferred_edge: Option<u32>,
) -> Option<Vec<u8>> {
    let mut file = fs::File::open(photo_path).ok()?;
    let file_len = file.metadata().ok()?.len();
    let mut ranges = Vec::new();
    if let Some(range) = read_raf_jpeg_range(&mut file, file_len) {
        ranges.push(range);
    } else if let Some(cr3_ranges) = collect_cr3_jpeg_ranges(&mut file, file_len) {
        ranges = cr3_ranges;
    } else {
        ranges = collect_tiff_jpeg_ranges(&mut file, file_len);
    }
    if ranges.is_empty() {
        return None;
    }

    // Inspect only JPEG headers (dimensions) via bounded stream so we avoid reading
    // every multi-megabyte embedded preview into RAM before picking a single candidate.
    let mut candidates: Vec<(u32, u64, usize)> = Vec::new();
    for (offset, length) in ranges {
        if file.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        let mut magic = [0u8; 3];
        if file.read_exact(&mut magic).is_err() || magic != [0xFF, 0xD8, 0xFF] {
            continue;
        }
        if file.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        let mut limited = BufReader::new((&mut file).take(length as u64));
        let Ok((width, height)) =
            image::ImageReader::with_format(&mut limited, image::ImageFormat::Jpeg)
                .into_dimensions()
        else {
            continue;
        };
        let longest = width.max(height);
        if longest >= min_longest_edge {
            candidates.push((longest, offset, length));
        }
    }

    if candidates.is_empty() {
        return None;
    }

    // For thumbnails, prefer the smallest embedded JPEG that still meets the target edge
    // so we decode far fewer pixels; otherwise pick the largest available preview.
    let chosen = if let Some(target) = preferred_edge {
        candidates
            .iter()
            .copied()
            .filter(|(longest, _, _)| *longest >= target)
            .min_by_key(|(longest, _, _)| *longest)
    } else {
        None
    }
    .or_else(|| {
        candidates
            .into_iter()
            .max_by_key(|(longest, _, _)| *longest)
    })?;

    let (_, offset, length) = chosen;
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return None;
    }
    let mut bytes = vec![0u8; length];
    if file.read_exact(&mut bytes).is_err() {
        return None;
    }
    Some(bytes)
}

fn create_embedded_raw_thumbnail(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<bool, String> {
    let Some(extension) = image_extension(photo_path) else {
        return Ok(false);
    };
    if !RAW_EXTENSIONS.contains(&extension.as_str()) {
        return Ok(false);
    }
    let min_edge = match variant {
        ThumbnailVariant::Grid => 320,
        ThumbnailVariant::Detail => 900,
        ThumbnailVariant::Original => 1200,
    };
    let Some(bytes) = extract_embedded_jpeg_preview(photo_path, min_edge, variant.edge(profile))
    else {
        return Ok(false);
    };
    let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format() else {
        return Ok(false);
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return Ok(false);
    };
    let orientation = match decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms)
    {
        image::metadata::Orientation::NoTransforms => read_raw_exif_orientation(photo_path)
            .unwrap_or(image::metadata::Orientation::NoTransforms),
        embedded_orientation => embedded_orientation,
    };
    let Ok(mut decoded) = image::DynamicImage::from_decoder(decoder) else {
        return Ok(false);
    };
    decoded.apply_orientation(orientation);
    write_preview_image(decoded, temporary_path, variant, profile)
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
    if !matches!(variant, ThumbnailVariant::Original) {
        command.args([
            "-s",
            "formatOptions",
            &variant.jpeg_quality(profile).to_string(),
        ]);
    }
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
    let mut poll_ms = 5_u64;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success() && temporary_path.is_file()),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("macOS 影像預覽轉換逾時".into());
                }
                thread::sleep(Duration::from_millis(poll_ms));
                poll_ms = (poll_ms + 3).min(20);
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
    if !metadata.is_file() || metadata.len() < 16 {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 8];
    if file.read_exact(&mut magic).is_err() {
        return false;
    }
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("jpg") => magic[0..3] == [0xFF, 0xD8, 0xFF],
        Some("png") => magic == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
        _ => false,
    }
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
    let _ = fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::now()));
}

fn touch_thumbnail_cache_if_stale(path: &Path) {
    let should_touch = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_none_or(|age| age >= TOUCH_STALE_INTERVAL);
    if should_touch {
        touch_thumbnail_cache(path);
    }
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

pub fn prune_thumbnail_cache_to_limit(
    cache: &Path,
    limit_bytes: u64,
    protected: Option<&Path>,
) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(cache) else {
        return Vec::new();
    };
    let protected = protected.map(Path::to_path_buf);
    let now = SystemTime::now();
    let mut files = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let file_name = path.file_name()?.to_str()?;
            let metadata = entry.metadata().ok()?;
            if file_name.contains(".tmp.") {
                if let Ok(modified) = metadata.modified() {
                    if now
                        .duration_since(modified)
                        .is_ok_and(|age| age >= ORPHAN_TMP_MAX_AGE)
                    {
                        let _ = fs::remove_file(&path);
                    }
                }
                return None;
            }
            (metadata.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| matches!(extension.to_str(), Some("jpg" | "png"))))
            .then_some((path, metadata.len(), metadata.modified().ok()))
        })
        .collect::<Vec<_>>();
    let mut total = files.iter().map(|(_, size, _)| *size).sum::<u64>();
    if total <= limit_bytes {
        return Vec::new();
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    let mut removed = Vec::new();
    for (path, size, _) in files {
        if total <= limit_bytes {
            break;
        }
        if protected.as_ref().is_some_and(|value| value == &path) {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
            removed.push(path);
        }
    }
    removed
}

fn spawn_background_prune_thumbnail_cache(root: &Path, db: Option<&DbState>, protected: &Path) {
    if BACKGROUND_PRUNE_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let root = root.to_path_buf();
    let db = db.cloned();
    let protected = protected.to_path_buf();
    if thread::Builder::new()
        .name("cadris-cache-prune".into())
        .spawn(move || {
            prune_thumbnail_cache(&root, db.as_ref(), Some(&protected));
            BACKGROUND_PRUNE_ACTIVE.store(false, Ordering::Release);
        })
        .is_err()
    {
        BACKGROUND_PRUNE_ACTIVE.store(false, Ordering::Release);
    }
}

fn generate_thumbnail_file(
    photo_path: &Path,
    temporary_path: &Path,
    variant: ThumbnailVariant,
    profile: &str,
) -> Result<bool, String> {
    // For RAW grid/detail previews, extract embedded JPEG first (30-100x faster than full RAW demosaic).
    if !matches!(variant, ThumbnailVariant::Original)
        && create_embedded_raw_thumbnail(photo_path, temporary_path, variant, profile)?
    {
        return Ok(true);
    }
    if create_rust_thumbnail(photo_path, temporary_path, variant, profile)? {
        return Ok(true);
    }
    if create_platform_thumbnail(photo_path, temporary_path, variant, profile)? {
        return Ok(true);
    }
    if matches!(variant, ThumbnailVariant::Original) {
        return create_embedded_raw_thumbnail(photo_path, temporary_path, variant, profile);
    }
    Ok(false)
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
        touch_thumbnail_cache_if_stale(&cached_path);
        return Ok(Some(cached_path.to_string_lossy().into()));
    }
    if cache_only {
        if cached_path.exists() {
            let _ = fs::remove_file(&cached_path);
        }
        return Ok(None);
    }

    let inflight = InflightThumbnailLock::acquire(&cached_path);
    let _guard = inflight
        .mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if valid_thumbnail_cache(&cached_path) {
        touch_thumbnail_cache_if_stale(&cached_path);
        return Ok(Some(cached_path.to_string_lossy().into()));
    }
    if cached_path.exists() {
        let _ = fs::remove_file(&cached_path);
    }

    let parent = cached_path
        .parent()
        .ok_or_else(|| "無法建立縮圖快取位置".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("無法建立縮圖快取：{error}"))?;
    let temporary_path = temporary_thumbnail_path(&cached_path);
    let created = match generate_thumbnail_file(&photo_path, &temporary_path, variant, profile) {
        Ok(created) => created,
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
        .is_multiple_of(64)
    {
        spawn_background_prune_thumbnail_cache(root, db, &cached_path);
    }
    Ok(Some(cached_path.to_string_lossy().into()))
}

pub fn scan_cache_directory(root: &Path) -> (u64, usize, Option<u64>) {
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
    (bytes, files, fs2::available_space(root).ok())
}

pub fn cache_status_from_disk(
    bytes: u64,
    files: usize,
    available_bytes: Option<u64>,
    connection: &Connection,
) -> Result<CacheStatus, String> {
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
        available_bytes,
        failures,
    })
}
