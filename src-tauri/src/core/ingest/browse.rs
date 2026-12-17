use super::{
    planner::{classify_extension, sanitize_segment},
    types::{IngestDirEntry, IngestDirectoryListing, IngestMediaKind},
    IngestState,
};
use crate::core::paths::{modified_at, validate_relative_path};
use std::{
    collections::HashSet,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub(crate) struct ListingAccess {
    pub token: String,
    pub root: PathBuf,
    pub relative_dir: String,
    pub files: HashSet<PathBuf>,
}

fn segment(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['\\', '/', ':'])
        || name.chars().any(char::is_control)
        || name.ends_with(['.', ' '])
    {
        return Err("無效的相對路徑".into());
    }
    Ok(())
}

pub(super) fn resolve(root: &Path, relative: &str) -> Result<Option<PathBuf>, String> {
    if !root.is_absolute()
        || !root
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !m.is_symlink())
    {
        return Err("目的地不存在或為連結".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    if relative.is_empty() {
        return Ok(Some(root));
    }
    validate_relative_path(relative)?;
    for part in relative.split('/') {
        segment(part)?;
    }
    let mut path = root.clone();
    for part in relative.split('/') {
        path.push(part);
        match path.symlink_metadata() {
            Ok(m) if m.is_symlink() => return Err("拒絕透過符號連結存取".into()),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
            _ => {}
        }
        path = path.canonicalize().map_err(|e| e.to_string())?;
        if !path.starts_with(&root) {
            return Err("路徑超出目的地".into());
        }
    }
    Ok(Some(path))
}

fn is_photo(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    matches!(
        classify_extension(&ext.to_ascii_lowercase()),
        Some((IngestMediaKind::Photo, _))
    )
}

pub fn list_ingest_directory_entries(
    root: &Path,
    relative: &str,
) -> Result<IngestDirectoryListing, String> {
    let mut listing = IngestDirectoryListing {
        current_relative: relative.into(),
        exists: false,
        entries: Vec::new(),
        available_bytes: fs2::available_space(root).ok(),
    };
    let Some(dir) = resolve(root, relative)? else {
        return Ok(listing);
    };
    let entries = fs::read_dir(&dir).map_err(|e| format!("無法讀取目的地：{e}"))?;
    listing.exists = true;
    for item in entries {
        let entry = item.map_err(|e| e.to_string())?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.')
            || name.eq_ignore_ascii_case("thumbs.db")
            || name.eq_ignore_ascii_case("desktop.ini")
            || segment(&name).is_err()
        {
            continue;
        }
        let path = entry.path();
        let Ok(m) = path.symlink_metadata() else {
            continue;
        };
        if m.is_symlink()
            || !(m.is_file() || m.is_dir())
            || !path.canonicalize().is_ok_and(|p| p.starts_with(&dir))
        {
            continue;
        }
        listing.entries.push(IngestDirEntry {
            is_photo: m.is_file() && is_photo(&name),
            name,
            is_dir: m.is_dir(),
            size: if m.is_dir() { 0 } else { m.len() },
            modified_at: modified_at(&m),
        });
    }
    listing
        .entries
        .sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
    Ok(listing)
}

pub fn create_ingest_subfolder(root: &Path, relative: &str, name: &str) -> Result<String, String> {
    segment(name)?;
    if name.trim() != name
        || name.starts_with('.')
        || sanitize_segment(name, "") != name
        || sanitize_segment(name.split('.').next().unwrap_or(""), "")
            != name.split('.').next().unwrap_or("")
    {
        return Err("請使用有效且非保留的資料夾名稱".into());
    }
    let dir = resolve(root, relative)?.ok_or("請先選擇磁碟上存在的資料夾")?;
    let target = dir.join(name);
    match target.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        _ => return Err("同名檔案或資料夾已存在，請更換名稱".into()),
    }
    fs::create_dir(&target).map_err(|e| format!("建立資料夾失敗：{e}"))?;
    Ok(if relative.is_empty() {
        name.into()
    } else {
        format!("{relative}/{name}")
    })
}

// Retain a bounded working set outside both source and destination volumes.
pub(crate) struct GridCache {
    pub dir: tempfile::TempDir,
    pub entries:
        std::collections::VecDeque<(PathBuf, std::time::SystemTime, crate::models::PreviewSource)>,
}

impl IngestState {
    pub fn check_destination(&self, root: &Path, relative: &str) -> Result<(), String> {
        let listed = self
            .listing
            .lock()
            .map_err(|e| e.to_string())?
            .as_ref()
            .is_some_and(|a| a.root == root && a.relative_dir == relative);
        if !listed {
            return Err("請重新整理目的地".into());
        }
        let dest = resolve(root, relative)?.ok_or("資料夾不存在")?;
        let scan = self
            .latest_scan
            .lock()
            .map_err(|e| e.to_string())?
            .1
            .clone();
        let scan = scan.ok_or("請先完成來源掃描")?;
        for (_, path, _) in scan.source_meta.values() {
            if dest.starts_with(path.canonicalize().map_err(|e| e.to_string())?) {
                return Err("目的地不可位於來源內".into());
            }
        }
        Ok(())
    }

    pub fn preview_path(&self, source: &Path) -> Result<PathBuf, String> {
        let scan = self
            .latest_scan
            .lock()
            .map_err(|e| e.to_string())?
            .1
            .clone();
        let root = scan
            .as_ref()
            .and_then(|s| {
                s.source_meta.values().find_map(|(_, p, _)| {
                    if source.starts_with(p)
                        && s.files.iter().any(|f| {
                            f.media_kind == IngestMediaKind::Photo
                                && Path::new(&f.absolute_path) == source
                        })
                    {
                        Some(p.clone())
                    } else {
                        None
                    }
                })
            })
            .or_else(|| {
                let access = self.listing.lock().ok()?;
                let access = access.as_ref()?;
                access.files.contains(source).then(|| access.root.clone())
            })
            .ok_or("不在目前掃描或瀏覽範圍")?;
        let relative = source
            .strip_prefix(&root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        resolve(&root, &relative)?
            .filter(|p| p.is_file())
            .ok_or_else(|| "無法讀取預覽".into())
    }

    pub fn busy(&self) -> bool {
        self.active_cancel.lock().map_or(true, |v| v.is_some())
    }
}
