use crate::core::{
    ingest::{
        datetime::CivilDateTime,
        planner::{load_destination_ledger, BuiltIngestPlan, IngestLedgerEntry, PlannedCopyItem},
        types::{
            IngestCardProgress, IngestCopiedRecord, IngestDestinationProgress, IngestFailedEntry,
            IngestJobResult, IngestProgressEvent, IngestReportExportResult, IngestVerifyMode,
        },
        volumes::eject_volume,
    },
    paths::validate_relative_path,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::Emitter;

const CHUNK_SIZE: usize = 1024 * 1024; // 1 MiB streaming buffer
const MAX_PARALLEL_CARDS: usize = 4;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletedJobRecord {
    pub result: IngestJobResult,
    pub verify_mode: IngestVerifyMode,
    pub copied_records: Vec<IngestCopiedRecord>,
    pub source_paths: HashMap<String, (String, PathBuf, bool)>,
    #[serde(default)]
    pub unselected_by_source: HashMap<String, usize>,
    pub final_max_seq: u32,
    #[serde(skip)]
    proofs: Vec<(PathBuf, String)>,
    #[serde(skip)]
    destinations: Vec<(PathBuf, crate::core::paths::DirectoryId)>,
    #[serde(skip)]
    pub inventory: Arc<super::planner::SourceInventory>,
}

struct CardCounters {
    source_id: String,
    label: String,
    total_files: usize,
    completed_files: AtomicUsize,
    skipped_files: usize,
    failed_files: AtomicUsize,
    total_bytes: u64,
    copied_bytes: AtomicU64,
    started_at: Mutex<Option<Instant>>,
    phase: Mutex<String>,
}

struct DestCounters {
    role: String,
    path: String,
    completed_files: AtomicUsize,
    failed_files: AtomicUsize,
    copied_bytes: AtomicU64,
    verified_files: AtomicUsize,
    write_lock: Option<Mutex<()>>,
}

struct ProgressState {
    job_id: String,
    total_files: usize,
    total_bytes: u64,
    processed_files: AtomicUsize,
    copied_bytes: AtomicU64,
    started_at: Instant,
    last_emit: Mutex<Instant>,
    cards: Vec<CardCounters>,
    card_index: HashMap<String, usize>,
    destinations: Vec<DestCounters>,
}

impl ProgressState {
    fn snapshot(&self, phase: &str, done: bool, cancelled: bool) -> IngestProgressEvent {
        let elapsed_secs = self.started_at.elapsed().as_secs_f64().max(0.001);
        let copied_bytes = self.copied_bytes.load(Ordering::Relaxed);
        let speed_bps = (copied_bytes as f64 / elapsed_secs) as u64;
        let eta_seconds = if !done && speed_bps > 0 && self.total_bytes > copied_bytes {
            Some((self.total_bytes - copied_bytes) / speed_bps)
        } else {
            None
        };

        let cards = self
            .cards
            .iter()
            .map(|c| {
                let c_copied = c.copied_bytes.load(Ordering::Relaxed);
                let c_elapsed = c
                    .started_at
                    .lock()
                    .ok()
                    .and_then(|g| *g)
                    .map(|t| t.elapsed().as_secs_f64().max(0.001))
                    .unwrap_or(elapsed_secs);
                let c_speed = (c_copied as f64 / c_elapsed) as u64;
                let c_phase = c
                    .phase
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "copying".into());
                IngestCardProgress {
                    source_id: c.source_id.clone(),
                    label: c.label.clone(),
                    total_files: c.total_files,
                    completed_files: c.completed_files.load(Ordering::Relaxed),
                    skipped_files: c.skipped_files,
                    failed_files: c.failed_files.load(Ordering::Relaxed),
                    total_bytes: c.total_bytes,
                    copied_bytes: c_copied,
                    speed_bps: c_speed,
                    phase: c_phase,
                }
            })
            .collect();

        let destinations = self
            .destinations
            .iter()
            .map(|d| IngestDestinationProgress {
                role: d.role.clone(),
                path: d.path.clone(),
                completed_files: d.completed_files.load(Ordering::Relaxed),
                failed_files: d.failed_files.load(Ordering::Relaxed),
                copied_bytes: d.copied_bytes.load(Ordering::Relaxed),
                verified_files: d.verified_files.load(Ordering::Relaxed),
            })
            .collect();

        IngestProgressEvent {
            job_id: self.job_id.clone(),
            phase: phase.to_string(),
            processed_files: self.processed_files.load(Ordering::Relaxed),
            total_files: self.total_files,
            copied_bytes,
            total_bytes: self.total_bytes,
            speed_bps,
            eta_seconds,
            cards,
            destinations,
            done,
            cancelled,
        }
    }

    fn emit_if_due(
        &self,
        app: Option<&tauri::AppHandle>,
        phase: &str,
        force: bool,
        done: bool,
        cancelled: bool,
    ) {
        let Some(handle) = app else {
            return;
        };
        if !force {
            let Ok(mut last) = self.last_emit.lock() else {
                return;
            };
            if last.elapsed() < Duration::from_millis(100) {
                return;
            }
            *last = Instant::now();
        }
        let _ = handle.emit(
            "cadris://ingest-progress",
            self.snapshot(phase, done, cancelled),
        );
    }
}

fn prepare_destination_root(root: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(root)
        .map_err(|e| format!("無法建立目的地資料夾（{}）：{e}", root.display()))?;
    fs::canonicalize(root).map_err(|e| format!("無法驗證目的地資料夾（{}）：{e}", root.display()))
}

fn prepare_target_paths(
    dest_canonical: &Path,
    target_relative: &str,
    job_id: &str,
    seq_tag: usize,
    role: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let rel = validate_relative_path(target_relative)?;
    let raw_target = dest_canonical.join(rel);
    let canonical_parent = crate::core::paths::ensure_destination_parent(
        dest_canonical,
        rel.parent().ok_or("無效的備份路徑")?,
    )?;
    let file_name = raw_target
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| format!("無效的目標檔名：{target_relative}"))?;
    let final_path = canonical_parent.join(file_name);
    if let Ok(meta) = fs::symlink_metadata(&final_path) {
        if meta.file_type().is_symlink() {
            return Err(format!("拒絕覆寫符號連結目標：{target_relative}"));
        }
    }
    // A crash may leave a partial file. Never reuse or remove an unknown file.
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let part_name = format!(".cadris-part-{job_id}-{seq_tag}-{role}-{nonce}");
    let part_path = canonical_parent.join(part_name);
    Ok((part_path, final_path))
}

fn transfer_buffer(size: u64) -> Vec<u8> {
    // Most sidecars are small. Keep a nonempty buffer even when size is stale.
    vec![0; size.clamp(4096, CHUNK_SIZE as u64) as usize]
}

fn readback_verify_blake3(
    path: &Path,
    expected_hash: &str,
    expected_size: u64,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut file = fs::File::open(path).map_err(|e| format!("回讀校驗開啟檔案失敗：{e}"))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("回讀校驗讀取大小失敗：{e}"))?;
    if meta.len() != expected_size {
        return Err(format!(
            "回讀檔案大小不符（預期 {} bytes，實際 {} bytes）",
            expected_size,
            meta.len()
        ));
    }
    let mut hasher = blake3::Hasher::new();
    let mut buf = transfer_buffer(expected_size);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消回讀校驗".into());
        }
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("回讀校驗讀取失敗：{e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual_hash = hasher.finalize().to_hex().to_string();
    if actual_hash != expected_hash {
        return Err("BLAKE3 回讀雜湊不符，檔案寫入可能已損毀".into());
    }
    Ok(())
}

fn finalize_part_file(
    part_path: &Path,
    final_path: &Path,
    source_blake3: &str,
    expected_size: u64,
    mtime_secs: u64,
    verify_mode: IngestVerifyMode,
    cancel: &AtomicBool,
) -> Result<(), String> {
    match verify_mode {
        IngestVerifyMode::ReadBack => {
            readback_verify_blake3(part_path, source_blake3, expected_size, cancel)?;
        }
        IngestVerifyMode::StreamHash | IngestVerifyMode::SizeOnly => {
            let meta = fs::metadata(part_path).map_err(|e| format!("確認寫入檔案資訊失敗：{e}"))?;
            if meta.len() != expected_size {
                return Err(format!(
                    "寫入檔案大小不符（預期 {} bytes，實際 {} bytes）",
                    expected_size,
                    meta.len()
                ));
            }
        }
    }

    if mtime_secs > 0 {
        let mtime = UNIX_EPOCH + Duration::from_secs(mtime_secs);
        let _ = fs::File::options()
            .write(true)
            .open(part_path)
            .and_then(|file| file.set_modified(mtime));
    }

    tempfile::TempPath::try_from_path(part_path)
        .and_then(|path| crate::core::paths::persist_temp_path_noclobber(path, final_path))
        .map_err(|e| format!("無法建立檔案，未覆寫既有目標：{e}"))?;
    Ok(())
}

struct OpenDestWriter {
    role: &'static str,
    dest_idx: usize,
    dest_root: PathBuf,
    part_path: PathBuf,
    final_path: PathBuf,
    file: Option<fs::File>,
    failed_error: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn copy_item_single_read(
    item: &PlannedCopyItem,
    seq_tag: usize,
    job_id: &str,
    primary_canon: Option<&Path>,
    secondary_canon: Option<&Path>,
    verify_mode: IngestVerifyMode,
    cancel: &AtomicBool,
    progress: &ProgressState,
    card_idx: usize,
    app: Option<&tauri::AppHandle>,
) -> (Option<IngestCopiedRecord>, Vec<IngestFailedEntry>) {
    let mut writers: Vec<OpenDestWriter> = Vec::new();
    let mut failed_entries: Vec<IngestFailedEntry> = Vec::new();

    if item.need_primary {
        match primary_canon {
            Some(canon) => {
                match prepare_target_paths(canon, &item.target_relative, job_id, seq_tag, "pri")
                    .and_then(|(part, final_p)| {
                        let f = fs::File::create_new(&part)
                            .map_err(|e| format!("無法建立暫存寫入檔：{e}"))?;
                        Ok((part, final_p, f))
                    }) {
                    Ok((part_path, final_path, f)) => writers.push(OpenDestWriter {
                        role: "primary",
                        dest_idx: 0,
                        dest_root: canon.to_path_buf(),
                        part_path,
                        final_path,
                        file: Some(f),
                        failed_error: None,
                    }),
                    Err(error) => {
                        progress.destinations[0]
                            .failed_files
                            .fetch_add(1, Ordering::Relaxed);
                        failed_entries.push(make_failed_entry(item, "primary", canon, error));
                    }
                }
            }
            None => {
                progress.destinations[0]
                    .failed_files
                    .fetch_add(1, Ordering::Relaxed);
                failed_entries.push(make_failed_entry(
                    item,
                    "primary",
                    Path::new(&progress.destinations[0].path),
                    "主目的地無法建立或存取".into(),
                ));
            }
        }
    }

    if item.need_secondary && progress.destinations.len() > 1 {
        match secondary_canon {
            Some(canon) => {
                match prepare_target_paths(canon, &item.target_relative, job_id, seq_tag, "sec")
                    .and_then(|(part, final_p)| {
                        let f = fs::File::create_new(&part)
                            .map_err(|e| format!("無法建立副目的地暫存檔：{e}"))?;
                        Ok((part, final_p, f))
                    }) {
                    Ok((part_path, final_path, f)) => writers.push(OpenDestWriter {
                        role: "secondary",
                        dest_idx: 1,
                        dest_root: canon.to_path_buf(),
                        part_path,
                        final_path,
                        file: Some(f),
                        failed_error: None,
                    }),
                    Err(error) => {
                        progress.destinations[1]
                            .failed_files
                            .fetch_add(1, Ordering::Relaxed);
                        failed_entries.push(make_failed_entry(item, "secondary", canon, error));
                    }
                }
            }
            None => {
                progress.destinations[1]
                    .failed_files
                    .fetch_add(1, Ordering::Relaxed);
                failed_entries.push(make_failed_entry(
                    item,
                    "secondary",
                    Path::new(&progress.destinations[1].path),
                    "副目的地無法建立或存取".into(),
                ));
            }
        }
    }

    if writers.is_empty() {
        progress.cards[card_idx]
            .failed_files
            .fetch_add(1, Ordering::Relaxed);
        progress.processed_files.fetch_add(1, Ordering::Relaxed);
        progress.emit_if_due(app, "copying", false, false, false);
        return (None, failed_entries);
    }

    let mut source_file = match fs::File::open(&item.source_path) {
        Ok(f) => f,
        Err(error) => {
            let err_msg = format!("無法讀取來源記憶卡檔案：{error}");
            for w in &mut writers {
                w.file.take();
                let _ = fs::remove_file(&w.part_path);
                progress.destinations[w.dest_idx]
                    .failed_files
                    .fetch_add(1, Ordering::Relaxed);
                failed_entries.push(make_failed_entry(
                    item,
                    w.role,
                    &w.dest_root,
                    err_msg.clone(),
                ));
            }
            progress.cards[card_idx]
                .failed_files
                .fetch_add(1, Ordering::Relaxed);
            progress.processed_files.fetch_add(1, Ordering::Relaxed);
            progress.emit_if_due(app, "copying", false, false, false);
            return (None, failed_entries);
        }
    };

    let mut hasher = blake3::Hasher::new();
    let mut buf = transfer_buffer(item.size);
    let mut total_read = 0u64;
    let mut read_error: Option<String> = None;

    loop {
        if cancel.load(Ordering::Relaxed) {
            for w in &mut writers {
                w.file.take();
                let _ = fs::remove_file(&w.part_path);
            }
            return (None, failed_entries);
        }

        let n = match source_file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) => {
                read_error = Some(format!("讀取來源檔案中斷：{error}"));
                break;
            }
        };

        let chunk = &buf[..n];
        total_read = total_read.saturating_add(n as u64);
        hasher.update(chunk);

        let mut any_writer_alive = false;
        for w in &mut writers {
            if w.failed_error.is_some() {
                continue;
            }
            let write_res = {
                let _guard = progress.destinations[w.dest_idx]
                    .write_lock
                    .as_ref()
                    .and_then(|m| m.lock().ok());
                w.file
                    .as_mut()
                    .map(|f| f.write_all(chunk))
                    .unwrap_or(Ok(()))
            };
            match write_res {
                Ok(()) => {
                    any_writer_alive = true;
                    progress.destinations[w.dest_idx]
                        .copied_bytes
                        .fetch_add(n as u64, Ordering::Relaxed);
                }
                Err(error) => {
                    // Isolated fault tolerance: fail only this destination and keep others running!
                    w.file.take();
                    let _ = fs::remove_file(&w.part_path);
                    let msg = format!("寫入失敗：{error}");
                    w.failed_error = Some(msg.clone());
                    progress.destinations[w.dest_idx]
                        .failed_files
                        .fetch_add(1, Ordering::Relaxed);
                    failed_entries.push(make_failed_entry(item, w.role, &w.dest_root, msg));
                }
            }
        }

        progress.copied_bytes.fetch_add(n as u64, Ordering::Relaxed);
        progress.cards[card_idx]
            .copied_bytes
            .fetch_add(n as u64, Ordering::Relaxed);
        progress.emit_if_due(app, "copying", false, false, false);

        if !any_writer_alive {
            break;
        }
    }

    let source_blake3 = hasher.finalize().to_hex().to_string();
    if read_error.is_none()
        && (total_read != item.size
            || source_blake3 != item.fingerprint
            || !source_file.metadata().is_ok_and(|m| {
                m.len() == item.size && crate::core::paths::modified_at(&m) == item.modified_at
            }))
    {
        read_error = Some("來源檔已變動，請重新掃描".into());
    }
    if let Some(err_msg) = read_error {
        for w in &mut writers {
            if w.failed_error.is_none() {
                w.file.take();
                let _ = fs::remove_file(&w.part_path);
                progress.destinations[w.dest_idx]
                    .failed_files
                    .fetch_add(1, Ordering::Relaxed);
                failed_entries.push(make_failed_entry(
                    item,
                    w.role,
                    &w.dest_root,
                    err_msg.clone(),
                ));
            }
        }
        progress.cards[card_idx]
            .failed_files
            .fetch_add(1, Ordering::Relaxed);
        progress.processed_files.fetch_add(1, Ordering::Relaxed);
        return (None, failed_entries);
    }

    if let Ok(mut phase) = progress.cards[card_idx].phase.lock() {
        *phase = if verify_mode == IngestVerifyMode::ReadBack {
            "verifying".into()
        } else {
            "copying".into()
        };
    }

    let mut verified_primary = false;
    let mut verified_secondary = false;

    for w in &mut writers {
        if w.failed_error.is_some() {
            continue;
        }
        if let Some(f) = w.file.take() {
            if let Err(error) = f.sync_all() {
                let _ = fs::remove_file(&w.part_path);
                let msg = format!("寫入刷新磁碟失敗：{error}");
                progress.destinations[w.dest_idx]
                    .failed_files
                    .fetch_add(1, Ordering::Relaxed);
                failed_entries.push(make_failed_entry(item, w.role, &w.dest_root, msg));
                continue;
            }
        }

        if cancel.load(Ordering::Relaxed) {
            let current_part = w.part_path.clone();
            for other in &mut writers {
                if other.file.take().is_some() || other.part_path == current_part {
                    let _ = fs::remove_file(&other.part_path);
                }
            }
            let record = if verified_primary || verified_secondary {
                Some(IngestCopiedRecord {
                    source_id: item.source_id.clone(),
                    source_label: item.source_label.clone(),
                    source_relative: item.source_relative.clone(),
                    target_relative: item.target_relative.clone(),
                    size: total_read,
                    blake3: source_blake3,
                    fingerprint: item.fingerprint.clone(),
                    verified_primary,
                    verified_secondary,
                })
            } else {
                None
            };
            return (record, failed_entries);
        }

        match finalize_part_file(
            &w.part_path,
            &w.final_path,
            &source_blake3,
            total_read,
            item.modified_at,
            verify_mode,
            cancel,
        ) {
            Ok(()) => {
                progress.destinations[w.dest_idx]
                    .completed_files
                    .fetch_add(1, Ordering::Relaxed);
                if verify_mode == IngestVerifyMode::ReadBack {
                    progress.destinations[w.dest_idx]
                        .verified_files
                        .fetch_add(1, Ordering::Relaxed);
                }
                if w.role == "primary" {
                    verified_primary = true;
                } else {
                    verified_secondary = true;
                }
            }
            Err(error) => {
                let _ = fs::remove_file(&w.part_path);
                progress.destinations[w.dest_idx]
                    .failed_files
                    .fetch_add(1, Ordering::Relaxed);
                failed_entries.push(make_failed_entry(item, w.role, &w.dest_root, error));
            }
        }
    }

    if let Ok(mut phase) = progress.cards[card_idx].phase.lock() {
        *phase = "copying".into();
    }

    if failed_entries.is_empty() {
        progress.cards[card_idx]
            .completed_files
            .fetch_add(1, Ordering::Relaxed);
    } else {
        progress.cards[card_idx]
            .failed_files
            .fetch_add(1, Ordering::Relaxed);
    }
    progress.processed_files.fetch_add(1, Ordering::Relaxed);
    progress.emit_if_due(app, "copying", false, false, false);

    let record = if verified_primary || verified_secondary {
        Some(IngestCopiedRecord {
            source_id: item.source_id.clone(),
            source_label: item.source_label.clone(),
            source_relative: item.source_relative.clone(),
            target_relative: item.target_relative.clone(),
            size: total_read,
            blake3: source_blake3,
            fingerprint: item.fingerprint.clone(),
            verified_primary,
            verified_secondary,
        })
    } else {
        None
    };

    (record, failed_entries)
}

fn make_failed_entry(
    item: &PlannedCopyItem,
    role: &str,
    dest_root: &Path,
    error: String,
) -> IngestFailedEntry {
    IngestFailedEntry {
        source_id: item.source_id.clone(),
        source_label: item.source_label.clone(),
        source_path: item.source_path.to_string_lossy().into_owned(),
        target_relative: item.target_relative.clone(),
        destination_role: role.to_string(),
        destination_root: dest_root.to_string_lossy().into_owned(),
        size: item.size,
        modified_at: item.modified_at,
        fingerprint: item.fingerprint.clone(),
        error,
    }
}

fn log_directory(root: &Path) -> Result<PathBuf, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut dir = root.clone();
    for name in [".cadris", "ingest-logs"] {
        dir.push(name);
        if let Err(e) = fs::create_dir(&dir) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.to_string());
            }
        }
        let meta = dir.symlink_metadata().map_err(|e| e.to_string())?;
        if !meta.is_dir()
            || meta.is_symlink()
            || !dir.canonicalize().is_ok_and(|p| p.starts_with(&root))
        {
            return Err("無法驗證備份紀錄目錄".into());
        }
    }
    Ok(dir)
}

// serde_json emits many tiny writes per record. Buffer the complete stream
// before syncing so the cost scales with bytes rather than JSON tokens.
fn write_json(file: &mut tempfile::NamedTempFile, value: &impl Serialize) -> Result<(), String> {
    let mut writer = std::io::BufWriter::with_capacity(128 * 1024, file);
    serde_json::to_writer_pretty(&mut writer, value).map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;
    writer
        .get_ref()
        .as_file()
        .sync_all()
        .map_err(|e| e.to_string())
}

fn save_destination_ledger(
    dest_root: &Path,
    records: &[IngestCopiedRecord],
    is_primary: bool,
    final_max_seq: u32,
) -> Result<(), String> {
    let logs_dir = log_directory(dest_root)?;

    let mut ledger = load_destination_ledger(dest_root)?;
    ledger.version = 1;
    ledger.max_seq = ledger.max_seq.max(final_max_seq);

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    for rec in records {
        let verified = if is_primary {
            rec.verified_primary
        } else {
            rec.verified_secondary
        };
        if verified {
            ledger.entries.insert(
                rec.fingerprint.clone(),
                IngestLedgerEntry {
                    target_relative: rec.target_relative.clone(),
                    blake3: rec.blake3.clone(),
                    size: rec.size,
                    ingested_at: now,
                },
            );
        }
    }

    let ledger_path = logs_dir.join("ledger.json");
    let mut tmp = tempfile::NamedTempFile::new_in(&logs_dir).map_err(|e| e.to_string())?;
    write_json(&mut tmp, &ledger)?;
    tmp.persist(&ledger_path)
        .map_err(|e| format!("更新備份帳本失敗：{e}"))?;
    Ok(())
}

fn save_job_log_json(dest_root: &Path, record: &CompletedJobRecord) -> Option<String> {
    let logs_dir = log_directory(dest_root).ok()?;
    let log_path = logs_dir.join(format!("ingest-{}.json", record.result.job_id));
    let mut tmp = tempfile::NamedTempFile::new_in(&logs_dir).ok()?;
    write_json(&mut tmp, record).ok()?;
    tmp.persist(&log_path).ok()?;
    Some(log_path.to_string_lossy().into_owned())
}

fn check_proofs(proofs: &[(PathBuf, String)], cancel: &AtomicBool) -> Result<(), String> {
    for (path, hash) in proofs {
        let actual = crate::core::paths::file_blake3_hex_checked(path, || {
            if cancel.load(Ordering::Relaxed) {
                Err("已取消副本檢查".into())
            } else {
                Ok(())
            }
        })?;
        if actual != *hash {
            return Err("略過的檔案已變更，請重新掃描並重新規劃".into());
        }
    }
    Ok(())
}

pub(crate) fn recheck_eject(
    job: &CompletedJobRecord,
    source_id: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if job.verify_mode != IngestVerifyMode::ReadBack {
        return Err("本次沒有回讀校驗".into());
    }
    if job.destinations.len() != 1 + usize::from(job.result.secondary_destination.is_some()) {
        return Err("無法核對目的地，請重新掃描".into());
    }
    for (folder, id) in &job.destinations {
        if &crate::core::paths::directory_id(folder)? != id {
            return Err("備份目的地已更換，請重新驗證".into());
        }
    }
    // Other cards in the same batch may already have been ejected.
    let mut checks: Vec<_> = job
        .proofs
        .iter()
        .filter(|(p, _)| {
            !job.source_paths
                .iter()
                .any(|(id, (_, root, _))| id != source_id && p.starts_with(root))
        })
        .cloned()
        .collect();
    for r in &job.copied_records {
        if r.verified_primary {
            checks.push((
                Path::new(&job.result.primary_destination).join(&r.target_relative),
                r.fingerprint.clone(),
            ));
        }
        if r.verified_secondary {
            let root = job
                .result
                .secondary_destination
                .as_deref()
                .ok_or("副目的地已移除")?;
            checks.push((
                Path::new(root).join(&r.target_relative),
                r.fingerprint.clone(),
            ));
        }
        if r.source_id != source_id {
            continue;
        }
        let (_, root, _) = job.source_paths.get(&r.source_id).ok_or("來源已移除")?;
        checks.push((root.join(&r.source_relative), r.fingerprint.clone()));
    }
    checks.sort_unstable();
    checks.dedup();
    check_proofs(&checks, cancel).map_err(|e| format!("副本或來源已變更，無法退出記憶卡。{e}"))
}

fn finish_job(job: &mut CompletedJobRecord, auto_eject: bool, cancel: &AtomicBool) {
    let result = &mut job.result;
    result.cancelled |= cancel.load(Ordering::Relaxed);
    result.safe_to_eject_sources.clear();
    result.partial_verified_sources.clear();
    result.copied_files = job.copied_records.len();
    let failed: std::collections::HashSet<_> = result
        .failed_entries
        .iter()
        .map(|f| (&f.source_id, &f.target_relative))
        .collect();
    result.verified_files = if job.verify_mode != IngestVerifyMode::ReadBack {
        0
    } else if result.cancelled {
        // An interrupted dual write may have committed only one side.
        result.cards.iter().map(|card| card.completed_files).sum()
    } else {
        job.copied_records
            .iter()
            .filter(|r| !failed.contains(&(&r.source_id, &r.target_relative)))
            .count()
    };
    if !result.cancelled
        && result.total_files > 0
        && result.verified_files == result.total_files
        && result.failed_entries.is_empty()
        && result.warnings.is_empty()
    {
        if let Err(e) = check_proofs(&job.proofs, cancel) {
            result.verified_files = 0;
            result.warnings.push(e);
        } else {
            for card in &result.cards {
                if cancel.load(Ordering::Relaxed) {
                    result.cancelled = true;
                    result.safe_to_eject_sources.clear();
                    break;
                }
                let Some((_, path, true)) = job.source_paths.get(&card.source_id) else {
                    continue;
                };
                if card.total_files + card.skipped_files == 0 {
                    continue;
                }
                if let Err(e) = super::volumes::check_volume(&card.source_id, path).and_then(|()| {
                    super::planner::check_inventory(&job.inventory, &card.source_id, path)
                }) {
                    result.warnings.push(e);
                    break;
                }
                if let Some(&n) = job.unselected_by_source.get(&card.source_id) {
                    result
                        .partial_verified_sources
                        .insert(card.source_id.clone(), n);
                    continue;
                }
                result.safe_to_eject_sources.push(card.source_id.clone());
            }
        }
    }
    result.cancelled |= cancel.load(Ordering::Relaxed);
    if result.cancelled || !result.warnings.is_empty() {
        result.safe_to_eject_sources.clear();
        result.partial_verified_sources.clear();
    }
    // Persist the job before attempting to detach any device.
    let root = PathBuf::from(&result.primary_destination);
    job.result.log_file_path = save_job_log_json(&root, job);
    let result = &mut job.result;
    if result.log_file_path.is_none() {
        result.warnings.push("無法保存批次紀錄".into());
        result.safe_to_eject_sources.clear();
        result.partial_verified_sources.clear();
        return;
    }
    if auto_eject && job.unselected_by_source.is_empty() && !result.safe_to_eject_sources.is_empty()
    {
        for id in &result.safe_to_eject_sources {
            if cancel.load(Ordering::Relaxed) {
                result.cancelled = true;
                break;
            }
            if id.starts_with("vol:") {
                let (_, path, _) = &job.source_paths[id];
                match super::volumes::check_volume(id, path)
                    .and_then(|()| eject_volume(&path.to_string_lossy()))
                {
                    Ok(_) => result.auto_ejected_sources.push(id.clone()),
                    Err(e) => {
                        result.warnings.push(e);
                        break;
                    }
                }
            }
        }
        if result.cancelled {
            result.safe_to_eject_sources.clear();
        }
        if save_job_log_json(&root, job).is_none() {
            job.result.warnings.push("無法更新退卡紀錄".into());
        }
    }
}

pub fn execute_ingest_plan(
    job_id: String,
    plan: &BuiltIngestPlan,
    cancel: Arc<AtomicBool>,
    app: Option<&tauri::AppHandle>,
) -> Result<CompletedJobRecord, String> {
    for src in &plan.request.sources {
        super::volumes::check_volume(&src.id, Path::new(&src.path))?;
    }
    // Refuse plans already known to have insufficient space.
    for space in &plan.summary.spaces {
        if !space.sufficient {
            return Err(space
                .error
                .clone()
                .unwrap_or_else(|| format!("{} 目的地空間不足或無法存取", space.role)));
        }
    }

    let prepare = |path: &Path| {
        if plan.journal.is_some() {
            super::browse::resolve(path, "").ok().flatten()
        } else {
            prepare_destination_root(path).ok()
        }
    };
    let primary_canon = prepare(&plan.primary_root);
    let secondary_canon = plan.secondary_root.as_deref().and_then(prepare);

    if primary_canon.is_none() {
        return Err(format!(
            "無法建立或存取主目的地資料夾：{}",
            plan.primary_root.display()
        ));
    }

    // Group items by source_id for multi-card concurrent reading.
    let mut items_by_card: HashMap<String, Vec<(usize, &PlannedCopyItem)>> = HashMap::new();
    let mut card_order: Vec<String> = Vec::new();
    for (idx, item) in plan.items.iter().enumerate() {
        if !items_by_card.contains_key(&item.source_id) {
            card_order.push(item.source_id.clone());
        }
        items_by_card
            .entry(item.source_id.clone())
            .or_default()
            .push((idx, item));
    }
    // Also include cards that had 100% skipped files so UI shows them accurately.
    for src in &plan.request.sources {
        if !items_by_card.contains_key(&src.id) {
            card_order.push(src.id.clone());
            items_by_card.insert(src.id.clone(), Vec::new());
        }
    }

    let mut card_counters = Vec::new();
    let mut card_index = HashMap::new();
    for (i, sid) in card_order.iter().enumerate() {
        let list = items_by_card.get(sid).map(Vec::as_slice).unwrap_or(&[]);
        let label = plan
            .source_paths
            .get(sid)
            .map(|(lbl, _, _)| lbl.clone())
            .or_else(|| {
                plan.request
                    .sources
                    .iter()
                    .find(|s| &s.id == sid)
                    .map(|s| s.label.clone())
            })
            .unwrap_or_else(|| sid.clone());
        let total_bytes: u64 = list
            .iter()
            .filter(|(_, item)| item.need_primary || item.need_secondary)
            .map(|(_, item)| item.size)
            .sum();
        let skipped_files = plan.skipped_per_card.get(sid).copied().unwrap_or(0);
        card_index.insert(sid.clone(), i);
        card_counters.push(CardCounters {
            source_id: sid.clone(),
            label,
            total_files: list.len(),
            completed_files: AtomicUsize::new(0),
            skipped_files,
            failed_files: AtomicUsize::new(0),
            total_bytes,
            copied_bytes: AtomicU64::new(0),
            started_at: Mutex::new(None),
            phase: Mutex::new(if list.is_empty() {
                "done".into()
            } else {
                "queued".into()
            }),
        });
    }

    let mut destinations = vec![DestCounters {
        role: "primary".into(),
        path: plan.primary_root.to_string_lossy().into_owned(),
        completed_files: AtomicUsize::new(0),
        failed_files: AtomicUsize::new(0),
        copied_bytes: AtomicU64::new(0),
        verified_files: AtomicUsize::new(0),
        write_lock: plan.request.hdd_serial_write.then(|| Mutex::new(())),
    }];
    if let Some(ref sec) = plan.secondary_root {
        destinations.push(DestCounters {
            role: "secondary".into(),
            path: sec.to_string_lossy().into_owned(),
            completed_files: AtomicUsize::new(0),
            failed_files: AtomicUsize::new(0),
            copied_bytes: AtomicU64::new(0),
            verified_files: AtomicUsize::new(0),
            write_lock: plan.request.hdd_serial_write.then(|| Mutex::new(())),
        });
    }

    let total_files = plan.items.len();
    let total_bytes: u64 = plan
        .items
        .iter()
        .filter(|i| i.need_primary || i.need_secondary)
        .map(|i| i.size)
        .sum();
    let started_at = Instant::now();

    let progress = Arc::new(ProgressState {
        job_id: job_id.clone(),
        total_files,
        total_bytes,
        processed_files: AtomicUsize::new(0),
        copied_bytes: AtomicU64::new(0),
        started_at,
        last_emit: Mutex::new(Instant::now() - Duration::from_secs(1)),
        cards: card_counters,
        card_index,
        destinations,
    });

    progress.emit_if_due(app, "copying", true, false, false);

    let all_records: Mutex<Vec<IngestCopiedRecord>> = Mutex::new(Vec::with_capacity(total_files));
    let all_failures: Mutex<Vec<IngestFailedEntry>> = Mutex::new(Vec::new());

    // Bounded parallel queue of cards (up to MAX_PARALLEL_CARDS cards reading concurrently).
    let card_queue: Mutex<Vec<String>> = Mutex::new(
        card_order
            .into_iter()
            .filter(|sid| !items_by_card.get(sid).map(Vec::is_empty).unwrap_or(true))
            .collect(),
    );
    let worker_threads = card_queue
        .lock()
        .map(|q| q.len().clamp(1, MAX_PARALLEL_CARDS))
        .unwrap_or(1);

    let verify_mode = plan.request.verify_mode;
    let items_map_ref = &items_by_card;
    let job_id_ref = &job_id;
    let primary_ref = primary_canon.as_deref();
    let secondary_ref = secondary_canon.as_deref();
    let progress_ref = &progress;
    let cancel_ref = &cancel;
    let all_records_ref = &all_records;
    let all_failures_ref = &all_failures;
    let queue_ref = &card_queue;

    thread::scope(|scope| {
        for _ in 0..worker_threads {
            scope.spawn(move || loop {
                if cancel_ref.load(Ordering::Relaxed) {
                    break;
                }
                let next_card = queue_ref.lock().ok().and_then(|mut q| {
                    if q.is_empty() {
                        None
                    } else {
                        Some(q.remove(0))
                    }
                });
                let Some(sid) = next_card else {
                    break;
                };
                let Some(&c_idx) = progress_ref.card_index.get(&sid) else {
                    continue;
                };
                if let Ok(mut started) = progress_ref.cards[c_idx].started_at.lock() {
                    *started = Some(Instant::now());
                }
                if let Ok(mut phase) = progress_ref.cards[c_idx].phase.lock() {
                    *phase = "copying".into();
                }

                let list = items_map_ref.get(&sid).map(Vec::as_slice).unwrap_or(&[]);
                let mut local_records = Vec::with_capacity(list.len());
                let mut local_failures = Vec::new();

                for (seq_tag, item) in list {
                    if cancel_ref.load(Ordering::Relaxed) {
                        break;
                    }
                    let (mut rec, fails) = if item.need_primary || item.need_secondary {
                        copy_item_single_read(
                            item,
                            *seq_tag,
                            job_id_ref,
                            primary_ref,
                            secondary_ref,
                            verify_mode,
                            cancel_ref,
                            progress_ref,
                            c_idx,
                            app,
                        )
                    } else {
                        progress_ref.cards[c_idx]
                            .completed_files
                            .fetch_add(1, Ordering::Relaxed);
                        progress_ref.processed_files.fetch_add(1, Ordering::Relaxed);
                        (None, Vec::new())
                    };
                    if item.restored_primary || item.restored_secondary {
                        let record = rec.get_or_insert_with(|| IngestCopiedRecord {
                            source_id: item.source_id.clone(),
                            source_label: item.source_label.clone(),
                            source_relative: item.source_relative.clone(),
                            target_relative: item.target_relative.clone(),
                            size: item.size,
                            blake3: item.fingerprint.clone(),
                            fingerprint: item.fingerprint.clone(),
                            verified_primary: false,
                            verified_secondary: false,
                        });
                        record.verified_primary |= item.restored_primary;
                        record.verified_secondary |= item.restored_secondary;
                        for (idx, restored) in [item.restored_primary, item.restored_secondary]
                            .into_iter()
                            .enumerate()
                        {
                            if restored {
                                let dest = &progress_ref.destinations[idx];
                                dest.completed_files.fetch_add(1, Ordering::Relaxed);
                                dest.verified_files.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                    if let Some(journal) = &plan.journal {
                        journal.record(
                            *seq_tag,
                            rec.as_ref().is_some_and(|r| r.verified_primary),
                            rec.as_ref().is_some_and(|r| r.verified_secondary),
                            fails.iter().any(|f| f.destination_role == "primary"),
                            fails.iter().any(|f| f.destination_role == "secondary"),
                        );
                    }
                    if let Some(r) = rec {
                        local_records.push(r);
                    }
                    local_failures.extend(fails);
                }

                if let Ok(mut phase) = progress_ref.cards[c_idx].phase.lock() {
                    *phase = if cancel_ref.load(Ordering::Relaxed) {
                        "cancelled".into()
                    } else if !local_failures.is_empty() {
                        "error".into()
                    } else {
                        "done".into()
                    };
                }

                if let Ok(mut guard) = all_records_ref.lock() {
                    guard.extend(local_records);
                }
                if let Ok(mut guard) = all_failures_ref.lock() {
                    guard.extend(local_failures);
                }
            });
        }
    });

    let cancelled = cancel.load(Ordering::Relaxed);
    let copied_records = all_records.into_inner().unwrap_or_default();
    let failed_entries = all_failures.into_inner().unwrap_or_default();

    let mut warnings = Vec::new();
    if plan.journal.as_ref().is_some_and(|j| j.flush_failed()) {
        warnings.push("無法完整記錄批次進度，請重新檢查".into());
    }
    // Persist incremental ledgers for every destination that received verified files.
    for (root, primary) in [
        (primary_canon.as_ref(), true),
        (secondary_canon.as_ref(), false),
    ] {
        if let Some(dir) = root {
            if let Err(e) =
                save_destination_ledger(dir, &copied_records, primary, plan.final_max_seq)
            {
                warnings.push(format!("無法保存備份帳本：{e}"));
            }
        }
    }

    let elapsed_ms = started_at.elapsed().as_millis() as u64;
    let total_copied_bytes = progress.copied_bytes.load(Ordering::Relaxed);
    let average_speed_bps = total_copied_bytes
        .saturating_mul(1000)
        .checked_div(elapsed_ms)
        .unwrap_or(0);

    let final_snap = progress.snapshot(
        if cancelled { "cancelled" } else { "done" },
        true,
        cancelled,
    );
    progress.emit_if_due(
        app,
        if cancelled { "cancelled" } else { "done" },
        true,
        true,
        cancelled,
    );

    let mut completed = CompletedJobRecord {
        unselected_by_source: plan.summary.unselected_by_source.clone(),
        result: IngestJobResult {
            partial_verified_sources: HashMap::new(),
            job_id,
            primary_destination: plan.primary_root.to_string_lossy().into_owned(),
            secondary_destination: plan
                .secondary_root
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            total_files,
            copied_files: copied_records.len(),
            verified_files: 0,
            warnings,
            verify_mode,
            skipped_ledger: plan.skipped_ledger_count,
            skipped_dual_slot: plan.skipped_dual_slot_count,
            failed_entries,
            elapsed_ms,
            average_speed_bps,
            cancelled,
            safe_to_eject_sources: Vec::new(),
            auto_ejected_sources: Vec::new(),
            log_file_path: None,
            cards: final_snap.cards,
            destinations: final_snap.destinations,
        },
        verify_mode,
        copied_records,
        source_paths: plan.source_paths.clone(),
        final_max_seq: plan.final_max_seq,
        proofs: plan.proofs.clone(),
        destinations: std::iter::once(&plan.primary_root)
            .chain(plan.secondary_root.iter())
            .filter_map(|p| {
                crate::core::paths::directory_id(p)
                    .ok()
                    .map(|id| (p.clone(), id))
            })
            .collect(),
        inventory: plan.inventory.clone(),
    };
    finish_job(&mut completed, plan.request.auto_eject, &cancel);
    Ok(completed)
}

pub fn retry_failed_entries(
    previous: &CompletedJobRecord,
    cancel: Arc<AtomicBool>,
    app: Option<&tauri::AppHandle>,
) -> Result<CompletedJobRecord, String> {
    if previous.result.cancelled {
        return Err("批次已取消，請從「未完成批次」檢查副本後續傳".into());
    }
    if previous.result.failed_entries.is_empty() {
        return Ok(previous.clone());
    }

    let mut updated = previous.clone();
    // Drop stale warnings from the previous attempt so a clean retry can unlock Safe Eject.
    updated.result.warnings.clear();
    // A previous successful destination can change while the user fixes the other one.
    for rec in &previous.copied_records {
        for (root, written) in [
            (
                Some(&previous.result.primary_destination),
                rec.verified_primary,
            ),
            (
                previous.result.secondary_destination.as_ref(),
                rec.verified_secondary,
            ),
        ] {
            if let Some(root) = root.filter(|_| written) {
                updated.proofs.push((
                    Path::new(root).join(&rec.target_relative),
                    rec.fingerprint.clone(),
                ));
            }
        }
    }
    updated.proofs.sort_unstable();
    updated.proofs.dedup();
    let old_failures = std::mem::take(&mut updated.result.failed_entries);
    let mut remaining_failures = Vec::new();

    let started = Instant::now();
    let total_files = old_failures.len();
    let total_bytes: u64 = old_failures.iter().map(|e| e.size).sum();
    let mut copied_bytes = 0u64;

    // One target can fail on both drives. Merge both results without rescanning
    // the whole batch for every file.
    let mut recorded: HashMap<String, usize> = updated
        .copied_records
        .iter()
        .enumerate()
        .map(|(i, r)| (r.target_relative.clone(), i))
        .collect();
    let mut last_emit = Instant::now();
    let mut retry_cancelled = false;
    for (idx, entry) in old_failures.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            retry_cancelled = true;
            remaining_failures.push(entry);
            continue;
        }
        let dest_root = PathBuf::from(&entry.destination_root);
        let retry_res: Result<String, String> = (|| {
            if let Some((_, path, _)) = previous.source_paths.get(&entry.source_id) {
                super::volumes::check_volume(&entry.source_id, path)?;
            }
            let dest_canon = prepare_destination_root(&dest_root)?;
            let (part_path, final_path) = prepare_target_paths(
                &dest_canon,
                &entry.target_relative,
                &updated.result.job_id,
                idx + 100_000,
                &entry.destination_role,
            )?;
            let mut src = fs::File::open(&entry.source_path)
                .map_err(|e| format!("重試無法讀取來源檔案：{e}"))?;
            let mut dst =
                fs::File::create_new(&part_path).map_err(|e| format!("重試無法建立暫存檔：{e}"))?;
            let _cleanup =
                tempfile::TempPath::try_from_path(&part_path).map_err(|e| e.to_string())?;
            let mut hasher = blake3::Hasher::new();
            let mut buf = transfer_buffer(entry.size);
            let mut written = 0u64;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    drop(dst);
                    let _ = fs::remove_file(&part_path);
                    return Err("已取消補傳".into());
                }
                let n = src
                    .read(&mut buf)
                    .map_err(|e| format!("重試讀取失敗：{e}"))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                if let Err(error) = dst.write_all(&buf[..n]) {
                    drop(dst);
                    let _ = fs::remove_file(&part_path);
                    return Err(format!("重試寫入失敗：{error}"));
                }
                written = written.saturating_add(n as u64);
                copied_bytes = copied_bytes.saturating_add(n as u64);
            }
            dst.sync_all().map_err(|e| e.to_string())?;
            drop(dst);
            let hash = hasher.finalize().to_hex().to_string();
            if written != entry.size
                || hash != entry.fingerprint
                || !src.metadata().is_ok_and(|m| {
                    m.len() == entry.size
                        && crate::core::paths::modified_at(&m) == entry.modified_at
                })
            {
                return Err("補傳來源已變更，請重新掃描".into());
            }
            if let Err(error) = finalize_part_file(
                &part_path,
                &final_path,
                &hash,
                written,
                entry.modified_at,
                updated.verify_mode,
                &cancel,
            ) {
                let _ = fs::remove_file(&part_path);
                return Err(error);
            }
            Ok(hash)
        })();

        match retry_res {
            Ok(hash) => {
                let is_primary = entry.destination_role == "primary";
                let rec = IngestCopiedRecord {
                    source_id: entry.source_id.clone(),
                    source_label: entry.source_label.clone(),
                    source_relative: updated
                        .source_paths
                        .get(&entry.source_id)
                        .and_then(|(_, root, _)| {
                            Path::new(&entry.source_path).strip_prefix(root).ok()
                        })
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_default(),
                    target_relative: entry.target_relative.clone(),
                    size: entry.size,
                    blake3: hash,
                    fingerprint: entry.fingerprint.clone(),
                    verified_primary: is_primary,
                    verified_secondary: !is_primary,
                };
                if let Some(&index) = recorded.get(&entry.target_relative) {
                    let existing = &mut updated.copied_records[index];
                    if is_primary {
                        existing.verified_primary = true;
                    } else {
                        existing.verified_secondary = true;
                    }
                } else {
                    recorded.insert(rec.target_relative.clone(), updated.copied_records.len());
                    updated.copied_records.push(rec);
                }
                if let Some(dest) = updated
                    .result
                    .destinations
                    .iter_mut()
                    .find(|d| d.role == entry.destination_role)
                {
                    dest.completed_files += 1;
                    dest.copied_bytes = dest.copied_bytes.saturating_add(entry.size);
                    dest.failed_files = dest.failed_files.saturating_sub(1);
                    if updated.verify_mode == IngestVerifyMode::ReadBack {
                        dest.verified_files += 1;
                    }
                }
            }
            Err(error) => {
                let mut failed = entry;
                if cancel.load(Ordering::Relaxed) {
                    retry_cancelled = true;
                } else {
                    failed.error = error;
                }
                remaining_failures.push(failed);
            }
        }

        if let Some(handle) = app
            .filter(|_| idx + 1 == total_files || last_emit.elapsed() >= Duration::from_millis(100))
        {
            last_emit = Instant::now();
            let elapsed_secs = started.elapsed().as_secs_f64().max(0.001);
            let _ = handle.emit(
                "cadris://ingest-progress",
                IngestProgressEvent {
                    job_id: updated.result.job_id.clone(),
                    phase: "copying".into(),
                    processed_files: idx + 1,
                    total_files,
                    copied_bytes,
                    total_bytes,
                    speed_bps: (copied_bytes as f64 / elapsed_secs) as u64,
                    eta_seconds: None,
                    cards: updated.result.cards.clone(),
                    destinations: updated.result.destinations.clone(),
                    done: idx + 1 == total_files,
                    cancelled: cancel.load(Ordering::Relaxed),
                },
            );
        }
    }

    // A prior ledger write may have failed even on the destination that did not need a retry.
    for (root, primary) in [
        (Some(&updated.result.primary_destination), true),
        (updated.result.secondary_destination.as_ref(), false),
    ] {
        if let Some(dir) = root {
            if let Err(e) = save_destination_ledger(
                Path::new(dir),
                &updated.copied_records,
                primary,
                updated.final_max_seq,
            ) {
                updated
                    .result
                    .warnings
                    .push(format!("無法保存備份帳本：{e}"));
            }
        }
    }
    // Only mark the overall batch cancelled when retry was cancelled with no remaining failures
    // (otherwise keeping `failed_entries` non-empty already blocks Safe Eject and allows another retry).
    updated.result.failed_entries = remaining_failures;
    let finish_cancel = AtomicBool::new(
        (retry_cancelled || cancel.load(Ordering::Relaxed))
            && updated.result.failed_entries.is_empty(),
    );
    for card in &mut updated.result.cards {
        card.failed_files = updated
            .result
            .failed_entries
            .iter()
            .filter(|e| e.source_id == card.source_id)
            .map(|e| &e.target_relative)
            .collect::<std::collections::HashSet<_>>()
            .len();
        card.completed_files = card.total_files.saturating_sub(card.failed_files);
        card.phase = if card.failed_files == 0 {
            "done"
        } else {
            "error"
        }
        .into();
    }
    for dest in std::iter::once(&updated.result.primary_destination)
        .chain(updated.result.secondary_destination.iter())
    {
        let p = PathBuf::from(dest);
        if !updated.destinations.iter().any(|(path, _)| *path == p) {
            if let Ok(id) = crate::core::paths::directory_id(&p) {
                updated.destinations.push((p, id));
            }
        }
    }
    finish_job(&mut updated, false, &finish_cancel);

    Ok(updated)
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn sanitize_markdown_cell(value: &str) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .map(|ch| match ch {
            '|' => '｜',
            '`' => '\'',
            _ => ch,
        })
        .collect()
}

pub fn export_ingest_report(
    record: &CompletedJobRecord,
    format: &str,
    output_path: &str,
) -> Result<IngestReportExportResult, String> {
    let target = PathBuf::from(output_path.trim());
    let ext = match format {
        "mhl" => "mhl",
        "markdown" => "md",
        _ => return Err("不支援的報表格式".into()),
    };
    if !target
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case(ext))
    {
        return Err(format!("請選擇 .{ext} 報表檔名"));
    }
    if target.as_os_str().is_empty() {
        return Err("請選擇報表匯出路徑".into());
    }
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("無法建立報表輸出目錄：{e}"))?;
        }
    }
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() {
            return Err("拒絕覆寫符號連結檔案".into());
        }
    }

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let now_display = CivilDateTime::from_epoch_seconds(now_secs).format_display();

    let content = match format {
        "mhl" => {
            let mut xml = String::new();
            xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
            xml.push_str("<hashlist version=\"1.1\">\n");
            xml.push_str("  <creatorinfo>\n");
            xml.push_str("    <tool>Cadris Multi-Card Ingest</tool>\n");
            xml.push_str(&format!(
                "    <version>{}</version>\n",
                env!("CARGO_PKG_VERSION")
            ));
            xml.push_str(&format!(
                "    <creationdate>{}</creationdate>\n",
                escape_xml(&now_display.replace(' ', "T"))
            ));
            xml.push_str("  </creatorinfo>\n");
            for item in &record.copied_records {
                xml.push_str("  <hash>\n");
                xml.push_str(&format!(
                    "    <file>{}</file>\n",
                    escape_xml(&item.target_relative)
                ));
                xml.push_str(&format!("    <size>{}</size>\n", item.size));
                if !item.blake3.is_empty() {
                    xml.push_str(&format!(
                        "    <blake3>{}</blake3>\n",
                        escape_xml(&item.blake3)
                    ));
                }
                xml.push_str("  </hash>\n");
            }
            xml.push_str("</hashlist>\n");
            xml
        }
        "markdown" => {
            let mut md = String::new();
            md.push_str("# Cadris 多卡讀取備份交接報告\n\n");
            md.push_str(&format!(
                "- **批次編號**：`{}`\n",
                sanitize_markdown_cell(&record.result.job_id)
            ));
            md.push_str(&format!("- **報告時間**：{}\n", now_display));
            md.push_str(&format!(
                "- **主目的地**：`{}`\n",
                sanitize_markdown_cell(&record.result.primary_destination)
            ));
            if let Some(ref sec) = record.result.secondary_destination {
                md.push_str(&format!(
                    "- **副目的地**：`{}`\n",
                    sanitize_markdown_cell(sec)
                ));
            }
            md.push_str(&format!(
                "- **統計摘要**：至少寫入一處 {} 檔（回讀校驗通過 {} 檔）、略過已備份 {} 檔、雙卡槽去重 {} 檔、失敗 {} 筆\n",
                record.result.copied_files,
                record.result.verified_files,
                record.result.skipped_ledger,
                record.result.skipped_dual_slot,
                record.result.failed_entries.len()
            ));
            md.push_str(&format!(
                "- **平均速率**：{:.1} MB/s（耗時 {:.1} 秒）\n\n",
                record.result.average_speed_bps as f64 / (1024.0 * 1024.0),
                record.result.elapsed_ms as f64 / 1000.0
            ));

            if record.result.cancelled {
                md.push_str("已取消，請從「未完成批次」檢查副本後續傳，或重新規劃未完成項目。\n\n");
            }
            for warning in &record.result.warnings {
                md.push_str(&format!("- {}\n", sanitize_markdown_cell(warning)));
            }
            if !record.unselected_by_source.is_empty() {
                md.push_str("**部分備份，請保留卡內原檔，切勿格式化。**\n\n");
                for card in &record.result.cards {
                    if let Some(n) = record.unselected_by_source.get(&card.source_id) {
                        md.push_str(&format!(
                            "- {} 有 {n} 檔未納入本次備份。\n",
                            sanitize_markdown_cell(&card.label)
                        ));
                    }
                }
                md.push('\n');
            }
            md.push_str("## 來源記憶卡摘要\n\n");
            md.push_str("| 卡片 | 成功 | 略過 | 失敗 | 狀態 |\n|---|---:|---:|---:|---|\n");
            for card in &record.result.cards {
                md.push_str(&format!(
                    "| {} | {} | {} | {} | {} |\n",
                    sanitize_markdown_cell(&card.label),
                    card.completed_files,
                    card.skipped_files,
                    card.failed_files,
                    sanitize_markdown_cell(&card.phase)
                ));
            }
            md.push('\n');

            if !record.result.failed_entries.is_empty() {
                md.push_str("## 失敗清單\n\n");
                for fail in &record.result.failed_entries {
                    md.push_str(&format!(
                        "- `[{}]` `{}` → `{}`：{}\n",
                        sanitize_markdown_cell(&fail.destination_role),
                        sanitize_markdown_cell(&fail.source_path),
                        sanitize_markdown_cell(&fail.target_relative),
                        sanitize_markdown_cell(&fail.error)
                    ));
                }
                md.push('\n');
            }

            md.push_str("## 新舊檔名對照表（Rename Map）\n\n");
            md.push_str("| 來源卡 | 原相對路徑 | 目標相對路徑 | 大小 (Bytes) | BLAKE3 |\n|---|---|---|---:|---|\n");
            for item in record.copied_records.iter().take(500) {
                let short_hash = if item.blake3.len() >= 12 {
                    &item.blake3[..12]
                } else {
                    &item.blake3
                };
                md.push_str(&format!(
                    "| {} | `{}` | `{}` | {} | `{}` |\n",
                    sanitize_markdown_cell(&item.source_label),
                    sanitize_markdown_cell(&item.source_relative),
                    sanitize_markdown_cell(&item.target_relative),
                    item.size,
                    short_hash
                ));
            }
            if record.copied_records.len() > 500 {
                md.push_str(&format!(
                    "\n> 另有 {} 筆完整紀錄保存於 `{}`。\n",
                    record.copied_records.len() - 500,
                    record
                        .result
                        .log_file_path
                        .as_deref()
                        .unwrap_or(".cadris/ingest-logs/")
                ));
            }
            md
        }
        _ => return Err("不支援的報表格式（請選擇 mhl 或 markdown）".into()),
    };

    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut report = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    report
        .write_all(content.as_bytes())
        .and_then(|()| report.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    crate::core::paths::persist_named_temp_noclobber(report, &target)
        .map_err(|e| format!("寫入報表檔案失敗：{e}"))?;
    Ok(IngestReportExportResult {
        path: target.to_string_lossy().into_owned(),
        format: format.to_string(),
        entry_count: record.copied_records.len(),
    })
}

#[test]
fn readback_observes_cancellation_before_publication() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("part");
    let dest = d.path().join("verified");
    fs::write(&src, b"data").unwrap();
    let hash = crate::core::paths::file_blake3_hex(&src).unwrap();
    assert!(finalize_part_file(
        &src,
        &dest,
        &hash,
        4,
        0,
        IngestVerifyMode::ReadBack,
        &AtomicBool::new(true)
    )
    .is_err());
    assert!(!dest.exists());
}
