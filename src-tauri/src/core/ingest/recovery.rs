//! Per-job durable intent. The journal explains failures, never proves a copy.
use super::{
    browse,
    engine::{execute_ingest_plan, CompletedJobRecord},
    planner::{self, BuiltIngestPlan},
    types::{IngestDestinationSpace, IngestVerifyMode},
    volumes::check_volume,
};
use crate::core::paths::{file_blake3_hex_checked, persist_named_temp_noclobber};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

const FORMAT: u32 = 1;
const LIMIT: u64 = 512 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;
fn io(e: impl std::fmt::Display) -> String {
    format!("備份恢復紀錄：{e}")
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u32,
    job_id: String,
    created_at: u64,
    roots: Vec<DirectoryId>,
    plan: BuiltIngestPlan,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingJob {
    pub job_id: String,
    pub created_at: u64,
    pub sources: Vec<String>,
    pub primary_destination: String,
    pub total_files: usize,
    pub excluded: usize,
    pub error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRow {
    pub target: String,
    pub source: String,
    pub status: &'static str,
    pub size: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryTarget {
    pub space: IngestDestinationSpace,
    pub verified: usize,
    pub pending: usize,
    pub conflicts: usize,
    pub rows: Vec<RecoveryRow>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryPreview {
    pub job_id: String,
    pub token: String,
    pub targets: Vec<RecoveryTarget>,
    pub can_resume: bool,
}

#[derive(Debug)]
pub struct Journal {
    file: Mutex<File>,
    failed: AtomicBool,
}

impl Journal {
    fn open(path: &Path) -> Result<Arc<Self>> {
        if path
            .symlink_metadata()
            .is_ok_and(|m| !m.file_type().is_file())
        {
            return Err("批次進度檔無效".into());
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(io)?;
        Ok(Arc::new(Self {
            file: Mutex::new(file),
            failed: AtomicBool::new(false),
        }))
    }

    // Append one small record per item. A torn trailing row is not evidence:
    // recovery always hashes actual files, including unrecorded commits.
    pub fn record(
        &self,
        index: usize,
        primary: bool,
        secondary: bool,
        fail_primary: bool,
        fail_secondary: bool,
    ) {
        let mask = u8::from(primary)
            | (u8::from(secondary) << 1)
            | (u8::from(fail_primary) << 2)
            | (u8::from(fail_secondary) << 3);
        if mask == 0 {
            return;
        }
        let Ok(mut file) = self.file.lock() else {
            self.failed.store(true, Ordering::Relaxed);
            return;
        };
        if file
            .write_all(format!("{index} {mask}\n").as_bytes())
            .is_err()
            || (index.is_multiple_of(128) && file.sync_data().is_err())
        {
            self.failed.store(true, Ordering::Relaxed);
        }
    }

    pub fn flush_failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
            || !self.file.lock().is_ok_and(|f| f.sync_data().is_ok())
    }
}

fn history(path: &Path) -> Result<HashMap<usize, u8>> {
    let mut result = HashMap::new();
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(result),
        Ok(m) if m.file_type().is_file() && m.len() <= LIMIT => {}
        _ => return Err("無法讀取先前進度".into()),
    }
    for line in BufReader::new(File::open(path).map_err(io)?).lines() {
        let line = line.map_err(io)?;
        if let Some((i, mask)) = line.split_once(' ') {
            if let (Ok(i), Ok(flags)) = (i.parse::<usize>(), mask.parse::<u8>()) {
                result.insert(i, flags);
            }
        }
    }
    Ok(result)
}

#[derive(Serialize, Deserialize, PartialEq)]
struct DirectoryId {
    volume: u64,
    directory: u64,
}

#[cfg(unix)]
fn directory_id(path: &Path) -> Result<DirectoryId> {
    use std::os::unix::fs::MetadataExt;
    let m = path.metadata().map_err(io)?;
    Ok(DirectoryId {
        volume: m.dev(),
        directory: m.ino(),
    })
}

#[cfg(windows)]
fn directory_id(path: &Path) -> Result<DirectoryId> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
        },
    };
    let f = OpenOptions::new()
        .access_mode(0x80)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)
        .map_err(io)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: f owns the directory handle through the call; info is writable.
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info) }.map_err(io)?;
    Ok(DirectoryId {
        volume: u64::from(info.dwVolumeSerialNumber),
        directory: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    })
}

// The free space returned for sibling folders on one volume is shared.
pub(super) fn check_combined_space(a: &mut IngestDestinationSpace, b: &mut IngestDestinationSpace) {
    if !a.sufficient || !b.sufficient {
        return;
    }
    let (Ok(left), Ok(right)) = (
        directory_id(Path::new(&a.path)),
        directory_id(Path::new(&b.path)),
    ) else {
        return;
    };
    if left.volume != right.volume {
        return;
    }
    let total = a.required_bytes.saturating_add(b.required_bytes);
    if [a.available_bytes, b.available_bytes]
        .into_iter()
        .flatten()
        .any(|free| !planner::space_sufficient(free, total))
    {
        for target in [a, b] {
            target.sufficient = false;
            target.error = Some("主副目的地共用同一磁碟，剩餘容量不足以容納兩份備份".into());
        }
    }
}

fn roots(plan: &BuiltIngestPlan) -> Result<Vec<DirectoryId>> {
    let mut ids = Vec::new();
    let mut sources = Vec::new();
    for src in &plan.request.sources {
        let root = Path::new(&src.path);
        check_volume(&src.id, root)?;
        let path = browse::resolve(root, "")?.ok_or("找不到原始來源")?;
        ids.push(directory_id(&path)?);
        sources.push(path);
    }
    let mut targets: Vec<PathBuf> = Vec::new();
    for root in std::iter::once(&plan.primary_root).chain(plan.secondary_root.iter()) {
        let path = browse::resolve(root, "")?.ok_or("請重新連接原目的地")?;
        if targets
            .iter()
            .chain(&sources)
            .any(|other| path.starts_with(other) || other.starts_with(&path))
        {
            return Err("來源與目的地、主副目的地之間不可重疊".into());
        }
        ids.push(directory_id(&path)?);
        targets.push(path);
    }
    Ok(ids)
}

pub struct Store {
    dir: PathBuf,
}
fn valid_id(id: &str) -> bool {
    id.starts_with("ingest-")
        && id.len() <= 96
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

impl Store {
    pub fn open(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir).map_err(io)?;
        if !dir.symlink_metadata().is_ok_and(|m| m.file_type().is_dir()) {
            return Err("恢復紀錄目錄不可為連結".into());
        }
        Ok(Self { dir })
    }
    pub fn lock(&self) -> Result<File> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.dir.join("active.lock"))
            .map_err(io)?;
        fs2::FileExt::try_lock_exclusive(&file)
            .map_err(|e| format!("無法取得備份鎖，請檢查其他視窗：{e}"))?;
        Ok(file)
    }
    fn file(&self, id: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            return Err("無效的批次識別碼".into());
        }
        Ok(self.dir.join(format!("{id}.pending")))
    }
    fn journal(&self, id: &str) -> Result<PathBuf> {
        Ok(self.file(id)?.with_extension("progress"))
    }
    pub fn begin(&self, id: &str, plan: &BuiltIngestPlan) -> Result<BuiltIngestPlan> {
        let target = self.file(id)?;
        if plan.items.is_empty() || plan.summary.spaces.iter().any(|s| !s.sufficient) {
            return Err("無可執行的備份計畫".into());
        }
        let source_roots: Vec<_> = plan
            .request
            .sources
            .iter()
            .map(|src| PathBuf::from(&src.path))
            .collect();
        let mut spaces: Vec<_> = plan
            .summary
            .spaces
            .iter()
            .map(|s| {
                planner::check_destination_space(
                    &s.role,
                    Path::new(&s.path),
                    s.required_bytes,
                    &source_roots,
                )
            })
            .collect();
        if let [primary, secondary] = &mut spaces[..] {
            check_combined_space(primary, secondary);
        }
        if let Some(s) = spaces.into_iter().find(|s| !s.sufficient) {
            return Err(s.error.unwrap_or_else(|| "目的地容量不足".into()));
        }
        let snapshot = Snapshot {
            version: FORMAT,
            job_id: id.to_owned(),
            created_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io)?
                .as_secs(),
            roots: roots(plan)?,
            plan: plan.clone(),
        };
        let bytes = serde_json::to_vec(&snapshot).map_err(io)?;
        if bytes.len() as u64 > LIMIT {
            return Err("批次紀錄過大，請分批備份".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir).map_err(io)?;
        tmp.write_all(blake3::hash(&bytes).as_bytes())
            .and_then(|_| tmp.write_all(&bytes))
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(io)?;
        persist_named_temp_noclobber(tmp, &target).map_err(io)?;
        #[cfg(unix)]
        File::open(&self.dir)
            .and_then(|f| f.sync_all())
            .map_err(io)?;
        let mut plan = snapshot.plan;
        plan.journal = Some(Journal::open(&self.journal(id)?)?);
        Ok(plan)
    }
    fn read(&self, id: &str) -> Result<(Snapshot, blake3::Hash)> {
        let file = self.file(id)?;
        let m = file.symlink_metadata().map_err(io)?;
        if !m.file_type().is_file() || m.len() > LIMIT + 32 || m.len() <= 32 {
            return Err("恢復紀錄無效，已保留原檔".into());
        }
        let mut bytes = Vec::with_capacity(m.len() as usize);
        File::open(file)
            .map_err(io)?
            .take(LIMIT + 33)
            .read_to_end(&mut bytes)
            .map_err(io)?;
        if bytes.len() as u64 != m.len() {
            return Err("讀取過程中紀錄已變更".into());
        }
        let hash = blake3::hash(&bytes[32..]);
        if hash.as_bytes() != &bytes[..32] {
            return Err("恢復紀錄損壞，已保留原檔".into());
        }
        let data: Snapshot = serde_json::from_slice(&bytes[32..]).map_err(io)?;
        if data.version != FORMAT || data.job_id != id {
            return Err("不支援的恢復紀錄版本或批次".into());
        }
        Ok((data, hash))
    }
    pub fn list(&self) -> Result<Vec<PendingJob>> {
        let mut jobs = Vec::new();
        for file in fs::read_dir(&self.dir).map_err(io)? {
            let path = file.map_err(io)?.path();
            if path.extension().is_none_or(|ext| ext != "pending") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|v| v.to_str())
                .filter(|s| valid_id(s))
            else {
                continue;
            };
            jobs.push(match self.read(id) {
                Ok((s, _)) => PendingJob {
                    job_id: id.into(),
                    created_at: s.created_at,
                    sources: s
                        .plan
                        .request
                        .sources
                        .into_iter()
                        .map(|v| v.label)
                        .collect(),
                    primary_destination: s.plan.request.primary_destination,
                    total_files: s.plan.items.len(),
                    excluded: s.plan.summary.unselected_by_source.values().sum(),
                    error: None,
                },
                Err(error) => PendingJob {
                    job_id: id.into(),
                    created_at: 0,
                    sources: vec![],
                    primary_destination: String::new(),
                    total_files: 0,
                    excluded: 0,
                    error: Some(error),
                },
            });
        }
        jobs.sort_by_key(|s| std::cmp::Reverse(s.created_at));
        Ok(jobs)
    }
    pub fn forget(&self, id: &str) -> Result<()> {
        let path = self.file(id)?;
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file())
        {
            return Err("批次不存在或已移除".into());
        }
        let journal = self.journal(id)?;
        if journal
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file())
        {
            fs::remove_file(journal).map_err(io)?;
        }
        fs::remove_file(path).map_err(io)
    }
    pub fn finish(&self, job: &mut CompletedJobRecord) {
        let result = &mut job.result;
        if !result.cancelled
            && result.failed_entries.is_empty()
            && result.warnings.is_empty()
            && result.copied_files == result.total_files
        {
            if let Err(e) = self.forget(&result.job_id) {
                result.warnings.push(e);
                result.safe_to_eject_sources.clear();
                result.partial_verified_sources.clear();
            }
        }
    }

    pub fn validate_roots(&self, id: &str) -> Result<()> {
        let (s, _) = self.read(id)?;
        if roots(&s.plan)? != s.roots {
            return Err("來源或目的地已更換，請重新連接原裝置".into());
        }
        Ok(())
    }

    fn rebuild(&self, id: &str, cancel: &AtomicBool) -> Result<(BuiltIngestPlan, RecoveryPreview)> {
        check_cancel(cancel)?;
        let file_blake3_hex = |path: &Path| file_blake3_hex_checked(path, || check_cancel(cancel));
        let (s, hash) = self.read(id)?;
        let mut plan = s.plan;
        if roots(&plan)? != s.roots {
            return Err("來源或目的地已更換，請重新連接原裝置".into());
        }
        let mut token = blake3::Hasher::new();
        token.update(hash.as_bytes());
        let mut source_roots = Vec::new();
        let mut allowed = Vec::new();
        for src in &plan.request.sources {
            let path = PathBuf::from(&src.path);
            if plan.inventory.contains_key(&src.id) {
                planner::check_inventory(&plan.inventory, &src.id, &path)?;
            }
            if !plan
                .source_paths
                .get(&src.id)
                .is_some_and(|(_, p, r)| *p == path && *r == src.removable)
            {
                return Err("來源紀錄不一致".into());
            }
            source_roots.push(path.clone());
            allowed.push(path);
        }
        allowed.push(plan.primary_root.clone());
        allowed.extend(plan.secondary_root.iter().cloned());
        for (path, digest) in &plan.proofs {
            check_cancel(cancel)?;
            let (root, rel) = allowed
                .iter()
                .find_map(|root| path.strip_prefix(root).ok().map(|r| (root, r)))
                .ok_or("略過紀錄超出批次範圍")?;
            let safe = browse::resolve(root, &rel.to_string_lossy().replace('\\', "/"))?
                .ok_or("先前略過的檔案已遺失，請重新規劃")?;
            if !safe.is_file() || file_blake3_hex(&safe)? != *digest {
                return Err("略過的副本已變動，請重新規劃".into());
            }
        }
        let mut seen = HashSet::new();
        for item in &plan.items {
            check_cancel(cancel)?;
            let (_, path, _) = plan.source_paths.get(&item.source_id).ok_or("無效的來源")?;
            let safe = browse::resolve(path, &item.source_relative)?.ok_or("來源檔案不存在")?;
            if path.join(&item.source_relative) != item.source_path
                || !safe.is_file()
                || file_blake3_hex(&safe)? != item.fingerprint
            {
                return Err(format!(
                    "來源內容已變更，請重新掃描：{}",
                    item.source_relative
                ));
            }
            if !seen.insert(item.target_relative.to_ascii_lowercase())
                || !(item.need_primary || item.need_secondary)
                || (item.need_secondary && plan.secondary_root.is_none())
            {
                return Err("批次目標紀錄無效".into());
            }
        }

        let history = history(&self.journal(id)?)?;
        let mut targets = Vec::new();
        for (role, root) in [
            ("primary", Some(&plan.primary_root)),
            ("secondary", plan.secondary_root.as_ref()),
        ] {
            let Some(root) = root else { continue };
            planner::load_destination_ledger(root)?;
            let mut rows = Vec::new();
            let (mut verified, mut pending, mut conflicts) = (0, 0, 0);
            let mut required = 0u64;
            let primary = role == "primary";
            for (index, item) in plan.items.iter_mut().enumerate() {
                check_cancel(cancel)?;
                if !(if primary {
                    item.need_primary
                } else {
                    item.need_secondary
                }) {
                    continue;
                }
                let status = match browse::resolve(root, &item.target_relative)? {
                    Some(path) if path.is_file() && file_blake3_hex(&path)? == item.fingerprint => {
                        plan.proofs.push((path, item.fingerprint.clone()));
                        if primary {
                            item.need_primary = false;
                            item.restored_primary = true;
                        } else {
                            item.need_secondary = false;
                            item.restored_secondary = true;
                        }
                        verified += 1;
                        "verified"
                    }
                    Some(_) => {
                        conflicts += 1;
                        "conflict"
                    }
                    None => {
                        pending += 1;
                        required = required.checked_add(item.size).ok_or("批次容量超出上限")?;
                        let bits = history.get(&index).copied().unwrap_or_default();
                        if bits & (if primary { 4 } else { 8 }) != 0 {
                            "failed"
                        } else if bits & (if primary { 1 } else { 2 }) != 0 {
                            "missing"
                        } else {
                            "pending"
                        }
                    }
                };
                token.update(status.as_bytes());
                rows.push(RecoveryRow {
                    target: item.target_relative.clone(),
                    source: format!("{} / {}", item.source_label, item.source_relative),
                    status,
                    size: item.size,
                });
            }
            let space = planner::check_destination_space(role, root, required, &source_roots);
            targets.push(RecoveryTarget {
                space,
                verified,
                pending,
                conflicts,
                rows,
            });
        }
        // A long verification may span a disconnect or a media change.
        check_cancel(cancel)?;
        if roots(&plan)? != s.roots {
            return Err("檢查期間來源或目的地已更換，請重新連接原裝置".into());
        }
        if let [primary, secondary] = &mut targets[..] {
            check_combined_space(&mut primary.space, &mut secondary.space);
        }
        plan.request.auto_eject = false;
        plan.request.verify_mode = IngestVerifyMode::ReadBack;
        plan.summary.spaces = targets.iter().map(|t| t.space.clone()).collect();
        let can_resume = !plan.items.is_empty()
            && targets
                .iter()
                .all(|t| t.space.sufficient && t.conflicts == 0);
        Ok((
            plan,
            RecoveryPreview {
                job_id: id.into(),
                targets,
                can_resume,
                token: token.finalize().to_hex().to_string(),
            },
        ))
    }

    pub fn preview(&self, id: &str, cancel: &AtomicBool) -> Result<RecoveryPreview> {
        self.rebuild(id, cancel).map(|(_, preview)| preview)
    }
    pub fn resume(
        &self,
        id: &str,
        token: &str,
        cancel: Arc<AtomicBool>,
        app: Option<&tauri::AppHandle>,
    ) -> Result<CompletedJobRecord> {
        let (mut plan, preview) = self.rebuild(id, &cancel)?;
        if !preview.can_resume || preview.token != token {
            return Err("副本狀態已改變、容量不足或存在衝突。請重新檢查。".into());
        }
        check_cancel(&cancel)?;
        plan.journal = Some(Journal::open(&self.journal(id)?)?);
        let mut job = execute_ingest_plan(id.to_owned(), &plan, cancel, app)?;
        drop(plan);
        self.finish(&mut job);
        Ok(job)
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err("已取消檢查，未完成批次已保留".into())
    } else {
        Ok(())
    }
}
