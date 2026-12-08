use crate::{
    commands::run_blocking,
    core::{
        db::DbState,
        export::{read_export_rows, write_export_rows},
        paths::cache_directory,
        protocol::{clear_preview_sources, evict_preview_paths, PreviewState},
        sync::{flush_native_sync_queue_detached, read_native_sync_status},
        thumbnails::{
            cache_status_from_disk, prune_thumbnail_cache_to_limit, scan_cache_directory,
        },
    },
    models::{CacheStatus, ExportRequest, NativeSyncStatus},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::State;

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
                        "INSERT INTO native_sync_queue(relative_path, decision, queued_at, attempts, last_error)
                         SELECT relative_path, decision, unixepoch(), 0, NULL FROM decisions
                         ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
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
