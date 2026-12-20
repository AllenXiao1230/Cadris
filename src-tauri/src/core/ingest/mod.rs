pub mod browse;
pub mod datetime;
pub mod engine;
pub mod history;
pub mod planner;
pub mod recovery;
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

// Keep the operation exclusive through result publication, including error exits.
pub struct ActiveJob<'a> {
    state: &'a IngestState,
    pub cancel: Arc<AtomicBool>,
}

impl Drop for ActiveJob<'_> {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.state.active_cancel.lock() {
            *slot = None;
        }
    }
}

#[derive(Default)]
pub struct IngestState {
    pub(crate) audit_token: Mutex<Option<String>>,
    next_id: AtomicU64,
    pub(crate) listing: Mutex<Option<browse::ListingAccess>>,
    pub(crate) grid_cache: Mutex<Option<browse::GridCache>>,
    latest_scan: Mutex<(String, Option<Arc<CachedScan>>)>,
    latest_plan: Mutex<(String, Option<Arc<BuiltIngestPlan>>)>,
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

    pub fn reserve_scan(&self) -> String {
        if let Ok(mut guard) = self.audit_token.lock() {
            guard.take();
        }
        let token = self.next_token("scan");
        if let Ok(mut slot) = self.latest_scan.lock() {
            *slot = (token.clone(), None);
        }
        if let Ok(mut slot) = self.latest_plan.lock() {
            *slot = Default::default();
        }
        token
    }

    pub fn store_scan(&self, scan: CachedScan) {
        if let Ok(mut slot) = self.latest_scan.lock() {
            if slot.0 == scan.scan_id {
                slot.1 = Some(Arc::new(scan));
            }
        }
    }

    pub fn reserve_plan(&self, scan_id: &str) -> Option<(Arc<CachedScan>, String)> {
        let slot = self.latest_scan.lock().ok()?;
        if slot.0 != scan_id {
            return None;
        }
        let scan = slot.1.clone()?;
        let id = self.next_token("plan");
        *self.latest_plan.lock().ok()? = (id.clone(), None);
        Some((scan, id))
    }

    pub fn store_plan(&self, plan: BuiltIngestPlan) {
        if let Ok(mut slot) = self.latest_plan.lock() {
            if slot.0 == plan.plan_id {
                slot.1 = Some(Arc::new(plan));
            }
        }
    }

    pub fn get_plan(&self, plan_id: &str) -> Option<Arc<BuiltIngestPlan>> {
        self.latest_plan
            .lock()
            .ok()?
            .1
            .clone()
            .filter(|p| p.plan_id == plan_id)
    }

    pub fn begin_active_job(&self) -> Result<ActiveJob<'_>, String> {
        let mut guard = self
            .active_cancel
            .lock()
            .map_err(|_| "備份狀態鎖異常".to_string())?;
        if guard.is_some() {
            return Err("目前已有進行中的多卡備份任務，請等待完成或先取消".into());
        }
        let flag = Arc::new(AtomicBool::new(false));
        *guard = Some(flag.clone());
        Ok(ActiveJob {
            state: self,
            cancel: flag,
        })
    }

    pub fn cancel_active_job(&self) -> bool {
        if let Ok(mut token) = self.audit_token.lock() {
            token.take();
        }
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
