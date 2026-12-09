use crate::{
    commands::run_blocking,
    core::{
        copy_picks::copy_picks_impl,
        db::DbState,
        export::{
            import_external_decisions_impl, read_export_rows, sync_inplace_xmp_sidecars,
            write_export_rows,
        },
        paths::{cache_directory, library_photo_path},
        protocol::{clear_preview_sources, evict_preview_paths, PreviewState},
        sync::{flush_native_sync_queue_detached, read_native_sync_status},
        thumbnails::{
            cache_status_from_disk, prune_thumbnail_cache_to_limit, scan_cache_directory,
        },
    },
    models::{
        CacheStatus, CopyPicksRequest, CopyPicksResult, ExportRequest, ImportDecisionsResult,
        NativeSyncStatus, XmpSyncResult,
    },
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn export_decisions(
    db: State<'_, DbState>,
    root: String,
    request: ExportRequest,
) -> Result<(), String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let rows = db.with_manifest(Path::new(&root), |connection, _| {
            read_export_rows(connection)
        })?;
        write_export_rows(rows, request)
    })
    .await
}

#[tauri::command]
pub async fn copy_picks_to_folder(
    app: AppHandle,
    root: String,
    request: CopyPicksRequest,
) -> Result<CopyPicksResult, String> {
    run_blocking(move || copy_picks_impl(Path::new(&root), request, Some(&app))).await
}

#[tauri::command]
pub async fn sync_xmp_sidecars(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Option<Vec<String>>,
) -> Result<XmpSyncResult, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        let rows = db.with_manifest(&root_path, |connection, _| read_export_rows(connection))?;
        let filter = relative_paths.map(|items| items.into_iter().collect::<HashSet<_>>());
        sync_inplace_xmp_sidecars(&root_path, rows, filter.as_ref())
    })
    .await
}

#[tauri::command]
pub async fn import_external_decisions(
    db: State<'_, DbState>,
    root: String,
    source: String,
    json_path: Option<String>,
    only_unreviewed: bool,
) -> Result<ImportDecisionsResult, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        let json_path_buf = json_path.map(PathBuf::from);
        db.with_manifest(&root_path, |connection, _| {
            import_external_decisions_impl(
                connection,
                &root_path,
                &source,
                json_path_buf.as_deref(),
                only_unreviewed,
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn reveal_in_file_manager(root: String, relative_path: String) -> Result<(), String> {
    run_blocking(move || {
        let path = library_photo_path(Path::new(&root), &relative_path)?;
        #[cfg(target_os = "macos")]
        {
            Command::new("/usr/bin/open")
                .arg("-R")
                .arg(&path)
                .status()
                .map_err(|error| format!("無法在 Finder 顯示檔案：{error}"))?;
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            let mut arg = std::ffi::OsString::from("/select,");
            arg.push(&path);
            Command::new("explorer")
                .arg(arg)
                .status()
                .map_err(|error| format!("無法在檔案總管顯示檔案：{error}"))?;
            Ok(())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let parent = path.parent().unwrap_or(Path::new(&root));
            Command::new("xdg-open")
                .arg(parent)
                .status()
                .map_err(|error| format!("無法開啟檔案管理員：{error}"))?;
            Ok(())
        }
    })
    .await
}

#[tauri::command]
pub async fn open_in_external_editor(
    root: String,
    relative_path: String,
    editor_path: Option<String>,
) -> Result<(), String> {
    run_blocking(move || {
        let path = library_photo_path(Path::new(&root), &relative_path)?;
        let editor = editor_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(app_path) = editor {
            if !Path::new(app_path).exists() {
                return Err("找不到指定的外部編輯器，請在設定中重新選擇".into());
            }
        }
        #[cfg(target_os = "macos")]
        {
            let mut cmd = Command::new("/usr/bin/open");
            if let Some(app_path) = editor {
                cmd.arg("-a").arg(app_path);
            }
            cmd.arg(&path)
                .status()
                .map_err(|error| format!("無法以外部編輯器開啟照片：{error}"))?;
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(app_path) = editor {
                Command::new(app_path)
                    .arg(&path)
                    .spawn()
                    .map_err(|error| format!("無法以外部編輯器開啟照片：{error}"))?;
            } else {
                Command::new("cmd")
                    .args(["/C", "start", ""])
                    .arg(&path)
                    .spawn()
                    .map_err(|error| format!("無法以系統預設程式開啟照片：{error}"))?;
            }
            Ok(())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let program = editor.unwrap_or("xdg-open");
            Command::new(program)
                .arg(&path)
                .spawn()
                .map_err(|error| format!("無法以外部編輯器開啟照片：{error}"))?;
            Ok(())
        }
    })
    .await
}

#[tauri::command]
pub async fn native_sync_status(
    db: State<'_, DbState>,
    root: String,
) -> Result<NativeSyncStatus, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        db.with_manifest(Path::new(&root), |connection, _| {
            read_native_sync_status(connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn retry_native_sync(
    db: State<'_, DbState>,
    root: String,
) -> Result<NativeSyncStatus, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        db.with_manifest(&root_path, |connection, _| {
            connection
                .execute(
                    "UPDATE native_sync_queue SET attempts = 0, last_error = NULL",
                    [],
                )
                .map_err(|error| format!("無法重設 Finder 同步佇列：{error}"))?;
            Ok(())
        })?;
        flush_native_sync_queue_detached(&db, &root_path, 512, true)?;
        db.with_manifest(&root_path, |connection, _| {
            read_native_sync_status(connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn repair_native_sync(
    db: State<'_, DbState>,
    root: String,
) -> Result<NativeSyncStatus, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        if cfg!(target_os = "macos") {
            db.with_manifest(&root_path, |connection, _| {
                connection
                    .execute(
                        "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                         SELECT relative_path, decision, color_label, unixepoch(), 0, NULL FROM decisions
                         ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, color_label = excluded.color_label, queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                        [],
                    )
                    .map_err(|error| format!("無法重建 Finder 同步佇列：{error}"))?;
                Ok(())
            })?;
            flush_native_sync_queue_detached(&db, &root_path, 512, true)?;
        }
        db.with_manifest(&root_path, |connection, _| {
            read_native_sync_status(connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn cache_status(db: State<'_, DbState>, root: String) -> Result<CacheStatus, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root_path = PathBuf::from(root);
        let (bytes, files, available_bytes) = scan_cache_directory(&root_path);
        db.with_manifest(&root_path, |connection, _| {
            cache_status_from_disk(bytes, files, available_bytes, connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn set_cache_limit(
    preview_state: State<'_, PreviewState>,
    db: State<'_, DbState>,
    root: String,
    limit_mb: u64,
) -> Result<CacheStatus, String> {
    let preview_state = preview_state.inner().clone();
    let db = db.inner().clone();
    run_blocking(move || {
        let root_path = PathBuf::from(root);
        let limit_mb = limit_mb.clamp(256, 16_384);
        db.with_manifest(&root_path, |connection, _| {
            connection
                .execute(
                    "INSERT INTO library_settings(key, value) VALUES ('cache_limit_mb', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    [limit_mb.to_string()],
                )
                .map_err(|error| format!("無法更新快取上限：{error}"))?;
            Ok(())
        })?;
        let removed = prune_thumbnail_cache_to_limit(
            &cache_directory(&root_path),
            limit_mb * 1024 * 1024,
            None,
        );
        evict_preview_paths(&preview_state, &removed);
        let (bytes, files, available_bytes) = scan_cache_directory(&root_path);
        db.with_manifest(&root_path, |connection, _| {
            cache_status_from_disk(bytes, files, available_bytes, connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn clear_thumbnail_cache(
    preview_state: State<'_, PreviewState>,
    db: State<'_, DbState>,
    root: String,
) -> Result<CacheStatus, String> {
    let preview_state = preview_state.inner().clone();
    let db = db.inner().clone();
    run_blocking(move || {
        let root_path = PathBuf::from(root);
        let cache = cache_directory(&root_path);
        clear_preview_sources(&preview_state);
        if cache.exists() {
            fs::remove_dir_all(&cache).map_err(|error| format!("無法清除衍生預覽快取：{error}"))?;
        }
        let (bytes, files, available_bytes) = scan_cache_directory(&root_path);
        db.with_manifest(&root_path, |connection, _| {
            cache_status_from_disk(bytes, files, available_bytes, connection)
        })
    })
    .await
}
