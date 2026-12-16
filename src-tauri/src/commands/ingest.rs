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
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let scan_id = state.next_token("scan");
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
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let scan = state
            .get_scan(&request.scan_id)
            .ok_or_else(|| "找不到來源掃描結果，請重新掃描記憶卡".to_string())?;
        let plan_id = state.next_token("plan");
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

#[tauri::command]
pub async fn start_ingest_job(plan_id: String, app: AppHandle) -> Result<IngestJobResult, String> {
    run_blocking(move || {
        let state = app.state::<IngestState>();
        let plan = state
            .get_plan(&plan_id)
            .ok_or_else(|| "找不到備份規劃方案，請重新預覽後再開始".to_string())?;
        let cancel = state.begin_active_job()?;
        let job_id = state.next_token("ingest");
        let outcome = execute_ingest_plan(job_id, &plan, cancel, Some(&app));
        state.end_active_job();
        let completed = outcome?;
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
        let previous = state
            .get_completed(job_id.as_deref())
            .ok_or_else(|| "找不到前一次備份紀錄，無法補傳失敗項目".to_string())?;
        let cancel = state.begin_active_job()?;
        let outcome = retry_failed_entries(&previous, cancel, Some(&app));
        state.end_active_job();
        let completed = outcome?;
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
pub async fn eject_ingest_volume(volume_path: String) -> Result<String, String> {
    run_blocking(move || eject_volume(&volume_path)).await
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
