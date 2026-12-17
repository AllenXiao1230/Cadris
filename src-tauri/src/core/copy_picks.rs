use crate::{
    core::paths::{
        file_blake3_hex, library_photo_path, unique_library_paths, validate_relative_path,
    },
    models::{CopyPicksProgress, CopyPicksRequest, CopyPicksResult},
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tauri::Emitter;

fn resolve_target_path(
    destination: &Path,
    relative_path: &str,
    preserve_structure: bool,
) -> Result<PathBuf, String> {
    let relative = validate_relative_path(relative_path)?;
    let target = if preserve_structure {
        destination.join(relative)
    } else {
        let file_name = relative
            .file_name()
            .ok_or_else(|| format!("無效的檔案名稱：{relative_path}"))?;
        destination.join(file_name)
    };
    if !target.starts_with(destination) {
        return Err(format!("拒絕複製至目標資料夾之外：{relative_path}"));
    }
    Ok(target)
}

fn next_suffixed_path(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let stem = path.file_stem()?.to_str()?;
    let ext = path.extension().and_then(|value| value.to_str());
    for index in 2..=9999_u32 {
        let name = match ext {
            Some(ext) if !ext.is_empty() => format!("{stem}_{index}.{ext}"),
            _ => format!("{stem}_{index}"),
        };
        let candidate = parent.join(name);
        if fs::symlink_metadata(&candidate).is_err() {
            return Some(candidate);
        }
    }
    None
}

fn same_file_identity(source: &Path, source_meta: &fs::Metadata, target: &Path) -> bool {
    let Ok(target_meta) = fs::metadata(target) else {
        return false;
    };
    if !target_meta.is_file() || target_meta.len() != source_meta.len() {
        return false;
    }
    matches!((file_blake3_hex(source), file_blake3_hex(target)), (Ok(a), Ok(b)) if a==b)
}

/// Non-destructively copies selected photos to `destination`.
/// Never moves, modifies, or deletes source files.
/// Conflict policy (Decision #7): identical content -> safely skip; differing file -> auto-suffix `_2`, `_3`, ...
pub fn copy_picks_impl(
    root: &Path,
    request: CopyPicksRequest,
    app: Option<&tauri::AppHandle>,
) -> Result<CopyPicksResult, String> {
    let destination = PathBuf::from(&request.destination);
    if destination.as_os_str().is_empty() {
        return Err("請選擇複製目的地資料夾".into());
    }
    let root_canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if destination.exists() {
        let dest_canonical = fs::canonicalize(&destination).unwrap_or_else(|_| destination.clone());
        if dest_canonical == root_canonical || dest_canonical.starts_with(&root_canonical) {
            return Err("目的地資料夾不能位於來源圖庫之內，請另選資料夾".into());
        }
    } else if destination.starts_with(root) || destination.starts_with(&root_canonical) {
        return Err("目的地資料夾不能位於來源圖庫之內，請另選資料夾".into());
    }

    let paths = unique_library_paths(root, request.relative_paths)?;
    fs::create_dir_all(&destination).map_err(|error| format!("無法建立目的地資料夾：{error}"))?;
    let dest_canonical =
        fs::canonicalize(&destination).map_err(|error| format!("無法驗證目的地資料夾：{error}"))?;
    if dest_canonical == root_canonical || dest_canonical.starts_with(&root_canonical) {
        return Err("目的地資料夾不能位於來源圖庫之內，請另選資料夾".into());
    }

    let total = paths.len();
    let root_display = root.to_string_lossy().into_owned();
    let mut copied = 0_usize;
    let mut skipped = 0_usize;
    let mut renamed = 0_usize;
    let mut failed = Vec::new();
    let mut last_emit = Instant::now();

    for (index, relative_path) in paths.into_iter().enumerate() {
        let step_result: Result<(), String> = (|| {
            let source = library_photo_path(root, &relative_path)?;
            let source_meta = fs::metadata(&source)
                .map_err(|error| format!("{relative_path}：無法讀取來源資訊（{error}）"))?;
            let mut target =
                resolve_target_path(&dest_canonical, &relative_path, request.preserve_structure)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("{relative_path}：無法建立子目錄（{error}）"))?;
                let canonical_parent = fs::canonicalize(parent)
                    .map_err(|error| format!("{relative_path}：無法驗證目標子目錄（{error}）"))?;
                if !canonical_parent.starts_with(&dest_canonical) {
                    return Err(format!("{relative_path}：拒絕複製至符號連結外部目錄"));
                }
                let file_name = target
                    .file_name()
                    .ok_or_else(|| format!("無效的檔案名稱：{relative_path}"))?;
                target = canonical_parent.join(file_name);
            }
            let mut was_renamed = false;
            if let Ok(target_meta) = fs::symlink_metadata(&target) {
                if target_meta.file_type().is_symlink() {
                    return Err(format!("{relative_path}：拒絕覆寫符號連結目標"));
                }
                if same_file_identity(&source, &source_meta, &target) {
                    skipped += 1;
                    return Ok(());
                }
                target = next_suffixed_path(&target).ok_or_else(|| {
                    format!("{relative_path}：目標資料夾存在過多同名檔案，已中止複製")
                })?;
                if fs::symlink_metadata(&target).is_ok() {
                    return Err(format!("{relative_path}：目標檔案已存在或為符號連結"));
                }
                was_renamed = true;
            }
            let copy = || -> std::io::Result<()> {
                let mut input = fs::File::open(&source)?;
                let mut tmp =
                    tempfile::NamedTempFile::new_in(target.parent().unwrap_or(&dest_canonical))?;
                if std::io::copy(&mut input, &mut tmp)? != source_meta.len() {
                    return Err(std::io::Error::other("來源檔案大小已變更"));
                }
                if let Ok(mtime) = source_meta.modified() {
                    let _ = tmp.as_file().set_modified(mtime);
                }
                tmp.as_file().sync_all()?;
                crate::core::paths::persist_named_temp_noclobber(tmp, &target)?;
                Ok(())
            };
            copy().map_err(|error| format!("{relative_path}：複製失敗（{error}）"))?;
            if was_renamed {
                renamed += 1;
            }
            copied += 1;
            Ok(())
        })();

        if let Err(error) = step_result {
            failed.push(error);
        }

        let processed = index + 1;
        if let Some(app_handle) = app {
            if processed == total || last_emit.elapsed() >= Duration::from_millis(90) {
                last_emit = Instant::now();
                let _ = app_handle.emit(
                    "cadris://copy-picks-progress",
                    CopyPicksProgress {
                        root: root_display.clone(),
                        processed,
                        total,
                        copied,
                        skipped,
                        renamed,
                        failed: failed.len(),
                        done: processed == total,
                    },
                );
            }
        }
    }

    if total == 0 {
        if let Some(app_handle) = app {
            let _ = app_handle.emit(
                "cadris://copy-picks-progress",
                CopyPicksProgress {
                    root: root_display,
                    processed: 0,
                    total: 0,
                    copied: 0,
                    skipped: 0,
                    renamed: 0,
                    failed: 0,
                    done: true,
                },
            );
        }
    }

    Ok(CopyPicksResult {
        copied,
        skipped,
        renamed,
        failed,
    })
}
