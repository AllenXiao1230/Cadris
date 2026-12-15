use crate::{core::paths::worker_count, models::PreviewSource};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::{
    collections::{HashMap, VecDeque},
    fs,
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
    let mut hasher = blake3::Hasher::new();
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
    by_source: HashMap<(PathBuf, &'static str), String>,
    order: VecDeque<String>,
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
    let source_key = (source.path.clone(), source.mime);
    if let Some(existing) = entries.by_source.get(&source_key).cloned() {
        entries.order.retain(|token| token != &existing);
        entries.order.push_back(existing.clone());
        return Ok(preview_url(&existing));
    }
    let seq = PREVIEW_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let mut hasher = blake3::Hasher::new();
    hasher.update(&*PREVIEW_NONCE);
    hasher.update(&seq.to_le_bytes());
    let digest = hasher.finalize().to_hex();
    let token = format!("{}-{seq:x}", &digest[..16]);
    entries.sources.insert(token.clone(), source);
    entries.by_source.insert(source_key, token.clone());
    entries.order.push_back(token.clone());
    while entries.order.len() > PREVIEW_SOURCE_LIMIT {
        if let Some(expired) = entries.order.pop_front() {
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

pub fn evict_preview_paths(state: &PreviewState, paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    if let Ok(mut entries) = state.entries.lock() {
        let removed_tokens: Vec<String> = entries
            .sources
            .iter()
            .filter(|(_, source)| paths.iter().any(|path| path == &source.path))
            .map(|(token, _)| token.clone())
            .collect();
        for token in removed_tokens {
            if let Some(removed) = entries.sources.remove(&token) {
                entries.by_source.remove(&(removed.path, removed.mime));
            }
            entries.order.retain(|item| item != &token);
        }
    }
}

pub fn evict_preview_outside_root(state: &PreviewState, root: &Path) {
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if let Ok(mut entries) = state.entries.lock() {
        let removed_tokens: Vec<String> = entries
            .sources
            .iter()
            .filter(|(_, source)| {
                !source.path.starts_with(root) && !source.path.starts_with(&canonical_root)
            })
            .map(|(token, _)| token.clone())
            .collect();
        for token in removed_tokens {
            if let Some(removed) = entries.sources.remove(&token) {
                entries.by_source.remove(&(removed.path, removed.mime));
            }
            entries.order.retain(|item| item != &token);
        }
    }
}

pub fn clear_preview_sources(state: &PreviewState) {
    if let Ok(mut entries) = state.entries.lock() {
        entries.sources.clear();
        entries.by_source.clear();
        entries.order.clear();
    }
}

pub fn preview_response(
    status: http::StatusCode,
    mime: &'static str,
    body: Vec<u8>,
) -> http::Response<Vec<u8>> {
    let cache_control = if status == http::StatusCode::OK {
        "private, max-age=300"
    } else {
        "no-store"
    };
    http::Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, mime)
        .header(http::header::CACHE_CONTROL, cache_control)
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

pub fn read_preview_response(source: Option<PreviewSource>) -> http::Response<Vec<u8>> {
    match source {
        Some(source) => match read_preview_bytes(&source.path) {
            Ok((bytes, permit)) => {
                let mut response = preview_response(http::StatusCode::OK, source.mime, bytes);
                // Keep the reservation until the response leaves the protocol handler.
                response.extensions_mut().insert(Arc::new(permit));
                response
            }
            Err(error) if error.kind() == std::io::ErrorKind::OutOfMemory => preview_response(
                http::StatusCode::PAYLOAD_TOO_LARGE,
                "text/plain; charset=utf-8",
                "影像過大，無法載入預覽".as_bytes().to_vec(),
            ),
            Err(_) => preview_response(
                http::StatusCode::NOT_FOUND,
                "text/plain; charset=utf-8",
                "影像已不存在".as_bytes().to_vec(),
            ),
        },
        None => preview_response(
            http::StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            "找不到受控預覽來源".as_bytes().to_vec(),
        ),
    }
}
