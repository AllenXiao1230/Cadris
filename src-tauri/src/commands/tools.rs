use crate::{
    commands::run_blocking,
    core::{
        db::DbState,
        export::export_library_decisions,
        paths::cache_directory,
        protocol::{clear_preview_sources, PreviewState},
        sync::{flush_native_sync_queue, read_native_sync_status},
        thumbnails::{cache_status_for, prune_thumbnail_cache_to_limit},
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
        db.with_manifest(Path::new(&root), |connection, _| {
            export_library_decisions(connection, request)
        })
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
            flush_native_sync_queue(&root_path, connection, 512)?;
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
        db.with_manifest(&root_path, |connection, _| {
            if cfg!(target_os = "macos") {
                connection
                    .execute(
                        "INSERT INTO native_sync_queue(relative_path, decision, queued_at, attempts, last_error)
                         SELECT relative_path, decision, unixepoch(), 0, NULL FROM decisions
                         ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                        [],
                    )
                    .map_err(|error| format!("無法重建 Finder 同步佇列：{error}"))?;
                flush_native_sync_queue(&root_path, connection, 512)?;
            }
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
        db.with_manifest(&root_path, |connection, _| {
            cache_status_for(&root_path, connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn set_cache_limit(
    db: State<'_, DbState>,
    root: String,
    limit_mb: u64,
) -> Result<CacheStatus, String> {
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
            prune_thumbnail_cache_to_limit(
                &cache_directory(&root_path),
                limit_mb * 1024 * 1024,
                None,
            );
            cache_status_for(&root_path, connection)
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
        db.with_manifest(&root_path, |connection, _| {
            cache_status_for(&root_path, connection)
        })
    })
    .await
}
