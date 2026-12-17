use super::types::{
    IngestBrowseFile, IngestDateBucket, IngestDateFilter, IngestPlannedFolderSummary,
};
use crate::core::{
    ingest::{
        datetime::{format_subsec_token, parse_subsec_ms, CivilDateTime},
        types::{
            ClockSyncCompareResult, IngestCameraSummary, IngestDestinationSpace, IngestExtCase,
            IngestFolderMode, IngestMediaKind, IngestPlanPreviewItem, IngestPlanRequest,
            IngestPlanSummary, IngestRenameMode, IngestScanFile, IngestScanResult,
            IngestSourceInput, IngestSourceSummary,
        },
    },
    paths::{modified_at, validate_relative_path, IMAGE_EXTENSIONS},
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use walkdir::{DirEntry, WalkDir};

pub const EXTRA_PHOTO_EXTENSIONS: &[&str] = &["hif", "pef", "srw", "nrw", "iiq", "3fr"];
pub const RAW_EXTENSIONS: &[&str] = &[
    "dng", "raf", "cr3", "cr2", "nef", "arw", "orf", "rw2", "pef", "srw", "nrw", "iiq", "3fr",
];
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mxf", "crm", "avi", "mts", "m2ts", "m4v", "insv", "r3d", "braw",
];
pub const SIDECAR_EXTENSIONS: &[&str] = &["xmp", "wav", "srt", "thm"];

const PREVIEW_LIMIT: usize = 300;
const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestLedgerEntry {
    pub target_relative: String,
    pub blake3: String,
    pub size: u64,
    pub ingested_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestLedger {
    pub version: u32,
    pub max_seq: u32,
    pub entries: HashMap<String, IngestLedgerEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlannedCopyItem {
    #[serde(skip)]
    pub restored_primary: bool,
    #[serde(skip)]
    pub restored_secondary: bool,
    pub source_id: String,
    pub source_label: String,
    pub source_path: PathBuf,
    pub source_relative: String,
    pub target_relative: String,
    pub size: u64,
    pub modified_at: u64,
    pub fingerprint: String,
    pub conflict_renamed: bool,
    pub need_primary: bool,
    pub need_secondary: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BuiltIngestPlan {
    #[serde(skip)]
    pub journal: Option<std::sync::Arc<super::recovery::Journal>>,
    pub plan_id: String,
    pub request: IngestPlanRequest,
    pub primary_root: PathBuf,
    pub secondary_root: Option<PathBuf>,
    pub items: Vec<PlannedCopyItem>,
    pub proofs: Vec<(PathBuf, String)>,
    pub skipped_ledger_count: usize,
    pub skipped_dual_slot_count: usize,
    pub skipped_per_card: HashMap<String, usize>,
    pub inventory: std::sync::Arc<SourceInventory>,
    pub source_paths: HashMap<String, (String, PathBuf, bool)>,
    pub final_max_seq: u32,
    pub summary: IngestPlanSummary,
}

#[derive(Clone, Debug)]
pub struct CachedScan {
    pub scan_id: String,
    pub files: Vec<IngestScanFile>,
    pub source_meta: HashMap<String, (String, PathBuf, bool)>,
}

pub fn classify_extension(ext_lower: &str) -> Option<(IngestMediaKind, bool)> {
    if VIDEO_EXTENSIONS.contains(&ext_lower) {
        return Some((IngestMediaKind::Video, false));
    }
    if IMAGE_EXTENSIONS.contains(&ext_lower) || EXTRA_PHOTO_EXTENSIONS.contains(&ext_lower) {
        return Some((IngestMediaKind::Photo, RAW_EXTENSIONS.contains(&ext_lower)));
    }
    if SIDECAR_EXTENSIONS.contains(&ext_lower) {
        return Some((IngestMediaKind::Sidecar, false));
    }
    None
}

fn allow_entry(entry: &DirEntry) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if name.starts_with('.') {
        return false;
    }
    // Skip macOS Spotlight / Trash and Windows System Volume Information.
    let lower = name.to_ascii_lowercase();
    !matches!(
        lower.as_str(),
        "system volume information" | "$recycle.bin" | "thumbs.db"
    )
}

fn read_head(file: &mut fs::File, size: u64) -> Option<Vec<u8>> {
    let mut head = vec![0; size.min(64 * 1024) as usize];
    file.read_exact(&mut head).ok()?;
    Some(head)
}

fn exif_str(exif: &exif::Exif, tag: exif::Tag) -> Option<String> {
    exif.get_field(tag, exif::In::PRIMARY)
        .map(|field| field.display_value().to_string())
        .map(|val| val.trim().trim_matches('"').trim().to_string())
        .filter(|val| !val.is_empty())
}

struct ExtractedExif {
    captured_at: Option<String>,
    subsec: Option<String>,
    camera_make: Option<String>,
    camera_model: Option<String>,
    camera_serial: Option<String>,
}

fn read_file_exif(file: &mut fs::File, head: &[u8], file_size: u64) -> ExtractedExif {
    let parsed = crate::core::thumbnails::read_bounded_exif(file, head, file_size);
    let Some(exif_data) = parsed else {
        return ExtractedExif {
            captured_at: None,
            subsec: None,
            camera_make: None,
            camera_model: None,
            camera_serial: None,
        };
    };

    let captured_at = exif_str(&exif_data, exif::Tag::DateTimeOriginal)
        .or_else(|| exif_str(&exif_data, exif::Tag::DateTimeDigitized))
        .or_else(|| exif_str(&exif_data, exif::Tag::DateTime));
    let subsec = exif_str(&exif_data, exif::Tag::SubSecTimeOriginal)
        .or_else(|| exif_str(&exif_data, exif::Tag::SubSecTimeDigitized))
        .or_else(|| exif_str(&exif_data, exif::Tag::SubSecTime));
    let camera_make = exif_str(&exif_data, exif::Tag::Make);
    let camera_model = exif_str(&exif_data, exif::Tag::Model);
    let camera_serial = exif_str(&exif_data, exif::Tag::BodySerialNumber);

    ExtractedExif {
        captured_at,
        subsec,
        camera_make,
        camera_model,
        camera_serial,
    }
}

fn check_magic_health(ext_lower: &str, size: u64, head: &[u8]) -> Option<String> {
    if size == 0 {
        return Some("檔案大小為 0 位元組（空檔或寫入中斷）".into());
    }
    if matches!(ext_lower, "jpg" | "jpeg") && head.len() >= 3 && head[0..3] != [0xFF, 0xD8, 0xFF] {
        return Some("JPEG 檔頭魔術位元組異常，檔案可能已損毀".into());
    }
    if ext_lower == "png" && head.len() >= 4 && head[0..4] != [0x89, 0x50, 0x4E, 0x47] {
        return Some("PNG 檔頭異常，檔案可能已損毀".into());
    }
    None
}

fn compact_camera_label(make: Option<&str>, model: Option<&str>) -> String {
    match (make, model) {
        (Some(mk), Some(md)) => {
            if md
                .to_ascii_lowercase()
                .starts_with(&mk.to_ascii_lowercase())
            {
                md.to_string()
            } else {
                format!("{mk} {md}")
            }
        }
        (None, Some(md)) => md.to_string(),
        (Some(mk), None) => mk.to_string(),
        (None, None) => "未知機型".to_string(),
    }
}

fn build_camera_key(make: Option<&str>, model: Option<&str>, serial: Option<&str>) -> String {
    let base = compact_camera_label(make, model);
    match serial {
        Some(ser) if !ser.is_empty() => format!("{base} #{ser}"),
        _ => base,
    }
}

struct RawWalkEntry {
    path: PathBuf,
    relative_path: String,
    file_name: String,
    stem: String,
    extension: String,
    media_kind: IngestMediaKind,
    is_raw: bool,
    size: u64,
    mtime: u64,
}

pub type SourceInventory = HashMap<String, BTreeMap<String, (u64, u64)>>;

pub fn check_inventory(inventory: &SourceInventory, id: &str, path: &Path) -> Result<(), String> {
    let expected = inventory.get(id).ok_or("來源掃描紀錄已失效")?;
    let current = list_source_media(path)?;
    if current.len() != expected.len()
        || current
            .iter()
            .any(|f| expected.get(&f.relative_path) != Some(&(f.size, f.mtime)))
    {
        return Err("來源媒體清單或檔案已變更，請重新掃描後再退卡".into());
    }
    Ok(())
}

fn list_source_media(root: &Path) -> Result<Vec<RawWalkEntry>, String> {
    if !root.is_dir() {
        return Err(format!("無法開啟來源資料夾或記憶卡：{}", root.display()));
    }

    let mut raw_entries: Vec<RawWalkEntry> = Vec::new();

    for entry in WalkDir::new(root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(allow_entry)
    {
        let entry = match entry {
            Ok(item) => item,
            Err(error) => return Err(format!("來源掃描不完整，請重新掃描：{error}")),
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.into_path();
        let Some(ext_raw) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        let ext_owned = ext_raw.to_string();
        let ext_lower = ext_owned.to_ascii_lowercase();
        let Some((media_kind, is_raw)) = classify_extension(&ext_lower) else {
            continue;
        };
        let meta = fs::metadata(&path).map_err(|e| format!("無法確認來源檔案：{e}"))?;
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let relative_path = rel
            .to_str()
            .ok_or("來源檔名不是有效的 UTF-8，無法安全規劃")?;
        #[cfg(not(windows))]
        if relative_path.contains('\\') {
            return Err("來源檔名含反斜線，無法安全規劃".into());
        }
        let relative_path = relative_path.replace('\\', "/");
        let file_name = path
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_string();
        let stem = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_string();
        raw_entries.push(RawWalkEntry {
            path,
            relative_path,
            file_name,
            stem,
            extension: ext_owned,
            media_kind,
            is_raw,
            size: meta.len(),
            mtime: modified_at(&meta),
        });
    }

    Ok(raw_entries)
}

fn scan_single_source(source: &IngestSourceInput) -> Result<Vec<IngestScanFile>, String> {
    let raw_entries = list_source_media(Path::new(&source.path))?;
    let source_id = source.id.clone();
    let source_label = source.label.clone();

    let files: Vec<IngestScanFile> = raw_entries
        .into_par_iter()
        .map(
            |RawWalkEntry {
                 path,
                 relative_path,
                 file_name,
                 stem,
                 extension: ext_raw,
                 media_kind,
                 is_raw,
                 size,
                 mtime,
             }| {
                let ext_lower = ext_raw.to_ascii_lowercase();
                let mut file = fs::File::open(&path).map_err(|e| format!("無法讀取來源：{e}"))?;
                let head = read_head(&mut file, size)
                    .ok_or_else(|| "來源檔不完整，請重新掃描".to_string())?;
                let mut hash = blake3::Hasher::new();
                hash.update(&head);
                let len = std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
                if len + head.len() as u64 != size {
                    return Err("掃描期間來源檔案大小改變，請重新掃描".into());
                }
                let fp = hash.finalize().to_hex().to_string();
                let exif = if media_kind == IngestMediaKind::Photo {
                    read_file_exif(&mut file, &head, size)
                } else {
                    ExtractedExif {
                        captured_at: None,
                        subsec: None,
                        camera_make: None,
                        camera_model: None,
                        camera_serial: None,
                    }
                };
                Ok(finish_scan_file(
                    &source_id,
                    &source_label,
                    path,
                    relative_path,
                    file_name,
                    stem,
                    ext_raw,
                    &ext_lower,
                    media_kind,
                    is_raw,
                    size,
                    mtime,
                    fp,
                    Some(&head),
                    exif,
                ))
            },
        )
        .collect::<Result<_, String>>()?;

    Ok(files)
}

#[allow(clippy::too_many_arguments)]
fn finish_scan_file(
    source_id: &str,
    source_label: &str,
    path: PathBuf,
    relative_path: String,
    file_name: String,
    stem: String,
    extension: String,
    ext_lower: &str,
    media_kind: IngestMediaKind,
    is_raw: bool,
    size: u64,
    mtime: u64,
    fingerprint: String,
    head: Option<&[u8]>,
    exif: ExtractedExif,
) -> IngestScanFile {
    let parsed_dt = exif.captured_at.as_deref().and_then(CivilDateTime::parse);
    let subsec_ms = parse_subsec_ms(exif.subsec.as_deref());
    let captured_epoch_ms = parsed_dt.map(|dt| dt.to_epoch_seconds() * 1000 + i64::from(subsec_ms));

    let mut health_warning = head.and_then(|buf| check_magic_health(ext_lower, size, buf));
    if health_warning.is_none() {
        if let Some(dt) = parsed_dt {
            health_warning = dt.is_anomalous();
        }
    }

    let parent_dir = Path::new(&relative_path)
        .parent()
        .map(|p| p.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let pair_key = format!(
        "{}::{}::{}",
        source_id,
        parent_dir,
        stem.to_ascii_lowercase()
    );
    let camera_key = build_camera_key(
        exif.camera_make.as_deref(),
        exif.camera_model.as_deref(),
        exif.camera_serial.as_deref(),
    );

    IngestScanFile {
        source_id: source_id.to_string(),
        source_label: source_label.to_string(),
        absolute_path: path.to_string_lossy().into_owned(),
        relative_path,
        file_name,
        stem,
        extension,
        media_kind,
        is_raw,
        size,
        modified_at: mtime,
        fingerprint,
        captured_at: parsed_dt.map(CivilDateTime::format_display),
        subsec: exif.subsec,
        captured_epoch_ms,
        camera_make: exif.camera_make,
        camera_model: exif.camera_model,
        camera_serial: exif.camera_serial,
        camera_key,
        pair_key,
        health_warning,
    }
}

fn pair_anchor<'a>(members: &mut [&'a IngestScanFile]) -> &'a IngestScanFile {
    // Order members deterministically: RAW photo -> JPEG photo -> Video -> Sidecar.
    members.sort_by_key(|f| match (f.media_kind, f.is_raw) {
        (IngestMediaKind::Photo, true) => 0u8,
        (IngestMediaKind::Photo, false) => 1,
        (IngestMediaKind::Video, _) => 2,
        (IngestMediaKind::Sidecar, _) => 3,
    });

    members
        .iter()
        .find(|f| f.captured_at.is_some())
        .copied()
        .unwrap_or(members[0])
}

fn capture_time(file: &IngestScanFile) -> (CivilDateTime, bool) {
    if let Some(dt) = file.captured_at.as_deref().and_then(CivilDateTime::parse) {
        return (dt, false);
    }
    (local_modified_time(file.modified_at), true)
}

fn local_modified_time(seconds: u64) -> CivilDateTime {
    let timestamp = seconds as i64;
    let local = chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .naive_local()
                .and_utc()
                .timestamp()
        })
        .unwrap_or(timestamp);
    CivilDateTime::from_epoch_seconds(local)
}

fn browse_files(
    files: &[IngestScanFile],
    sources: &[IngestSourceInput],
) -> (Vec<IngestBrowseFile>, Vec<IngestDateBucket>) {
    let mut pairs: BTreeMap<&str, Vec<&IngestScanFile>> = BTreeMap::new();
    for f in files {
        pairs.entry(&f.pair_key).or_default().push(f);
    }
    let mut entries = Vec::with_capacity(files.len());
    let mut buckets = BTreeMap::new();
    for mut group in pairs.into_values() {
        let anchor = pair_anchor(&mut group);
        let (dt, _) = capture_time(anchor);
        let offset = sources
            .iter()
            .find(|s| s.id == anchor.source_id)
            .map_or(0, |s| s.offset_seconds);
        let date = dt.add_seconds(offset).format_display()[..10].to_string();
        let bucket = buckets
            .entry(date.clone())
            .or_insert_with(|| IngestDateBucket {
                date: date.clone(),
                file_count: 0,
                total_bytes: 0,
            });
        for f in group {
            bucket.file_count += 1;
            bucket.total_bytes += f.size;
            entries.push(IngestBrowseFile {
                source_id: f.source_id.clone(),
                relative_path: f.relative_path.clone(),
                file_name: f.file_name.clone(),
                extension: f.extension.clone(),
                media_kind: f.media_kind,
                is_raw: f.is_raw,
                size: f.size,
                modified_at: f.modified_at,
                captured_date: date.clone(),
                captured_display: dt.format_display(),
                camera_key: anchor.camera_key.clone(),
                pair_key: f.pair_key.clone(),
                health_warning: f.health_warning.clone(),
            });
        }
    }
    (entries, buckets.into_values().rev().collect())
}

pub fn scan_sources(
    scan_id: String,
    sources: &[IngestSourceInput],
) -> Result<(CachedScan, IngestScanResult), String> {
    if sources.is_empty() {
        return Err("請至少選擇一張記憶卡或來源資料夾".into());
    }

    let mut all_files = Vec::new();
    let mut source_summaries = Vec::new();
    let mut source_meta = HashMap::new();
    let mut global_warnings = Vec::new();

    for source in sources {
        super::volumes::check_volume(&source.id, Path::new(&source.path))?;
        let files = scan_single_source(source)?;
        source_meta.insert(
            source.id.clone(),
            (
                source.label.clone(),
                PathBuf::from(&source.path),
                source.removable,
            ),
        );
        let mut photo_count = 0usize;
        let mut video_count = 0usize;
        let mut sidecar_count = 0usize;
        let mut total_bytes = 0u64;
        let mut missing_exif_count = 0usize;
        let mut warning_count = 0usize;
        let mut cam_set = BTreeSet::new();

        for file in &files {
            total_bytes = total_bytes.saturating_add(file.size);
            match file.media_kind {
                IngestMediaKind::Photo => {
                    photo_count += 1;
                    if file.captured_at.is_none() {
                        missing_exif_count += 1;
                    }
                    if file.camera_key != "未知機型" {
                        cam_set.insert(file.camera_key.clone());
                    }
                }
                IngestMediaKind::Video => video_count += 1,
                IngestMediaKind::Sidecar => sidecar_count += 1,
            }
            if let Some(warn) = &file.health_warning {
                warning_count += 1;
                if global_warnings.len() < 30 {
                    global_warnings
                        .push(format!("{} / {}：{}", source.label, file.file_name, warn));
                }
            }
        }

        source_summaries.push(IngestSourceSummary {
            source_id: source.id.clone(),
            label: source.label.clone(),
            path: source.path.clone(),
            removable: source.removable,
            photo_count,
            video_count,
            sidecar_count,
            total_bytes,
            missing_exif_count,
            warning_count,
            cameras: cam_set.into_iter().collect(),
        });
        all_files.extend(files);
    }

    // Aggregate detected cameras across all cards for multi-camera clock sync UI.
    #[derive(Default)]
    struct CameraAcc {
        source_ids: BTreeSet<String>,
        file_count: usize,
        earliest: Option<String>,
        latest: Option<String>,
    }
    let mut cam_map: BTreeMap<String, CameraAcc> = BTreeMap::new();
    for file in &all_files {
        if file.media_kind != IngestMediaKind::Photo {
            continue;
        }
        let entry = cam_map.entry(file.camera_key.clone()).or_default();
        entry.source_ids.insert(file.source_id.clone());
        entry.file_count += 1;
        if let Some(cap) = &file.captured_at {
            if entry.earliest.as_ref().is_none_or(|cur| cap < cur) {
                entry.earliest = Some(cap.clone());
            }
            if entry.latest.as_ref().is_none_or(|cur| cap > cur) {
                entry.latest = Some(cap.clone());
            }
        }
    }

    let cameras: Vec<IngestCameraSummary> = cam_map
        .into_iter()
        .map(|(camera_key, acc)| IngestCameraSummary {
            display_name: camera_key.clone(),
            camera_key,
            source_ids: acc.source_ids.into_iter().collect(),
            file_count: acc.file_count,
            earliest_capture: acc.earliest,
            latest_capture: acc.latest,
        })
        .collect();

    let total_files = all_files.len();
    let total_bytes: u64 = all_files.iter().map(|f| f.size).sum();

    let (files, available_dates) = browse_files(&all_files, sources);
    let cached = CachedScan {
        scan_id: scan_id.clone(),
        files: all_files,
        source_meta,
    };
    let result = IngestScanResult {
        files,
        available_dates,
        scan_id,
        sources: source_summaries,
        cameras,
        total_files,
        total_bytes,
        warnings: global_warnings,
    };
    Ok((cached, result))
}

pub fn compare_reference_shots(
    file_a: &str,
    file_b: &str,
) -> Result<ClockSyncCompareResult, String> {
    let dt_a = read_single_file_capture_time(Path::new(file_a))
        .ok_or_else(|| format!("無法讀取參考照 A 的拍攝時間：{file_a}"))?;
    let dt_b = read_single_file_capture_time(Path::new(file_b))
        .ok_or_else(|| format!("無法讀取參考照 B 的拍攝時間：{file_b}"))?;
    // Adding offset_seconds to Camera B aligns Camera B's clock to Camera A.
    let offset_seconds = dt_a.to_epoch_seconds() - dt_b.to_epoch_seconds();
    Ok(ClockSyncCompareResult {
        file_a_captured: dt_a.format_display(),
        file_b_captured: dt_b.format_display(),
        offset_seconds,
    })
}

fn read_single_file_capture_time(path: &Path) -> Option<CivilDateTime> {
    let meta = fs::metadata(path).ok()?;
    let size = meta.len();
    if let Ok(mut file) = fs::File::open(path) {
        if let Some(head) = read_head(&mut file, size) {
            let exif = read_file_exif(&mut file, &head, size);
            if let Some(dt) = exif.captured_at.as_deref().and_then(CivilDateTime::parse) {
                return Some(dt);
            }
        }
    }
    Some(local_modified_time(modified_at(&meta)))
}

pub fn load_destination_ledger(dest_root: &Path) -> Result<IngestLedger, String> {
    let mut path = dest_root.to_path_buf();
    let empty = || IngestLedger {
        version: 1,
        max_seq: 0,
        entries: HashMap::new(),
    };
    // Only a missing ledger is new. A damaged or newer ledger must never be reset.
    for name in [".cadris", "ingest-logs", "ledger.json"] {
        path.push(name);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(empty()),
            // An unavailable secondary is handled by the per-destination copy path.
            Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => return Ok(empty()),
            Err(e) => return Err(format!("無法檢查備份帳本：{e}")),
            Ok(m) if m.is_symlink() => return Err("備份帳本路徑不可為符號連結".into()),
            Ok(m) if name == "ledger.json" && !m.is_file() => {
                return Err("備份帳本不是一般檔案".into())
            }
            Ok(_) => {}
        }
    }
    let file = fs::File::open(&path).map_err(|e| format!("無法讀取備份帳本：{e}"))?;
    let mut ledger: IngestLedger = serde_json::from_reader(std::io::BufReader::new(file))
        .map_err(|e| format!("無法解析既有備份帳本，已保留原檔：{e}"))?;
    if ledger.version > 1 {
        return Err("備份帳本版本過新，請升級 Cadris".into());
    }
    // Older ledgers used a sampled key. Only migrate entries with a full digest.
    ledger.entries = ledger
        .entries
        .into_values()
        .filter(|e| !e.blake3.is_empty())
        .map(|e| (e.blake3.clone(), e))
        .collect();
    Ok(ledger)
}

fn ledger_has_live_file(
    dest_root: &Path,
    ledger: &IngestLedger,
    fingerprint: &str,
    size: u64,
    proofs: &mut Vec<(PathBuf, String)>,
) -> bool {
    let Some(entry) = ledger.entries.get(fingerprint) else {
        return false;
    };
    if entry.size != size {
        return false;
    }
    let Ok(rel) = validate_relative_path(&entry.target_relative) else {
        return false;
    };
    let target = dest_root.join(rel);
    if !target
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == size)
        || !fs::canonicalize(dest_root)
            .is_ok_and(|root| fs::canonicalize(&target).is_ok_and(|p| p.starts_with(root)))
        || !crate::core::paths::file_blake3_hex(&target).is_ok_and(|h| h == fingerprint)
    {
        return false;
    }
    proofs.push((target, fingerprint.to_string()));
    true
}

pub fn sanitize_segment(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut last_was_sep = false;
    for ch in raw.chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !last_was_sep && !cleaned.is_empty() {
                cleaned.push('_');
                last_was_sep = true;
            }
            continue;
        }
        cleaned.push(ch);
        last_was_sep = ch == '_';
    }
    let mut trimmed = cleaned
        .trim_matches(|ch: char| ch.is_whitespace() || ch == '.' || ch == '_')
        .to_string();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        trimmed = fallback.to_string();
    }
    if trimmed.chars().count() > 64 {
        trimmed = trimmed.chars().take(64).collect();
    }
    let upper = trimmed.to_ascii_uppercase();
    if RESERVED_WINDOWS_NAMES.contains(&upper.as_str()) {
        trimmed = format!("_{trimmed}");
    }
    trimmed
}

fn extract_trailing_digits(stem: &str) -> String {
    let rev_digits: String = stem
        .chars()
        .rev()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    if rev_digits.is_empty() {
        sanitize_segment(stem, "0000")
    } else {
        rev_digits.chars().rev().collect()
    }
}

fn format_extension(ext: &str, mode: IngestExtCase) -> String {
    match mode {
        IngestExtCase::Keep => ext.to_string(),
        IngestExtCase::Lower => ext.to_ascii_lowercase(),
        IngestExtCase::Upper => ext.to_ascii_uppercase(),
    }
}

fn compact_camera_token(model: Option<&str>, make: Option<&str>) -> String {
    let raw = model.or(make).unwrap_or("CAM");
    let collapsed: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(20)
        .collect();
    sanitize_segment(&collapsed, "CAM")
}

fn media_ext_group(file: &IngestScanFile, group_has_raw: bool) -> &'static str {
    match file.media_kind {
        IngestMediaKind::Photo => {
            if file.is_raw {
                "RAW"
            } else {
                "JPG"
            }
        }
        IngestMediaKind::Video => "VIDEO",
        IngestMediaKind::Sidecar => {
            if group_has_raw {
                "RAW"
            } else {
                "OTHER"
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_token_string(
    template: &str,
    dt: CivilDateTime,
    subsec: &str,
    seq: u32,
    seq_digits: u8,
    orig_stem: &str,
    camera_token: &str,
    card_token: &str,
    job_token: &str,
    prefix_token: &str,
    ext_group: &str,
) -> String {
    let digits = usize::from(seq_digits.clamp(3, 5));
    let seq_default = format!("{seq:0digits$}");
    let seq3 = format!("{seq:03}");
    let seq4 = format!("{seq:04}");
    let seq5 = format!("{seq:05}");
    let orig_num = extract_trailing_digits(orig_stem);
    let orig_safe = sanitize_segment(orig_stem, "IMG");

    template
        .replace("{YYYY}", &format!("{:04}", dt.year))
        .replace("{YY}", &format!("{:02}", dt.year.rem_euclid(100)))
        .replace("{MM}", &format!("{:02}", dt.month))
        .replace("{DD}", &format!("{:02}", dt.day))
        .replace("{HH}", &format!("{:02}", dt.hour))
        .replace("{mm}", &format!("{:02}", dt.minute))
        .replace("{ss}", &format!("{:02}", dt.second))
        .replace("{subsec}", subsec)
        .replace("{seq3}", &seq3)
        .replace("{seq4}", &seq4)
        .replace("{seq5}", &seq5)
        .replace("{seq}", &seq_default)
        .replace("{orig_num}", &orig_num)
        .replace("{orig}", &orig_safe)
        .replace("{camera}", camera_token)
        .replace("{card}", card_token)
        .replace("{job}", job_token)
        .replace("{prefix}", prefix_token)
        .replace("{ext_group}", ext_group)
}

fn sanitize_folder_relative(raw: &str) -> Vec<String> {
    raw.split(['/', '\\'])
        .filter(|seg| !seg.trim().is_empty())
        .map(|seg| sanitize_segment(seg, "Shoot"))
        .collect()
}

pub(super) fn space_sufficient(free: u64, required: u64) -> bool {
    let margin = (64 * 1024 * 1024).min(free / 10);
    required <= free - margin
}

pub(super) fn check_destination_space(
    role: &str,
    dest_path: &Path,
    required_bytes: u64,
    source_roots: &[PathBuf],
) -> IngestDestinationSpace {
    let display = dest_path.to_string_lossy().into_owned();
    if dest_path.as_os_str().is_empty() {
        return IngestDestinationSpace {
            role: role.to_string(),
            path: display,
            required_bytes,
            available_bytes: None,
            sufficient: false,
            error: Some("尚未指定目的地資料夾".into()),
        };
    }

    // Prevent circular copy into any source card/folder.
    let probe = nearest_existing_ancestor(dest_path);
    if let Some(ref existing) = probe {
        let dest_canon = fs::canonicalize(existing).unwrap_or_else(|_| existing.clone());
        for src in source_roots {
            let src_canon = fs::canonicalize(src).unwrap_or_else(|_| src.clone());
            if dest_canon == src_canon
                || dest_canon.starts_with(&src_canon)
                || (dest_path.exists() && src_canon.starts_with(&dest_canon))
                || dest_path.starts_with(src)
            {
                return IngestDestinationSpace {
                    role: role.to_string(),
                    path: display,
                    required_bytes,
                    available_bytes: None,
                    sufficient: false,
                    error: Some("目的地與來源記憶卡或資料夾不能互相包含".into()),
                };
            }
        }
    }

    let available = probe
        .as_deref()
        .and_then(|anc| fs2::available_space(anc).ok());
    match available {
        Some(free) => {
            let sufficient = space_sufficient(free, required_bytes);
            IngestDestinationSpace {
                role: role.to_string(),
                path: display,
                required_bytes,
                available_bytes: Some(free),
                sufficient,
                error: if sufficient {
                    None
                } else {
                    Some("目標磁碟可用空間不足，請清理空間或更換目的地".into())
                },
            }
        }
        None => IngestDestinationSpace {
            role: role.to_string(),
            path: display,
            required_bytes,
            available_bytes: None,
            sufficient: false,
            error: Some("無法偵測目的地磁碟剩餘空間，請確認路徑存在且可存取".into()),
        },
    }
}

fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut cur = Some(path);
    while let Some(candidate) = cur {
        if candidate.exists() {
            return Some(candidate.to_path_buf());
        }
        cur = candidate.parent();
    }
    None
}

pub fn build_ingest_plan(
    plan_id: String,
    scan: &CachedScan,
    request: IngestPlanRequest,
) -> Result<BuiltIngestPlan, String> {
    if request.sources.is_empty()
        || request.scan_id != scan.scan_id
        || request.sources.len() != scan.source_meta.len()
        || request
            .sources
            .iter()
            .map(|src| &src.id)
            .collect::<HashSet<_>>()
            .len()
            != request.sources.len()
        || request.sources.iter().any(|src| {
            !scan
                .source_meta
                .get(&src.id)
                .is_some_and(|(_, p, rem)| p == Path::new(&src.path) && *rem == src.removable)
        })
    {
        return Err("來源已變更，請重新掃描".into());
    }
    let mut proofs = Vec::new();
    let primary_trimmed = request.primary_destination.trim();
    if primary_trimmed.is_empty() {
        return Err("請選擇主目的地資料夾".into());
    }
    let primary_root = PathBuf::from(primary_trimmed);
    let secondary_root = request
        .secondary_destination
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);

    if let Some(ref sec) = secondary_root {
        let p_norm = fs::canonicalize(&primary_root).unwrap_or_else(|_| primary_root.clone());
        let s_norm = fs::canonicalize(sec).unwrap_or_else(|_| sec.clone());
        if p_norm == s_norm || p_norm.starts_with(&s_norm) || s_norm.starts_with(&p_norm) {
            return Err("副目的地不能與主目的地相同或互相包含".into());
        }
    }

    let source_offsets: HashMap<&str, i64> = request
        .sources
        .iter()
        .map(|s| (s.id.as_str(), s.offset_seconds))
        .collect();
    let source_labels: HashMap<&str, &str> = request
        .sources
        .iter()
        .map(|s| (s.id.as_str(), s.label.as_str()))
        .collect();
    let enabled_sources: HashSet<&str> = request.sources.iter().map(|s| s.id.as_str()).collect();

    let primary_ledger = load_destination_ledger(&primary_root)?;
    let secondary_ledger = secondary_root
        .as_deref()
        .map(load_destination_ledger)
        .transpose()?;

    let effective_start_seq = if request.continue_seq_from_ledger {
        request
            .start_seq
            .max(1)
            .max(primary_ledger.max_seq.saturating_add(1))
    } else {
        request.start_seq.max(1)
    };

    // Use the same time anchor as the browser even when a media type is disabled.
    let mut groups_map: HashMap<String, Vec<&IngestScanFile>> = HashMap::new();
    let mut inventory = SourceInventory::new();
    for file in &scan.files {
        if enabled_sources.contains(file.source_id.as_str()) {
            groups_map
                .entry(file.pair_key.clone())
                .or_default()
                .push(file);
            inventory
                .entry(file.source_id.clone())
                .or_default()
                .insert(file.relative_path.clone(), (file.size, file.modified_at));
        }
    }
    let mut eligible_count = 0;

    struct GroupInfo<'a> {
        pair_key: String,
        members: Vec<&'a IngestScanFile>,
        source_id: String,
        source_label: String,
        camera_name: String,
        camera_token: String,
        base_dt: CivilDateTime,
        adjusted_dt: CivilDateTime,
        adjusted_epoch_ms: i64,
        subsec_str: String,
        has_raw: bool,
        orig_stem: String,
        missing_exif: bool,
    }

    let selected_date = match &request.date_filter {
        Some(IngestDateFilter::SpecificDate { date }) => {
            let valid = CivilDateTime::parse(&format!("{date} 00:00:00"))
                .is_some_and(|dt| dt.format_display().get(..10) == Some(date.as_str()));
            if !valid {
                return Err("請選擇有效的備份日期".into());
            }
            Some(date.as_str())
        }
        _ => None,
    };
    let excluded: HashSet<_> = request.excluded_keys.iter().map(String::as_str).collect();
    let (mut excluded_date_count, mut excluded_manual_count) = (0, 0);
    let mut remaining = HashMap::new();
    for file in &scan.files {
        *remaining.entry(file.source_id.clone()).or_insert(0usize) += 1;
    }
    let mut groups: Vec<GroupInfo<'_>> = Vec::with_capacity(groups_map.len());
    for (pair_key, mut members) in groups_map {
        let primary_member = pair_anchor(&mut members);
        members.retain(|file| match file.media_kind {
            IngestMediaKind::Photo => true,
            IngestMediaKind::Video => request.include_videos,
            IngestMediaKind::Sidecar => request.include_sidecars,
        });
        if members.is_empty() {
            continue;
        }
        eligible_count += members.len();
        let has_raw = members.iter().any(|f| f.is_raw);
        let source_id = primary_member.source_id.clone();
        let source_label = source_labels
            .get(source_id.as_str())
            .copied()
            .unwrap_or(&primary_member.source_label)
            .to_string();

        let camera_offset = request
            .camera_offsets
            .get(&primary_member.camera_key)
            .copied();
        let card_offset = source_offsets.get(source_id.as_str()).copied().unwrap_or(0);
        let effective_offset = camera_offset.unwrap_or(card_offset);

        let (base_dt, missing_exif) = capture_time(primary_member);
        if effective_offset.unsigned_abs() > 3_155_760_000 {
            return Err("相機時差超出支援範圍".into());
        }
        let adjusted_dt = base_dt.add_seconds(effective_offset);
        if selected_date.is_some_and(|date| !adjusted_dt.format_display().starts_with(date)) {
            excluded_date_count += members.len();
            continue;
        }
        if !excluded.is_empty()
            && members
                .iter()
                .any(|f| excluded.contains(format!("{}::{}", source_id, f.relative_path).as_str()))
        {
            excluded_manual_count += members.len();
            continue;
        }
        if let Some(n) = remaining.get_mut(&source_id) {
            *n -= members.len();
        }
        let subsec_ms = parse_subsec_ms(primary_member.subsec.as_deref());
        let adjusted_epoch_ms = adjusted_dt.to_epoch_seconds() * 1000 + i64::from(subsec_ms);
        let subsec_str = format_subsec_token(primary_member.subsec.as_deref());
        let camera_token = compact_camera_token(
            primary_member.camera_model.as_deref(),
            primary_member.camera_make.as_deref(),
        );

        groups.push(GroupInfo {
            pair_key,
            members,
            source_id,
            source_label,
            camera_name: primary_member.camera_key.clone(),
            camera_token,
            base_dt,
            adjusted_dt,
            adjusted_epoch_ms,
            subsec_str,
            has_raw,
            orig_stem: primary_member.stem.clone(),
            missing_exif,
        });
    }

    // 3. Sort chronologically across all cards using adjusted timestamps.
    groups.sort_by(|a, b| {
        a.adjusted_epoch_ms
            .cmp(&b.adjusted_epoch_ms)
            .then_with(|| a.source_id.cmp(&b.source_id))
            .then_with(|| a.orig_stem.cmp(&b.orig_stem))
            .then_with(|| a.pair_key.cmp(&b.pair_key))
    });

    // 4. Deduplicate & render target paths with RAW+JPEG pair protection.
    let job_token = sanitize_segment(request.job_name.trim(), "Shoot");
    let prefix_token = sanitize_segment(request.prefix.trim(), "IMG");
    let seq_digits = request.seq_digits.clamp(3, 5);
    let mut current_seq = effective_start_seq;

    let mut seen_cross_card: HashMap<(u64, String), String> = HashMap::new();
    let mut reserved_targets: HashSet<String> = HashSet::new();
    let mut next_suffix = HashMap::new();
    let mut planned_items: Vec<PlannedCopyItem> = Vec::new();
    let mut preview_items: Vec<IngestPlanPreviewItem> = Vec::new();
    let mut skipped_ledger_count = 0usize;
    let mut skipped_dual_slot_count = 0usize;
    let mut skipped_per_card: HashMap<String, usize> = HashMap::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut warning_count = 0usize;
    let mut primary_required_bytes = 0u64;
    let mut secondary_required_bytes = 0u64;

    for group in groups {
        let card_token = sanitize_segment(&group.source_label, "Card");

        // Determine per-member copy/skip decisions before allocating sequence numbers.
        struct MemberPlan<'a> {
            file: &'a IngestScanFile,
            need_primary: bool,
            need_secondary: bool,
            skip_reason: Option<&'static str>,
        }

        let mut member_plans: Vec<MemberPlan<'_>> = Vec::with_capacity(group.members.len());
        let mut group_has_copy = false;

        for file in &group.members {
            if request.skip_duplicates {
                // Check cross-card dual-slot duplication first.
                let dedup_key = (file.size, file.fingerprint.clone());
                if let Some(first_card) = seen_cross_card.get(&dedup_key) {
                    if first_card != &file.source_id {
                        proofs.push((file.absolute_path.clone().into(), file.fingerprint.clone()));
                        skipped_dual_slot_count += 1;
                        *skipped_per_card.entry(file.source_id.clone()).or_default() += 1;
                        member_plans.push(MemberPlan {
                            file,
                            need_primary: false,
                            need_secondary: false,
                            skip_reason: Some("skip-dual-slot"),
                        });
                        continue;
                    }
                } else {
                    seen_cross_card.insert(dedup_key, file.source_id.clone());
                }

                // Check destination ledgers (verify the actual destination content).
                let in_primary = ledger_has_live_file(
                    &primary_root,
                    &primary_ledger,
                    &file.fingerprint,
                    file.size,
                    &mut proofs,
                );
                let in_secondary = match (&secondary_root, &secondary_ledger) {
                    (Some(sec_root), Some(sec_ledger)) => ledger_has_live_file(
                        sec_root,
                        sec_ledger,
                        &file.fingerprint,
                        file.size,
                        &mut proofs,
                    ),
                    _ => true,
                };
                if in_primary && in_secondary {
                    proofs.push((file.absolute_path.clone().into(), file.fingerprint.clone()));
                    skipped_ledger_count += 1;
                    *skipped_per_card.entry(file.source_id.clone()).or_default() += 1;
                    member_plans.push(MemberPlan {
                        file,
                        need_primary: false,
                        need_secondary: false,
                        skip_reason: Some("skip-ledger"),
                    });
                    continue;
                }
                group_has_copy = true;
                member_plans.push(MemberPlan {
                    file,
                    need_primary: !in_primary,
                    need_secondary: secondary_root.is_some() && !in_secondary,
                    skip_reason: None,
                });
            } else {
                group_has_copy = true;
                member_plans.push(MemberPlan {
                    file,
                    need_primary: true,
                    need_secondary: secondary_root.is_some(),
                    skip_reason: None,
                });
            }
        }

        // Compute base filename for the entire pair group.
        let template_str = match request.rename_mode {
            IngestRenameMode::TimestampSubsec => "{YYYY}{MM}{DD}_{HH}{mm}{ss}_{subsec}",
            IngestRenameMode::TimestampOrigNum => "{YYYY}{MM}{DD}_{HH}{mm}{ss}_{orig_num}",
            IngestRenameMode::TimestampSeq => "{YYYY}{MM}{DD}_{HH}{mm}{ss}_{seq}",
            IngestRenameMode::PrefixSeq => "{prefix}_{seq}",
            IngestRenameMode::Original => "{orig}",
            IngestRenameMode::Custom => {
                if request.custom_template.trim().is_empty() {
                    "{YYYY}{MM}{DD}_{HH}{mm}{ss}_{subsec}"
                } else {
                    request.custom_template.trim()
                }
            }
        };

        let group_seq = current_seq;
        if group_has_copy {
            current_seq = current_seq.saturating_add(1);
        }

        let raw_stem = render_token_string(
            template_str,
            group.adjusted_dt,
            &group.subsec_str,
            group_seq,
            seq_digits,
            &group.orig_stem,
            &group.camera_token,
            &card_token,
            &job_token,
            &prefix_token,
            "PHOTO",
        );
        let base_stem = sanitize_segment(&raw_stem, "IMG");

        // All members still share a stem. Remember the next suffix for this
        // exact set of base paths and roles so a burst does not restart at 01.
        let target_for = |mp: &MemberPlan<'_>, stem: &str| {
            build_member_target_relative(
                mp.file,
                group.has_raw,
                &request,
                group.adjusted_dt,
                &group.subsec_str,
                group_seq,
                seq_digits,
                &group.orig_stem,
                &group.camera_token,
                &card_token,
                &job_token,
                &prefix_token,
                stem,
            )
        };
        let mut suffix = 0usize;
        if group_has_copy {
            let mut member_targets = HashSet::new();
            let mut signature = Vec::new();
            for mp in member_plans.iter().filter(|m| m.skip_reason.is_none()) {
                let rel = target_for(mp, &base_stem);
                let key = rel.to_ascii_lowercase();
                if !member_targets.insert(key.clone()) {
                    return Err(format!(
                        "同組檔案會產生相同的目的地檔名：{rel}，請檢查來源與副檔名設定"
                    ));
                }
                signature.push((key, mp.need_primary, mp.need_secondary));
            }
            let next = next_suffix.entry(signature).or_insert(0usize);
            suffix = *next;
            loop {
                let stem = if suffix == 0 {
                    base_stem.clone()
                } else {
                    format!("{base_stem}_{suffix:02}")
                };
                let collision = member_plans
                    .iter()
                    .filter(|m| m.skip_reason.is_none())
                    .any(|mp| {
                        let rel = target_for(mp, &stem);
                        reserved_targets.contains(&rel.to_ascii_lowercase())
                            || (mp.need_primary
                                && primary_root.join(&rel).symlink_metadata().is_ok())
                            || (mp.need_secondary
                                && secondary_root
                                    .as_ref()
                                    .is_some_and(|root| root.join(&rel).symlink_metadata().is_ok()))
                    });
                if !collision {
                    break;
                }
                if suffix - *next >= 9999 {
                    return Err(format!("無法為 {base_stem} 找到可用檔名，請更改命名規則"));
                }
                suffix += 1;
            }
            *next = suffix + 1;
        }
        let conflict_renamed = suffix != 0;
        let final_stem = if conflict_renamed {
            format!("{base_stem}_{suffix:02}")
        } else {
            base_stem
        };
        for mp in member_plans {
            let target_rel = target_for(&mp, &final_stem);

            let mut item_warning = mp.file.health_warning.clone();
            if item_warning.is_none()
                && group.missing_exif
                && mp.file.media_kind == IngestMediaKind::Photo
            {
                item_warning = Some("無 EXIF 拍攝時間，已改用檔案修改時間".into());
            }
            if let Some(ref warn) = item_warning {
                warning_count += 1;
                if warnings.len() < 30 {
                    warnings.push(format!(
                        "{} / {}：{}",
                        group.source_label, mp.file.file_name, warn
                    ));
                }
            }

            let status = if let Some(skip_code) = mp.skip_reason {
                skip_code.to_string()
            } else {
                reserved_targets.insert(target_rel.to_ascii_lowercase());
                if mp.need_primary {
                    primary_required_bytes = primary_required_bytes.saturating_add(mp.file.size);
                }
                if mp.need_secondary {
                    secondary_required_bytes =
                        secondary_required_bytes.saturating_add(mp.file.size);
                }
                planned_items.push(PlannedCopyItem {
                    restored_primary: false,
                    restored_secondary: false,
                    source_id: mp.file.source_id.clone(),
                    source_label: group.source_label.clone(),
                    source_path: PathBuf::from(&mp.file.absolute_path),
                    source_relative: mp.file.relative_path.clone(),
                    target_relative: target_rel.clone(),
                    size: mp.file.size,
                    modified_at: mp.file.modified_at,
                    fingerprint: mp.file.fingerprint.clone(),
                    conflict_renamed,
                    need_primary: mp.need_primary,
                    need_secondary: mp.need_secondary,
                });
                if conflict_renamed {
                    "conflict-renamed".into()
                } else {
                    "copy".into()
                }
            };

            if preview_items.len() < PREVIEW_LIMIT {
                preview_items.push(IngestPlanPreviewItem {
                    source_id: mp.file.source_id.clone(),
                    source_label: group.source_label.clone(),
                    source_relative: mp.file.relative_path.clone(),
                    target_relative: target_rel,
                    media_kind: mp.file.media_kind,
                    size: mp.file.size,
                    captured_display: group.base_dt.format_display(),
                    adjusted_display: group.adjusted_dt.format_display(),
                    status,
                    warning: item_warning,
                    camera_name: group.camera_name.clone(),
                });
            }
        }
    }

    let source_roots: Vec<PathBuf> = request
        .sources
        .iter()
        .map(|s| PathBuf::from(&s.path))
        .collect();

    let mut spaces = vec![check_destination_space(
        "primary",
        &primary_root,
        primary_required_bytes,
        &source_roots,
    )];
    if let Some(ref sec_root) = secondary_root {
        spaces.push(check_destination_space(
            "secondary",
            sec_root,
            secondary_required_bytes,
            &source_roots,
        ));
    }

    if let [primary, secondary] = &mut spaces[..] {
        super::recovery::check_combined_space(primary, secondary);
    }
    remaining.retain(|_, n| *n > 0);
    let total_considered = eligible_count - excluded_date_count - excluded_manual_count;
    let mut folders = BTreeMap::new();
    for item in &planned_items {
        let dir = item.target_relative.rsplit_once('/').map_or("", |(d, _)| d);
        for (role, needed) in [
            ("primary", item.need_primary),
            ("secondary", item.need_secondary),
        ] {
            if !needed {
                continue;
            }
            let summary =
                folders
                    .entry((role, dir))
                    .or_insert_with(|| IngestPlannedFolderSummary {
                        role: role.into(),
                        relative_dir: dir.into(),
                        file_count: 0,
                        total_bytes: 0,
                    });
            summary.file_count += 1;
            summary.total_bytes += item.size;
        }
    }
    let to_copy_count = planned_items.len();
    let to_copy_bytes: u64 = planned_items.iter().map(|i| i.size).sum();
    let preview_truncated = total_considered > PREVIEW_LIMIT;

    let summary = IngestPlanSummary {
        excluded_date_count,
        excluded_manual_count,
        planned_folders: folders.into_values().collect(),
        unselected_by_source: remaining,
        plan_id: plan_id.clone(),
        total_considered,
        to_copy_count,
        to_copy_bytes,
        skipped_ledger_count,
        skipped_dual_slot_count,
        warning_count,
        warnings,
        effective_start_seq,
        spaces,
        preview_items,
        preview_truncated,
    };

    let final_max_seq = current_seq.saturating_sub(1).max(primary_ledger.max_seq);

    Ok(BuiltIngestPlan {
        journal: None,
        plan_id,
        request,
        primary_root,
        secondary_root,
        items: planned_items,
        proofs,
        skipped_ledger_count,
        skipped_dual_slot_count,
        skipped_per_card,
        inventory: std::sync::Arc::new(inventory),
        source_paths: scan.source_meta.clone(),
        final_max_seq,
        summary,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_member_target_relative(
    file: &IngestScanFile,
    group_has_raw: bool,
    request: &IngestPlanRequest,
    adjusted_dt: CivilDateTime,
    subsec_str: &str,
    group_seq: u32,
    seq_digits: u8,
    orig_stem: &str,
    camera_token: &str,
    card_token: &str,
    job_token: &str,
    prefix_token: &str,
    final_stem: &str,
) -> String {
    let ext_group = media_ext_group(file, group_has_raw);
    let folder_segments: Vec<String> = match request.folder_mode {
        IngestFolderMode::Date => {
            vec![format!(
                "{:04}-{:02}-{:02}",
                adjusted_dt.year, adjusted_dt.month, adjusted_dt.day
            )]
        }
        IngestFolderMode::DateJob => {
            let date_part = format!(
                "{:04}-{:02}-{:02}",
                adjusted_dt.year, adjusted_dt.month, adjusted_dt.day
            );
            if request.job_name.trim().is_empty() {
                vec![date_part]
            } else {
                vec![format!("{date_part}_{job_token}")]
            }
        }
        IngestFolderMode::MediaTypeSplit => {
            vec![
                format!(
                    "{:04}-{:02}-{:02}",
                    adjusted_dt.year, adjusted_dt.month, adjusted_dt.day
                ),
                ext_group.to_string(),
            ]
        }
        IngestFolderMode::Flat => Vec::new(),
        IngestFolderMode::Preserve => Path::new(&file.relative_path)
            .parent()
            .map(|p| sanitize_folder_relative(&p.to_string_lossy()))
            .unwrap_or_default(),
        IngestFolderMode::Custom => {
            let rendered = render_token_string(
                &request.custom_folder_template,
                adjusted_dt,
                subsec_str,
                group_seq,
                seq_digits,
                orig_stem,
                camera_token,
                card_token,
                job_token,
                prefix_token,
                ext_group,
            );
            sanitize_folder_relative(&rendered)
        }
    };

    let ext = format_extension(&file.extension, request.ext_case);
    let file_name = if ext.is_empty() {
        final_stem.to_string()
    } else {
        format!("{final_stem}.{ext}")
    };

    if folder_segments.is_empty() {
        file_name
    } else {
        format!("{}/{}", folder_segments.join("/"), file_name)
    }
}

impl BuiltIngestPlan {
    pub fn files_in(&self, role: &str, dir: &str) -> Vec<super::types::IngestPlannedFile> {
        self.items
            .iter()
            .filter(|i| match role {
                "primary" => i.need_primary,
                "secondary" => i.need_secondary,
                _ => false,
            })
            .filter(|i| i.target_relative.rsplit_once('/').map_or("", |(d, _)| d) == dir)
            .map(|i| super::types::IngestPlannedFile {
                source_id: i.source_id.clone(),
                source_relative: i.source_relative.clone(),
                target_relative: i.target_relative.clone(),
                size: i.size,
                conflict_renamed: i.conflict_renamed,
            })
            .collect()
    }
}
