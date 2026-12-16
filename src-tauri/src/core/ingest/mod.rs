pub mod datetime;
pub mod engine;
pub mod planner;
#[cfg(test)]
mod tests;
pub mod types;
pub mod volumes;

use engine::CompletedJobRecord;
use planner::{BuiltIngestPlan, CachedScan};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};

#[derive(Default)]
pub struct IngestState {
    next_id: AtomicU64,
    latest_scan: Mutex<Option<CachedScan>>,
    latest_plan: Mutex<Option<BuiltIngestPlan>>,
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
    last_completed: Mutex<Option<CompletedJobRecord>>,
}

impl IngestState {
    pub fn next_token(&self, prefix: &str) -> String {
        let n = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{prefix}-{ts}-{n}")
    }

    pub fn store_scan(&self, scan: CachedScan) {
        if let Ok(mut guard) = self.latest_scan.lock() {
            *guard = Some(scan);
        }
    }

    pub fn get_scan(&self, scan_id: &str) -> Option<CachedScan> {
        self.latest_scan
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .filter(|scan| scan.scan_id == scan_id)
    }

    pub fn store_plan(&self, plan: BuiltIngestPlan) {
        if let Ok(mut guard) = self.latest_plan.lock() {
            *guard = Some(plan);
        }
    }

    pub fn get_plan(&self, plan_id: &str) -> Option<BuiltIngestPlan> {
        self.latest_plan
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .filter(|plan| plan.plan_id == plan_id)
    }

    pub fn begin_active_job(&self) -> Result<Arc<AtomicBool>, String> {
        let mut guard = self
            .active_cancel
            .lock()
            .map_err(|_| "備份狀態鎖異常".to_string())?;
        if guard.is_some() {
            return Err("目前已有進行中的多卡備份任務，請等待完成或先取消".into());
        }
        let flag = Arc::new(AtomicBool::new(false));
        *guard = Some(flag.clone());
        Ok(flag)
    }

    pub fn end_active_job(&self) {
        if let Ok(mut guard) = self.active_cancel.lock() {
            *guard = None;
        }
    }

    pub fn cancel_active_job(&self) -> bool {
        if let Ok(guard) = self.active_cancel.lock() {
            if let Some(flag) = guard.as_ref() {
                flag.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    pub fn store_completed(&self, record: CompletedJobRecord) {
        if let Ok(mut guard) = self.last_completed.lock() {
            *guard = Some(record);
        }
    }

    pub fn get_completed(&self, job_id: Option<&str>) -> Option<CompletedJobRecord> {
        self.last_completed
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .filter(|rec| job_id.is_none_or(|id| rec.result.job_id == id))
    }
}
