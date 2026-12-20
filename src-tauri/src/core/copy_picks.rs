use crate::{
    core::paths::{file_blake3_hex, validate_relative_path},
    models::{CopyPicksProgress, CopyPicksResult},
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

#[cfg(test)]
pub fn copy_picks_impl(
    root: &Path,
    request: crate::models::CopyPicksRequest,
    app: Option<&tauri::AppHandle>,
) -> Result<CopyPicksResult, String> {
    let db = super::db::DbState::default().begin_scan(root)?;
    db.with_manifest(root, |c, _| {
        for path in &request.relative_paths {
            let digest = file_blake3_hex(&root.join(path))?;
            c.execute(
                "INSERT OR IGNORE INTO portable_photos VALUES(?1,lower(hex(randomblob(16))),?2)",
                [path, &digest],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    super::delivery::copy(&db, root, request, app)
}

pub fn run(
    batch: &super::delivery::Batch<'_>,
    app: Option<&tauri::AppHandle>,
) -> Result<CopyPicksResult, String> {
    let root = batch.root;
    let super::delivery::Options::Copy { preserve } = batch.options else {
        return Err("不是精選批次".into());
    };
    let destination = PathBuf::from(&batch.destination);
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

    if destination
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        return Err("請勿使用連結目錄".into());
    }
    fs::create_dir_all(&destination).map_err(|error| format!("無法建立目的地資料夾：{error}"))?;
    let dest_canonical =
        fs::canonicalize(&destination).map_err(|error| format!("無法驗證目的地資料夾：{error}"))?;
    if dest_canonical == root_canonical || dest_canonical.starts_with(&root_canonical) {
        return Err("目的地資料夾不能位於來源圖庫之內，請另選資料夾".into());
    }

    // A remounted destination is acceptable only if its completed copies match.
    for item in batch.items.iter().filter(|i| i.state == "done") {
        batch.check()?;
        let rel = validate_relative_path(item.target.as_deref().ok_or("缺少已完成路徑")?)?;
        let target = dest_canonical.join(rel);
        if !target
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file())
            || !target
                .canonicalize()
                .is_ok_and(|p| p.starts_with(&dest_canonical))
            || file_blake3_hex(&target)? != item.digest
        {
            return Err(format!(
                "已完成的副本 {} 不符，請選回原目的地或重新輸出。",
                rel.display()
            ));
        }
    }
    batch.bind()?;
    let total = batch.items.iter().filter(|i| i.state != "done").count();
    let root_display = root.to_string_lossy().into_owned();
    let mut copied = 0_usize;
    let mut skipped = 0_usize;
    let mut renamed = 0_usize;
    let mut failed = Vec::new();
    let mut last_emit = Instant::now();

    for (index, item) in batch.items.iter().filter(|i| i.state != "done").enumerate() {
        batch.check()?;
        let relative_path = item.original.as_str();
        let step_result: Result<(), String> = (|| {
            let source = batch.source(item)?;
            let source_meta = fs::metadata(&source)
                .map_err(|error| format!("{relative_path}：無法讀取來源資訊（{error}）"))?;
            let mut target = resolve_target_path(&dest_canonical, relative_path, preserve)?;
            let initial = target.clone();
            if let Some(saved) = &item.target {
                let saved = dest_canonical.join(validate_relative_path(saved)?);
                if saved.parent() != target.parent() || saved.extension() != target.extension() {
                    return Err("交付記錄路徑無效".into());
                }
                target = saved;
            }
            if let Some(parent) = target.parent() {
                let relative_parent = parent
                    .strip_prefix(&dest_canonical)
                    .map_err(|_| "無效的複製目的地")?;
                let canonical_parent = crate::core::paths::ensure_destination_parent(
                    &dest_canonical,
                    relative_parent,
                )?;
                let file_name = target
                    .file_name()
                    .ok_or_else(|| format!("無效的檔案名稱：{relative_path}"))?;
                target = canonical_parent.join(file_name);
            }
            let mut was_renamed = initial != target;
            if let Ok(target_meta) = fs::symlink_metadata(&target) {
                if target_meta.file_type().is_symlink() {
                    return Err(format!("{relative_path}：拒絕覆寫符號連結目標"));
                }
                if same_file_identity(&source, &source_meta, &target) {
                    if file_blake3_hex(&target)? != item.digest {
                        return Err("目的地摘要不符".into());
                    }
                    let rel = target
                        .strip_prefix(&dest_canonical)
                        .map_err(|e| e.to_string())?
                        .to_string_lossy()
                        .replace('\\', "/");
                    batch.record(item, "done", Some(&rel), None, None)?;
                    skipped += 1;
                    return Ok(());
                }
                if item.target.is_some() {
                    return Err("預定檔名已由另一檔案使用，請保留該檔並另行輸出".into());
                }
                target = next_suffixed_path(&target).ok_or_else(|| {
                    format!("{relative_path}：目標資料夾存在過多同名檔案，已中止複製")
                })?;
                if fs::symlink_metadata(&target).is_ok() {
                    return Err(format!("{relative_path}：目標檔案已存在或為符號連結"));
                }
                was_renamed = true;
            }
            let rel = target
                .strip_prefix(&dest_canonical)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            batch.record(item, "pending", Some(&rel), None, None)?;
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
                if file_blake3_hex(tmp.path()).map_err(std::io::Error::other)? != item.digest {
                    return Err(std::io::Error::other("複製回讀摘要不符"));
                }
                crate::core::paths::persist_named_temp_noclobber(tmp, &target)?;
                Ok(())
            };
            copy().map_err(|error| format!("{relative_path}：複製失敗（{error}）"))?;
            batch.record(item, "done", Some(&rel), None, None)?;
            if was_renamed {
                renamed += 1;
            }
            copied += 1;
            Ok(())
        })();

        if let Err(error) = step_result {
            batch.record(item, "failed", None, None, Some(&error))?;
            failed.push(format!("{relative_path} · {error}"));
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
