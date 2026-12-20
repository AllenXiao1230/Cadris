use crate::core::{
    ingest::{
        browse::{self, ListingAccess},
        recovery::{PendingJob, RecoveryPreview, Store},
        types::{IngestDirectoryListing, IngestPlannedFile},
    },
    protocol::{evict_preview_paths, register_preview_source, PreviewState},
    thumbnails::{acquire_thumbnail_slot, ingest_grid_preview},
};
use crate::{
    commands::run_blocking,
    core::ingest::{
        engine::{
            execute_ingest_plan, export_ingest_report as export_report_impl, retry_failed_entries,
        },
        planner::{build_ingest_plan, compare_reference_shots, scan_sources},
        types::{
            ClockSyncCompareResult, IngestJobResult, IngestPlanRequest, IngestPlanSummary,
            IngestReportExportResult, IngestScanResult, IngestSourceInput, IngestVolume,
        },
        volumes::{eject_volume, list_removable_volumes},
        IngestState,
    },
};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn list_ingest_volumes() -> Result<Vec<IngestVolume>, String> {
    run_blocking(|| Ok(list_removable_volumes())).await
}

#[tauri::command]
pub async fn scan_ingest_sources(
    sources: Vec<IngestSourceInput>,
    app: AppHandle,
) -> Result<IngestScanResult, String> {
    let state = app.state::<IngestState>();
    if state.busy() {
        return Err("請等備份完成後再掃描".into());
    }
    let scan_id = state.reserve_scan();
    let previous_cache = state.grid_cache.lock().map_err(|e| e.to_string())?.take();
    run_blocking(move || {
        let state = app.state::<IngestState>();
        if let Some(cache) = previous_cache {
            let paths: Vec<_> = cache
                .entries
                .into_iter()
                .map(|(_, _, source)| source.path)
                .collect();
            evict_preview_paths(&app.state::<PreviewState>(), &paths);
        }
        let (cached, summary) = scan_sources(scan_id, &sources)?;
        state.store_scan(cached);
        Ok(summary)
    })
    .await
}

#[tauri::command]
pub async fn preview_ingest_plan(
    request: IngestPlanRequest,
    app: AppHandle,
) -> Result<IngestPlanSummary, String> {
    let (scan, plan_id) = app
        .state::<IngestState>()
        .reserve_plan(&request.scan_id)
        .ok_or_else(|| "掃描已更新，請重新掃描記憶卡".to_string())?;
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let built = build_ingest_plan(plan_id, &scan, request)?;
        let summary = built.summary.clone();
        state.store_plan(built);
        Ok(summary)
    })
    .await
}

#[tauri::command]
pub async fn compare_clock_sync_shots(
    file_a: String,
    file_b: String,
) -> Result<ClockSyncCompareResult, String> {
    run_blocking(move || compare_reference_shots(&file_a, &file_b)).await
}

fn recovery_store(app: &AppHandle) -> Result<Store, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("ingest-recovery");
    Store::open(dir)
}

#[tauri::command]
pub async fn list_pending_ingests(app: AppHandle) -> Result<Vec<PendingJob>, String> {
    run_blocking(move || recovery_store(&app)?.list()).await
}

#[tauri::command]
pub async fn preview_ingest_recovery(
    job_id: String,
    app: AppHandle,
) -> Result<RecoveryPreview, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let active = state.begin_active_job()?;
        let store = recovery_store(&app)?;
        let _lock = store.lock()?;
        store.preview(&job_id, &active.cancel)
    })
    .await
}

#[tauri::command]
pub async fn resume_ingest_job(
    job_id: String,
    token: String,
    app: AppHandle,
) -> Result<IngestJobResult, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let active = state.begin_active_job()?;
        let store = recovery_store(&app)?;
        let _lock = store.lock()?;
        let completed = store.resume(&job_id, &token, active.cancel.clone(), Some(&app))?;
        let result = completed.result.clone();
        state.store_completed(completed);
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn forget_pending_ingest(job_id: String, app: AppHandle) -> Result<(), String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let _active = state.begin_active_job()?;
        let store = recovery_store(&app)?;
        let _lock = store.lock()?;
        store.forget(&job_id)
    })
    .await
}

#[tauri::command]
pub async fn start_ingest_job(plan_id: String, app: AppHandle) -> Result<IngestJobResult, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let active = state.begin_active_job()?;
        let plan = state
            .get_plan(&plan_id)
            .ok_or_else(|| "找不到備份規劃方案，請重新預覽後再開始".to_string())?;
        let job_id = state.next_token("ingest");
        let store = recovery_store(&app)?;
        let _lock = store.lock()?;
        let tracked = store.begin(&job_id, &plan)?;
        let mut completed =
            execute_ingest_plan(job_id, &tracked, active.cancel.clone(), Some(&app))?;
        drop(tracked);
        store.finish(&mut completed);
        let result = completed.result.clone();
        state.store_completed(completed);
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn retry_failed_ingest(
    job_id: Option<String>,
    app: AppHandle,
) -> Result<IngestJobResult, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let active = state.begin_active_job()?;
        let previous = state
            .get_completed(job_id.as_deref())
            .ok_or_else(|| "找不到前一次備份紀錄，無法補傳失敗項目".to_string())?;
        let store = recovery_store(&app)?;
        let _lock = store.lock()?;
        store.validate_roots(&previous.result.job_id)?;
        let mut completed = retry_failed_entries(&previous, active.cancel.clone(), Some(&app))?;
        store.finish(&mut completed);
        let result = completed.result.clone();
        state.store_completed(completed);
        Ok(result)
    })
    .await
}

#[tauri::command]
pub fn cancel_ingest_job(state: State<'_, IngestState>) -> bool {
    state.cancel_active_job()
}

#[tauri::command]
pub async fn eject_ingest_volume(
    confirm_partial: Option<bool>,
    job_id: String,
    source_id: String,
    app: AppHandle,
) -> Result<String, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let _active = state.begin_active_job()?;
        let job = state
            .get_completed(Some(&job_id))
            .ok_or("批次已變更，請重新確認")?;
        let partial = confirm_partial == Some(true)
            && job.result.partial_verified_sources.contains_key(&source_id);
        if job.result.auto_ejected_sources.contains(&source_id)
            || !(partial || job.result.safe_to_eject_sources.contains(&source_id))
            || !source_id.starts_with("vol:")
        {
            return Err("尚未完成回讀校驗".into());
        }
        let (_, path, _) = job.source_paths.get(&source_id).ok_or("無法確認來源卡")?;
        crate::core::ingest::volumes::check_volume(&source_id, path)?;
        crate::core::ingest::planner::check_inventory(&job.inventory, &source_id, path)?;
        crate::core::ingest::engine::recheck_eject(&job, &source_id, &_active.cancel)?;
        crate::core::ingest::volumes::check_volume(&source_id, path)?;
        crate::core::ingest::planner::check_inventory(&job.inventory, &source_id, path)?;
        if _active.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("已取消退卡".into());
        }
        eject_volume(&path.to_string_lossy())
    })
    .await
}

#[tauri::command]
pub async fn export_ingest_report(
    job_id: Option<String>,
    format: String,
    output_path: String,
    app: AppHandle,
) -> Result<IngestReportExportResult, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let record = state
            .get_completed(job_id.as_deref())
            .ok_or_else(|| "找不到備份結果紀錄，無法匯出報表".to_string())?;
        export_report_impl(&record, &format, &output_path)
    })
    .await
}

#[tauri::command]
pub async fn list_ingest_directory_entries(
    root_path: String,
    relative_dir: String,
    app: AppHandle,
) -> Result<IngestDirectoryListing, String> {
    let state = app.state::<IngestState>();
    let token = state.next_token("listing");
    *state.listing.lock().map_err(|e| e.to_string())? = Some(ListingAccess {
        token: token.clone(),
        root: PathBuf::new(),
        relative_dir: String::new(),
        files: Default::default(),
    });
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let root = PathBuf::from(root_path);
        let listing = browse::list_ingest_directory_entries(&root, &relative_dir)?;
        let mut guard = state.listing.lock().map_err(|e| e.to_string())?;
        if let Some(access) = guard.as_mut().filter(|a| a.token == token) {
            access.files = listing
                .entries
                .iter()
                .filter(|f| f.is_photo)
                .map(|f| root.join(&relative_dir).join(&f.name))
                .collect();
            access.root = root;
            access.relative_dir = relative_dir;
        }
        Ok(listing)
    })
    .await
}

#[tauri::command]
pub async fn create_ingest_subfolder(
    root_path: String,
    relative_dir: String,
    folder_name: String,
    app: AppHandle,
) -> Result<String, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let root = PathBuf::from(root_path);
        let _active = state.begin_active_job()?;
        state.check_destination(&root, &relative_dir)?;
        browse::create_ingest_subfolder(&root, &relative_dir, &folder_name)
    })
    .await
}

#[tauri::command]
pub async fn ingest_preview_url(
    source_path: String,
    app: AppHandle,
) -> Result<Option<String>, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        if state.busy() {
            return Ok(None);
        }
        let _slot = acquire_thumbnail_slot();
        if state.busy() {
            return Ok(None);
        }
        let photo = state.preview_path(&PathBuf::from(source_path))?;
        let modified = photo
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|e| e.to_string())?;
        let previews = app.state::<PreviewState>();
        let dir = {
            let mut slot = state.grid_cache.lock().map_err(|e| e.to_string())?;
            if slot.is_none() {
                *slot = Some(browse::GridCache {
                    dir: tempfile::tempdir().map_err(|e| e.to_string())?,
                    entries: Default::default(),
                });
            }
            let cache = slot.as_ref().ok_or("無法建立預覽")?;
            if let Some((_, _, preview)) = cache
                .entries
                .iter()
                .find(|(p, t, _)| *p == photo && *t == modified)
            {
                return register_preview_source(&previews, preview.clone()).map(Some);
            }
            cache.dir.path().to_owned()
        };
        let Some(preview) = ingest_grid_preview(&photo, &dir)? else {
            return Ok(None);
        };
        let mut slot = state.grid_cache.lock().map_err(|e| e.to_string())?;
        let Some(cache) = slot.as_mut().filter(|c| c.dir.path() == dir) else {
            return Ok(None);
        };
        if cache.entries.len() >= 512 {
            if let Some((_, _, expired)) = cache.entries.pop_front() {
                evict_preview_paths(&previews, std::slice::from_ref(&expired.path));
                let _ = std::fs::remove_file(expired.path);
            }
        }
        cache.entries.push_back((photo, modified, preview.clone()));
        register_preview_source(&previews, preview).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn list_ingest_planned_files(
    plan_id: String,
    role: String,
    relative_dir: String,
    app: AppHandle,
) -> Result<Vec<IngestPlannedFile>, String> {
    run_blocking(move || {
        let plan = app
            .state::<IngestState>()
            .get_plan(&plan_id)
            .ok_or("預覽已更新")?;
        Ok(plan.files_in(&role, &relative_dir))
    })
    .await
}

use crate::core::ingest::history::{self, Audit, Check, Record};
use tauri::Emitter;
#[tauri::command]
pub async fn list_backup_history(app: AppHandle) -> Result<Vec<Record>, String> {
    run_blocking(move || recovery_store(&app)?.records()).await
}
#[tauri::command]
pub async fn export_backup_checklist(
    app: AppHandle,
    id: String,
    destination: String,
) -> Result<(), String> {
    run_blocking(move || {
        recovery_store(&app)?.export_checklist(&id, std::path::Path::new(&destination))
    })
    .await
}
#[tauri::command]
pub async fn check_backup_copies(
    app: AppHandle,
    request: Check,
    token: Option<String>,
) -> Result<Audit, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let active = state.begin_active_job()?;
        let lease = state.next_token("checking");
        let prior = state
            .audit_token
            .lock()
            .map_err(|_| "無法核對預覽")?
            .replace(lease.clone());
        if token.is_some() && (token != prior || token.as_deref().is_none_or(|v| !v.contains(':')))
        {
            return Err("計畫已過期，請重新復查".into());
        }
        let store = recovery_store(&app)?;
        let _lock = store.lock()?;
        let task = request
            .library
            .as_ref()
            .map(|root| {
                app.state::<crate::core::db::DbState>()
                    .task(std::path::Path::new(root))
            })
            .transpose()?;
        let confirm = token
            .as_deref()
            .and_then(|v| v.split_once(':').map(|(_, hash)| hash));
        let mut result = history::audit(
            &store,
            task.as_ref(),
            &request,
            confirm,
            &active.cancel,
            |progress| {
                let _ = app.emit("cadris://copy-audit", progress);
            },
        )?;
        if !result.token.is_empty() {
            result.token = format!("{}:{}", state.next_token("audit"), result.token);
            let mut permit = state.audit_token.lock().map_err(|_| "無法保留預覽")?;
            if permit.as_ref() != Some(&lease) {
                return Err("已重新掃描或取消，請重新復查".into());
            }
            *permit = Some(result.token.clone());
        }
        Ok(result)
    })
    .await
}
