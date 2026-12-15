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
    if metadata.len() > MAX_PREVIEW_BYTES {
        return Err("影像過大，無法載入預覽".into());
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
    let cache_control = if status == http::StatusCode::OK {
        "private, max-age=300"
    } else {
        "no-store"
    };
    let mut builder = http::Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, mime)
        .header(http::header::CACHE_CONTROL, cache_control)
        .header(http::header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(http::header::VARY, "Origin");
    if let Some(allowed) = allowed_preview_origin(origin) {
        builder = builder.header(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, allowed);
    }
    builder
        .body(body)
        .unwrap_or_else(|_| http::Response::new(Vec::new()))
}

/// Largest preview body served through the custom protocol; larger files would risk
/// allocation failure, which aborts the whole process in release builds (`panic = "abort"`).
const MAX_PREVIEW_BYTES: u64 = 768 * 1024 * 1024;

fn read_preview_bytes(
    path: &Path,
) -> std::io::Result<(Vec<u8>, crate::core::image_budget::ImagePermit<'static>)> {
    use std::io::{Error, ErrorKind, Read};
    let mut file = fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len > MAX_PREVIEW_BYTES {
        return Err(Error::new(ErrorKind::OutOfMemory, "preview too large"));
    }
    let permit = crate::core::image_budget::reserve(len);
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len as usize)
        .map_err(|_| Error::new(ErrorKind::OutOfMemory, "preview allocation failed"))?;
    // Do not grow beyond the checked length if the file changes during the read.
    bytes.resize(len as usize, 0);
    file.read_exact(&mut bytes)?;
    Ok((bytes, permit))
}

pub fn read_preview_response(
    source: Option<PreviewSource>,
    origin: Option<&str>,
) -> http::Response<Vec<u8>> {
    match source {
        Some(source) => match read_preview_bytes(&source.path) {
            Ok((bytes, permit)) => {
                let mut response =
                    preview_response(http::StatusCode::OK, source.mime, bytes, origin);
                // Keep the reservation until the response leaves the protocol handler.
                response.extensions_mut().insert(Arc::new(permit));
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
        },
        None => preview_response(
            http::StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            "找不到受控預覽來源".as_bytes().to_vec(),
            origin,
        ),
    }
}
