use crate::{core::paths::worker_count, models::PreviewSource};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::{
    collections::{hash_map::RandomState, BTreeMap, HashMap, HashSet},
    fs,
    hash::{BuildHasher, Hasher},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::http;

pub const PREVIEW_SOURCE_LIMIT: usize = 16_384;
static PREVIEW_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static PREVIEW_NONCE: LazyLock<[u8; 16]> = LazyLock::new(|| {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    // RandomState draws OS CSPRNG entropy per instance; mix two instances with process context.
    let entropy_a = RandomState::new().build_hasher().finish();
    let entropy_b = RandomState::new().build_hasher().finish();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&entropy_a.to_le_bytes());
    hasher.update(&entropy_b.to_le_bytes());
    hasher.update(&std::process::id().to_le_bytes());
    hasher.update(&nanos.to_le_bytes());
    let hash = hasher.finalize();
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&hash.as_bytes()[..16]);
    nonce
});

pub static PROTOCOL_POOL: LazyLock<ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(4))
        .thread_name(|index| format!("cadris-protocol-{index}"))
        .build()
        .expect("建立 Cadris 預覽協定工作池失敗")
});

#[derive(Clone, Default)]
pub struct PreviewState {
    entries: Arc<Mutex<PreviewEntries>>,
}

#[derive(Default)]
struct PreviewEntries {
    sources: HashMap<String, PreviewSource>,
    by_source: HashMap<(PathBuf, &'static str), u64>,
    order: BTreeMap<u64, String>,
}

pub fn preview_url(token: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        format!("http://cadris-photo.localhost/{token}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        format!("cadris-photo://localhost/{token}")
    }
}

pub fn register_preview_source(
    state: &PreviewState,
    source: PreviewSource,
) -> Result<String, String> {
    let metadata = fs::metadata(&source.path).map_err(|_| "預覽影像已不存在")?;
    let max_bytes = if source.mime.starts_with("video/") {
        MAX_VIDEO_PREVIEW_BYTES
    } else {
        MAX_PREVIEW_BYTES
    };
    if metadata.len() > max_bytes {
        return Err("媒體檔案過大，無法載入預覽".into());
    }
    if !metadata.is_file() {
        return Err("預覽影像已不存在".into());
    }
    let mut entries = state
        .entries
        .lock()
        .map_err(|_| "無法更新預覽來源".to_string())?;
    let seq = PREVIEW_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let source_key = (source.path.clone(), source.mime);
    if let Some(previous) = entries.by_source.insert(source_key, seq) {
        if let Some(token) = entries.order.remove(&previous) {
            let url = preview_url(&token);
            entries.order.insert(seq, token);
            return Ok(url);
        }
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(&*PREVIEW_NONCE);
    hasher.update(&seq.to_le_bytes());
    let digest = hasher.finalize().to_hex();
    let token = format!("{}-{seq:x}", &digest[..16]);
    entries.sources.insert(token.clone(), source);
    entries.order.insert(seq, token.clone());
    if entries.order.len() > PREVIEW_SOURCE_LIMIT {
        if let Some((_, expired)) = entries.order.pop_first() {
            if let Some(removed) = entries.sources.remove(&expired) {
                entries.by_source.remove(&(removed.path, removed.mime));
            }
        }
    }
    Ok(preview_url(&token))
}

pub fn preview_source_for_token(state: &PreviewState, token: &str) -> Option<PreviewSource> {
    state.entries.lock().ok()?.sources.get(token).cloned()
}

impl PreviewEntries {
    fn retain_paths(&mut self, keep: impl Fn(&Path) -> bool) {
        self.by_source.retain(|(path, _), seq| {
            if keep(path) {
                return true;
            }
            if let Some(token) = self.order.remove(seq) {
                self.sources.remove(&token);
            }
            false
        });
    }
}

pub fn evict_preview_paths(state: &PreviewState, paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    let removed: HashSet<_> = paths.iter().map(PathBuf::as_path).collect();
    if let Ok(mut entries) = state.entries.lock() {
        entries.retain_paths(|path| !removed.contains(path));
    }
}

pub fn evict_preview_outside_root(state: &PreviewState, root: &Path) {
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if let Ok(mut entries) = state.entries.lock() {
        entries.retain_paths(|path| path.starts_with(root) || path.starts_with(&canonical_root));
    }
}

pub fn clear_preview_sources(state: &PreviewState) {
    if let Ok(mut entries) = state.entries.lock() {
        entries.sources.clear();
        entries.by_source.clear();
        entries.order.clear();
    }
}

pub fn allowed_preview_origin(origin: Option<&str>) -> Option<&'static str> {
    match origin? {
        "tauri://localhost" => Some("tauri://localhost"),
        "http://tauri.localhost" => Some("http://tauri.localhost"),
        "https://tauri.localhost" => Some("https://tauri.localhost"),
        #[cfg(debug_assertions)]
        "http://localhost:1420" => Some("http://localhost:1420"),
        #[cfg(debug_assertions)]
        "http://127.0.0.1:1420" => Some("http://127.0.0.1:1420"),
        _ => None,
    }
}

pub fn preview_response(
    status: http::StatusCode,
    mime: &'static str,
    body: Vec<u8>,
    origin: Option<&str>,
) -> http::Response<Vec<u8>> {
    let cache_control =
        if status == http::StatusCode::OK || status == http::StatusCode::PARTIAL_CONTENT {
            "private, max-age=300"
        } else {
            "no-store"
        };
    let mut builder = http::Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, mime)
        .header(http::header::CACHE_CONTROL, cache_control)
        .header(http::header::ACCEPT_RANGES, "bytes")
        .header(http::header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(http::header::VARY, "Origin");
    if let Some(allowed) = allowed_preview_origin(origin) {
        builder = builder
            .header(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, allowed)
            .header(
                http::header::ACCESS_CONTROL_EXPOSE_HEADERS,
                "Content-Range, Accept-Ranges, Content-Length",
            );
    }
    builder
        .body(body)
        .unwrap_or_else(|_| http::Response::new(Vec::new()))
}

/// Largest full-body image preview served through the custom protocol; larger files would risk
/// allocation failure, which aborts the whole process in release builds (`panic = "abort"`).
const MAX_PREVIEW_BYTES: u64 = 768 * 1024 * 1024;
/// Largest video file allowed for chunked HTTP Range streaming (never read all at once).
const MAX_VIDEO_PREVIEW_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Maximum byte span returned per HTTP 206 Range chunk to keep memory flat during 4K playback.
const MAX_RANGE_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
/// Cached thumbnails and small previews at or below this size bypass the heavy pixel-decode
/// memory budget so serving cached gallery images never stalls behind a full-frame RAW/HEIC decode.
const SMALL_PREVIEW_BYPASS_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum ParsedByteRange {
    Range(u64, u64),
    Unsatisfiable,
}

/// Parses single HTTP `Range: bytes=...` headers per RFC 7233, clamping each chunk to `MAX_RANGE_CHUNK_BYTES`.
pub fn parse_byte_range(header: &str, total_len: u64) -> Option<ParsedByteRange> {
    let trimmed = header.trim();
    let spec = trimmed
        .strip_prefix("bytes=")
        .or_else(|| trimmed.strip_prefix("BYTES="))?;
    // Multi-range requests are ignored (fall back to first range if valid).
    let first = spec.split(',').next()?.trim();
    let (start_str, end_str) = first.split_once('-')?;
    if total_len == 0 {
        return Some(ParsedByteRange::Unsatisfiable);
    }
    let (start, raw_end) = if start_str.is_empty() {
        // Suffix range: bytes=-N
        let suffix: u64 = end_str.trim().parse().ok()?;
        if suffix == 0 {
            return Some(ParsedByteRange::Unsatisfiable);
        }
        let start = total_len.saturating_sub(suffix);
        (start, total_len - 1)
    } else {
        let start: u64 = start_str.trim().parse().ok()?;
        if start >= total_len {
            return Some(ParsedByteRange::Unsatisfiable);
        }
        let end = if end_str.trim().is_empty() {
            total_len - 1
        } else {
            let parsed_end: u64 = end_str.trim().parse().ok()?;
            if parsed_end < start {
                return Some(ParsedByteRange::Unsatisfiable);
            }
            parsed_end.min(total_len - 1)
        };
        (start, end)
    };
    let clamped_end = raw_end.min(start.saturating_add(MAX_RANGE_CHUNK_BYTES - 1));
    Some(ParsedByteRange::Range(start, clamped_end))
}

fn read_preview_range(
    path: &Path,
    start: u64,
    end: u64,
) -> std::io::Result<(
    Vec<u8>,
    Option<crate::core::image_budget::ImagePermit<'static>>,
)> {
    use std::io::{Error, ErrorKind, Read, Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    let chunk_len = end.saturating_sub(start).saturating_add(1);
    if chunk_len > MAX_RANGE_CHUNK_BYTES {
        return Err(Error::new(ErrorKind::OutOfMemory, "range chunk too large"));
    }
    let permit = (chunk_len > SMALL_PREVIEW_BYPASS_BYTES)
        .then(|| crate::core::image_budget::reserve(chunk_len));
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(chunk_len as usize)
        .map_err(|_| Error::new(ErrorKind::OutOfMemory, "preview allocation failed"))?;
    bytes.resize(chunk_len as usize, 0);
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut bytes)?;
    Ok((bytes, permit))
}

fn read_preview_bytes(
    path: &Path,
) -> std::io::Result<(
    Vec<u8>,
    Option<crate::core::image_budget::ImagePermit<'static>>,
)> {
    use std::io::{Error, ErrorKind, Read};
    let mut file = fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len > MAX_PREVIEW_BYTES {
        return Err(Error::new(ErrorKind::OutOfMemory, "preview too large"));
    }
    let permit =
        (len > SMALL_PREVIEW_BYPASS_BYTES).then(|| crate::core::image_budget::reserve(len));
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len as usize)
        .map_err(|_| Error::new(ErrorKind::OutOfMemory, "preview allocation failed"))?;
    // Do not grow beyond the checked length if the file changes during the read.
    bytes.resize(len as usize, 0);
    file.read_exact(&mut bytes)?;
    Ok((bytes, permit))
}

#[cfg(test)]
pub fn read_preview_response(
    source: Option<PreviewSource>,
    origin: Option<&str>,
) -> http::Response<Vec<u8>> {
    read_preview_response_with_range(source, origin, None)
}

pub fn read_preview_response_with_range(
    source: Option<PreviewSource>,
    origin: Option<&str>,
    range_header: Option<&str>,
) -> http::Response<Vec<u8>> {
    match source {
        Some(source) => {
            let Ok(meta) = fs::metadata(&source.path) else {
                return preview_response(
                    http::StatusCode::NOT_FOUND,
                    "text/plain; charset=utf-8",
                    "影像已不存在".as_bytes().to_vec(),
                    origin,
                );
            };
            let total_len = meta.len();
            let is_video = source.mime.starts_with("video/");

            // Serve explicit Range requests (and large videos > 8 MiB even on initial probe) via 206.
            let effective_range = range_header
                .and_then(|header| parse_byte_range(header, total_len))
                .or_else(|| {
                    if is_video && total_len > MAX_RANGE_CHUNK_BYTES * 2 {
                        Some(ParsedByteRange::Range(
                            0,
                            (MAX_RANGE_CHUNK_BYTES - 1).min(total_len.saturating_sub(1)),
                        ))
                    } else {
                        None
                    }
                });

            if let Some(parsed) = effective_range {
                return match parsed {
                    ParsedByteRange::Unsatisfiable => {
                        let mut response = preview_response(
                            http::StatusCode::RANGE_NOT_SATISFIABLE,
                            "text/plain; charset=utf-8",
                            Vec::new(),
                            origin,
                        );
                        if let Ok(val) =
                            http::HeaderValue::from_str(&format!("bytes */{total_len}"))
                        {
                            response
                                .headers_mut()
                                .insert(http::header::CONTENT_RANGE, val);
                        }
                        response
                    }
                    ParsedByteRange::Range(start, end) => {
                        match read_preview_range(&source.path, start, end) {
                            Ok((bytes, permit)) => {
                                let len = bytes.len();
                                let mut response = preview_response(
                                    http::StatusCode::PARTIAL_CONTENT,
                                    source.mime,
                                    bytes,
                                    origin,
                                );
                                if let Ok(val) = http::HeaderValue::from_str(&format!(
                                    "bytes {start}-{end}/{total_len}"
                                )) {
                                    response
                                        .headers_mut()
                                        .insert(http::header::CONTENT_RANGE, val);
                                }
                                if let Ok(val) = http::HeaderValue::from_str(&len.to_string()) {
                                    response
                                        .headers_mut()
                                        .insert(http::header::CONTENT_LENGTH, val);
                                }
                                if let Some(permit) = permit {
                                    response.extensions_mut().insert(Arc::new(permit));
                                }
                                response
                            }
                            Err(_) => preview_response(
                                http::StatusCode::NOT_FOUND,
                                "text/plain; charset=utf-8",
                                "媒體檔案無法讀取".as_bytes().to_vec(),
                                origin,
                            ),
                        }
                    }
                };
            }

            match read_preview_bytes(&source.path) {
                Ok((bytes, permit)) => {
                    let mut response =
                        preview_response(http::StatusCode::OK, source.mime, bytes, origin);
                    // Keep the reservation until the response leaves the protocol handler.
                    if let Some(permit) = permit {
                        response.extensions_mut().insert(Arc::new(permit));
                    }
                    response
                }
                Err(error) if error.kind() == std::io::ErrorKind::OutOfMemory => preview_response(
                    http::StatusCode::PAYLOAD_TOO_LARGE,
                    "text/plain; charset=utf-8",
                    "影像過大，無法載入預覽".as_bytes().to_vec(),
                    origin,
                ),
                Err(_) => preview_response(
                    http::StatusCode::NOT_FOUND,
                    "text/plain; charset=utf-8",
                    "影像已不存在".as_bytes().to_vec(),
                    origin,
                ),
            }
        }
        None => preview_response(
            http::StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            "找不到受控預覽來源".as_bytes().to_vec(),
            origin,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_open_suffix_and_invalid_byte_ranges() {
        assert_eq!(
            parse_byte_range("bytes=0-1023", 10_000),
            Some(ParsedByteRange::Range(0, 1023))
        );
        assert_eq!(
            parse_byte_range("bytes=1000-", 10_000),
            Some(ParsedByteRange::Range(1000, 9_999))
        );
        assert_eq!(
            parse_byte_range("bytes=-500", 10_000),
            Some(ParsedByteRange::Range(9_500, 9_999))
        );
        assert_eq!(
            parse_byte_range("bytes=10000-", 10_000),
            Some(ParsedByteRange::Unsatisfiable)
        );
        assert_eq!(
            parse_byte_range("bytes=500-100", 10_000),
            Some(ParsedByteRange::Unsatisfiable)
        );
        // Clamps huge open range to MAX_RANGE_CHUNK_BYTES.
        assert_eq!(
            parse_byte_range("bytes=0-", 100_000_000),
            Some(ParsedByteRange::Range(0, MAX_RANGE_CHUNK_BYTES - 1))
        );
    }

    #[test]
    fn returns_206_partial_content_with_content_range() {
        let dir = std::env::temp_dir().join(format!(
            "cadris-range-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("clip.mp4");
        fs::write(&path, b"0123456789ABCDEF").expect("write clip");

        let response = read_preview_response_with_range(
            Some(PreviewSource {
                path: path.clone(),
                mime: "video/mp4",
            }),
            Some("tauri://localhost"),
            Some("bytes=4-9"),
        );
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(response.status(), http::StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.body().as_slice(), b"456789");
        assert_eq!(
            response
                .headers()
                .get(http::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok()),
            Some("bytes 4-9/16")
        );
        assert_eq!(
            response
                .headers()
                .get(http::header::ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok()),
            Some("bytes")
        );
    }

    #[test]
    fn small_cached_preview_bypasses_saturated_image_budget() {
        let dir = tempfile::tempdir().expect("create temp dir");
        let path = dir.path().join("thumb.jpg");
        fs::write(&path, b"\xFF\xD8\xFF\xE0small-thumb").expect("write thumb");

        // Saturate 100% of the decode memory budget on this thread.
        let _full_budget = crate::core::image_budget::reserve(512 << 20);

        let (tx, rx) = std::sync::mpsc::channel();
        let source = PreviewSource {
            path,
            mime: "image/jpeg",
        };
        std::thread::spawn(move || {
            let response =
                read_preview_response_with_range(Some(source), Some("tauri://localhost"), None);
            let _ = tx.send(response.status());
        });

        let status = rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("small cached preview stalled behind saturated image_budget");
        assert_eq!(status, http::StatusCode::OK);
    }
}
