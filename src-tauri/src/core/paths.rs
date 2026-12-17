use crate::models::ScanCandidate;
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path, PathBuf},
    thread,
    time::UNIX_EPOCH,
};
use walkdir::{DirEntry, WalkDir};

pub const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "heic", "heif", "avif", "jxl", "tif", "tiff", "webp", "dng", "raf",
    "cr3", "cr2", "nef", "arw", "orf", "rw2", "mp4", "mov",
];

pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mov"];

pub fn is_video_extension(extension: &str) -> bool {
    let lower = extension.to_ascii_lowercase();
    VIDEO_EXTENSIONS.contains(&lower.as_str())
}

pub fn worker_count(maximum: usize) -> usize {
    let cap = maximum.max(1);
    let floor = cap.min(2);
    thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(floor)
        .clamp(floor, cap)
}

pub fn image_extension(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    IMAGE_EXTENSIONS
        .contains(&extension.as_str())
        .then_some(extension)
}

pub fn modified_at(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|value| value.as_secs())
        .unwrap_or(0)
}

pub fn cache_directory(root: &Path) -> PathBuf {
    root.join(".cadris").join("thumbnails")
}

pub fn visible_library_path(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    if relative.components().any(|component| match component {
        Component::Normal(name) => name.to_string_lossy().starts_with('.'),
        Component::CurDir => false,
        _ => true,
    }) {
        return None;
    }
    image_extension(path)?;
    Some(relative.to_string_lossy().replace('\\', "/"))
}

fn allow_walk_entry(entry: &DirEntry) -> bool {
    entry.depth() == 0 || !entry.file_name().to_string_lossy().starts_with('.')
}

pub fn collect_photo_candidates(
    root: &Path,
    mut on_found: impl FnMut(usize),
) -> Result<Vec<ScanCandidate>, String> {
    const DISCOVERY_PROGRESS_STEP: usize = 64;
    let mut candidates = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(allow_walk_entry)
    {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => return Err(format!("圖庫掃描未完成，已保留原索引：{error}")),
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let metadata = entry
            .metadata()
            .map_err(|e| format!("讀取圖庫失敗，已保留原索引：{e}"))?;
        let path = entry.into_path();
        if let Some(relative_path) = visible_library_path(root, &path) {
            candidates.push(ScanCandidate {
                path,
                relative_path,
                size: metadata.len(),
                modified_at: modified_at(&metadata),
            });
            if candidates.len().is_multiple_of(DISCOVERY_PROGRESS_STEP) {
                on_found(candidates.len());
            }
        }
    }
    Ok(candidates)
}

pub(crate) fn ensure_destination_parent(
    dest_canonical: &Path,
    relative_parent: &Path,
) -> Result<PathBuf, String> {
    let mut canonical_parent = dest_canonical.to_path_buf();
    // Validate each level before creating the next, including on a retry.
    for component in relative_parent.components() {
        let Component::Normal(name) = component else {
            return Err("無效的目的地子目錄".into());
        };
        let dir = canonical_parent.join(name);
        if let Err(e) = fs::create_dir(&dir) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(format!("無法建立目標子目錄：{e}"));
            }
        }
        if !dir.symlink_metadata().is_ok_and(|m| m.file_type().is_dir()) {
            return Err(format!(
                "目標子目錄無效或為連結：{}",
                relative_parent.display()
            ));
        }
        canonical_parent = dir.canonicalize().map_err(|e| e.to_string())?;
        if !canonical_parent.starts_with(dest_canonical) {
            return Err(format!(
                "目標子目錄超出目的地：{}",
                relative_parent.display()
            ));
        }
    }
    Ok(canonical_parent)
}

pub fn validate_relative_path(relative_path: &str) -> Result<&Path, String> {
    if relative_path.is_empty() || relative_path.contains('\0') {
        return Err("影像路徑必須位於目前圖庫內".into());
    }
    let relative = Path::new(relative_path);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("影像路徑必須位於目前圖庫內".into());
    }
    Ok(relative)
}

fn library_photo_path_with_canonical_root(
    root: &Path,
    canonical_root: &Path,
    relative_path: &str,
) -> Result<PathBuf, String> {
    let relative = validate_relative_path(relative_path)?;
    let path = root.join(relative);
    visible_library_path(root, &path).ok_or_else(|| String::from("不是可管理的圖庫影像"))?;
    let symlink_meta =
        fs::symlink_metadata(&path).map_err(|_| "找不到目前圖庫中的影像".to_string())?;
    if !symlink_meta.file_type().is_file() {
        return Err("不是可管理的圖庫影像".into());
    }
    let canonical_path =
        fs::canonicalize(&path).map_err(|_| "找不到目前圖庫中的影像".to_string())?;
    if !canonical_path.starts_with(canonical_root) {
        return Err("影像路徑必須位於目前圖庫內".into());
    }
    Ok(canonical_path)
}

pub fn library_photo_path(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let canonical_root = fs::canonicalize(root).map_err(|_| "找不到目前圖庫資料夾".to_string())?;
    library_photo_path_with_canonical_root(root, &canonical_root, relative_path)
}

pub fn unique_library_paths(root: &Path, paths: Vec<String>) -> Result<Vec<String>, String> {
    let canonical_root = fs::canonicalize(root).map_err(|_| "找不到目前圖庫資料夾".to_string())?;
    let mut unique = BTreeSet::new();
    for path in paths {
        library_photo_path_with_canonical_root(root, &canonical_root, &path)?;
        unique.insert(path);
    }
    Ok(unique.into_iter().collect())
}

pub(crate) fn file_blake3_hex(path: &Path) -> Result<String, String> {
    file_blake3_hex_checked(path, || Ok(()))
}

pub(crate) fn file_blake3_hex_checked(
    path: &Path,
    check: impl Fn() -> Result<(), String>,
) -> Result<String, String> {
    use std::io::Read;
    let mut file = fs::File::open(path).map_err(|error| format!("無法讀取檔案：{error}"))?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        check()?;
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("無法驗證檔案：{error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn is_noclobber_unsupported(error: &std::io::Error) -> bool {
    if error.kind() == std::io::ErrorKind::Unsupported {
        return true;
    }
    match error.raw_os_error() {
        // exFAT / FAT32 / SMB on macOS (ENOTSUP=45, EINVAL=22, EPERM=1) and
        // Linux (EOPNOTSUPP/ENOTSUP=95, EINVAL=22, ENOSYS=38, EPERM=1) reject
        // RENAME_EXCL / RENAME_NOREPLACE and hard_link fallback.
        #[cfg(target_os = "macos")]
        Some(1 | 22 | 45) => true,
        #[cfg(target_os = "linux")]
        Some(1 | 22 | 38 | 95) => true,
        _ => false,
    }
}

/// Persists a `TempPath` without overwriting any existing file or dangling symlink,
/// falling back gracefully on filesystems (exFAT/FAT32/SMB) that reject atomic noclobber rename.
pub(crate) fn persist_temp_path_noclobber(
    temp: tempfile::TempPath,
    target: &Path,
) -> std::io::Result<()> {
    match temp.persist_noclobber(target) {
        Ok(()) => Ok(()),
        Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => Err(err.error),
        Err(err) if is_noclobber_unsupported(&err.error) => match fs::symlink_metadata(target) {
            Ok(_) => Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "target already exists",
            )),
            Err(meta_err) if meta_err.kind() == std::io::ErrorKind::NotFound => {
                err.path.persist(target).map_err(|e| e.error)
            }
            Err(meta_err) => Err(meta_err),
        },
        Err(err) => Err(err.error),
    }
}

/// Persists a `NamedTempFile` without overwriting any existing file or dangling symlink,
/// falling back gracefully on filesystems (exFAT/FAT32/SMB) that reject atomic noclobber rename.
pub(crate) fn persist_named_temp_noclobber(
    temp: tempfile::NamedTempFile,
    target: &Path,
) -> std::io::Result<()> {
    match temp.persist_noclobber(target) {
        Ok(_) => Ok(()),
        Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => Err(err.error),
        Err(err) if is_noclobber_unsupported(&err.error) => match fs::symlink_metadata(target) {
            Ok(_) => Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "target already exists",
            )),
            Err(meta_err) if meta_err.kind() == std::io::ErrorKind::NotFound => {
                err.file.persist(target).map(|_| ()).map_err(|e| e.error)
            }
            Err(meta_err) => Err(meta_err),
        },
        Err(err) => Err(err.error),
    }
}

#[derive(serde::Serialize, serde::Deserialize, PartialEq)]
pub(crate) struct DirectoryId {
    pub(crate) volume: u64,
    directory: u64,
}

#[cfg(unix)]
pub(crate) fn directory_id(path: &Path) -> Result<DirectoryId, String> {
    use std::os::unix::fs::MetadataExt;
    let m = path
        .metadata()
        .map_err(|e| format!("無法識別圖庫或備份裝置：{e}"))?;
    Ok(DirectoryId {
        volume: m.dev(),
        directory: m.ino(),
    })
}

#[cfg(windows)]
pub(crate) fn directory_id(path: &Path) -> Result<DirectoryId, String> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
        },
    };
    let f = fs::OpenOptions::new()
        .access_mode(0x80)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)
        .map_err(|e| format!("無法識別圖庫或備份裝置：{e}"))?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: f owns the directory handle through the call; info is writable.
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info) }
        .map_err(|e| format!("無法識別圖庫或備份裝置：{e}"))?;
    Ok(DirectoryId {
        volume: u64::from(info.dwVolumeSerialNumber),
        directory: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    })
}
