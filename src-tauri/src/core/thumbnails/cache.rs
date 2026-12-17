use crate::core::db::{configured_cache_limit_mb, open_manifest, DbState};
use crate::core::paths::cache_directory;
use crate::core::protocol::{evict_preview_paths, PreviewState};
use crate::models::{CacheStatus, PreviewFailure, ThumbnailVariant};
use rusqlite::Connection;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, SystemTime},
};

pub const THUMBNAIL_CACHE_LIMIT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const TOUCH_STALE_INTERVAL: Duration = Duration::from_secs(60);
const ORPHAN_TMP_MAX_AGE: Duration = Duration::from_secs(600);
static BACKGROUND_PRUNE_ACTIVE: AtomicBool = AtomicBool::new(false);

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

pub fn resolve_cached_thumbnail_path(
    root: &Path,
    relative_path: &str,
    size: u64,
    modified_at: u64,
    variant: ThumbnailVariant,
    profile: &str,
) -> Option<PathBuf> {
    let primary = thumbnail_path(root, relative_path, size, modified_at, variant, profile);
    if valid_thumbnail_cache(&primary) {
        return Some(primary);
    }
    if matches!(variant, ThumbnailVariant::Original) {
        let png_alt = primary.with_extension("png");
        if valid_thumbnail_cache(&png_alt) {
            return Some(png_alt);
        }
    }
    None
}

pub fn has_cached_thumbnail(
    root: &Path,
    relative_path: &str,
    size: u64,
    modified_at: u64,
    variant: ThumbnailVariant,
    profile: &str,
) -> bool {
    resolve_cached_thumbnail_path(root, relative_path, size, modified_at, variant, profile)
        .is_some()
}

pub fn cache_mime_for_path(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("png") => "image/png",
        _ => "image/jpeg",
    }
}

pub fn ensure_safe_cache_directory(root: &Path, create: bool) -> Result<PathBuf, String> {
    let canonical_root = fs::canonicalize(root).map_err(|_| "找不到目前圖庫資料夾".to_string())?;
    let state_dir = root.join(".cadris");
    if let Ok(meta) = fs::symlink_metadata(&state_dir) {
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            return Err("拒絕使用符號連結或無效的 .cadris 目錄".into());
        }
    } else if create {
        fs::create_dir_all(&state_dir).map_err(|error| format!("無法建立縮圖快取：{error}"))?;
    }
    let cache_dir = cache_directory(root);
    if let Ok(meta) = fs::symlink_metadata(&cache_dir) {
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            return Err("拒絕使用符號連結或無效的縮圖快取目錄".into());
        }
        let canonical_cache =
            fs::canonicalize(&cache_dir).map_err(|_| "無法驗證縮圖快取位置".to_string())?;
        if !canonical_cache.starts_with(&canonical_root) {
            return Err("拒絕存取圖庫外部的縮圖快取目錄".into());
        }
    } else if create {
        fs::create_dir_all(&cache_dir).map_err(|error| format!("無法建立縮圖快取：{error}"))?;
        let canonical_cache =
            fs::canonicalize(&cache_dir).map_err(|_| "無法驗證縮圖快取位置".to_string())?;
        if !canonical_cache.starts_with(&canonical_root) {
            return Err("拒絕存取圖庫外部的縮圖快取目錄".into());
        }
    }
    Ok(cache_dir)
}

pub fn valid_thumbnail_cache(path: &Path) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() < 16 {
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

pub fn touch_thumbnail_cache(path: &Path) {
    let _ = fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::now()));
}

pub(super) fn touch_thumbnail_cache_if_stale(path: &Path) {
    let should_touch = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_none_or(|age| age >= TOUCH_STALE_INTERVAL);
    if should_touch {
        touch_thumbnail_cache(path);
    }
}

pub fn prune_thumbnail_cache(
    root: &Path,
    db: Option<&DbState>,
    preview_state: Option<&PreviewState>,
    protected: Option<&Path>,
) {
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
    let removed = prune_thumbnail_cache_to_limit(&cache, limit, protected);
    if let Some(state) = preview_state {
        evict_preview_paths(state, &removed);
    }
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

pub(super) fn spawn_background_prune_thumbnail_cache(
    root: &Path,
    db: Option<&DbState>,
    preview_state: Option<&PreviewState>,
    protected: &Path,
) {
    if BACKGROUND_PRUNE_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let root = root.to_path_buf();
    let db = db.cloned();
    let preview_state = preview_state.cloned();
    let protected = protected.to_path_buf();
    if thread::Builder::new()
        .name("cadris-cache-prune".into())
        .spawn(move || {
            prune_thumbnail_cache(&root, db.as_ref(), preview_state.as_ref(), Some(&protected));
            BACKGROUND_PRUNE_ACTIVE.store(false, Ordering::Release);
        })
        .is_err()
    {
        BACKGROUND_PRUNE_ACTIVE.store(false, Ordering::Release);
    }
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
