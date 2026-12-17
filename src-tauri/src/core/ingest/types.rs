use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IngestVolume {
    pub id: String,
    pub name: String,
    pub path: String,
    pub removable: bool,
    pub has_dcim: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IngestMediaKind {
    Photo,
    Video,
    Sidecar,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IngestRenameMode {
    TimestampSubsec,
    TimestampOrigNum,
    TimestampSeq,
    PrefixSeq,
    Original,
    Custom,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IngestFolderMode {
    Date,
    DateJob,
    MediaTypeSplit,
    Flat,
    Preserve,
    Custom,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IngestVerifyMode {
    ReadBack,
    StreamHash,
    SizeOnly,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IngestExtCase {
    Keep,
    Lower,
    Upper,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestSourceInput {
    pub id: String,
    pub label: String,
    pub path: String,
    pub removable: bool,
    #[serde(default)]
    pub offset_seconds: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestScanFile {
    pub source_id: String,
    pub source_label: String,
    pub absolute_path: String,
    pub relative_path: String,
    pub file_name: String,
    pub stem: String,
    pub extension: String,
    pub media_kind: IngestMediaKind,
    pub is_raw: bool,
    pub size: u64,
    pub modified_at: u64,
    pub fingerprint: String,
    pub captured_at: Option<String>,
    pub subsec: Option<String>,
    pub captured_epoch_ms: Option<i64>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub camera_serial: Option<String>,
    pub camera_key: String,
    pub pair_key: String,
    pub health_warning: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestCameraSummary {
    pub camera_key: String,
    pub display_name: String,
    pub source_ids: Vec<String>,
    pub file_count: usize,
    pub earliest_capture: Option<String>,
    pub latest_capture: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestSourceSummary {
    pub source_id: String,
    pub label: String,
    pub path: String,
    pub removable: bool,
    pub photo_count: usize,
    pub video_count: usize,
    pub sidecar_count: usize,
    pub total_bytes: u64,
    pub missing_exif_count: usize,
    pub warning_count: usize,
    pub cameras: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestScanResult {
    pub available_dates: Vec<IngestDateBucket>,
    pub files: Vec<IngestBrowseFile>,
    pub scan_id: String,
    pub sources: Vec<IngestSourceSummary>,
    pub cameras: Vec<IngestCameraSummary>,
    pub total_files: usize,
    pub total_bytes: u64,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestPlanRequest {
    #[serde(default)]
    pub date_filter: Option<IngestDateFilter>,
    #[serde(default)]
    pub excluded_keys: Vec<String>,
    pub scan_id: String,
    pub sources: Vec<IngestSourceInput>,
    #[serde(default)]
    pub camera_offsets: HashMap<String, i64>,
    pub primary_destination: String,
    #[serde(default)]
    pub secondary_destination: Option<String>,
    #[serde(default = "default_true")]
    pub include_videos: bool,
    #[serde(default = "default_true")]
    pub include_sidecars: bool,
    pub rename_mode: IngestRenameMode,
    #[serde(default)]
    pub custom_template: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub job_name: String,
    #[serde(default = "default_seq_digits")]
    pub seq_digits: u8,
    #[serde(default = "default_start_seq")]
    pub start_seq: u32,
    #[serde(default = "default_true")]
    pub continue_seq_from_ledger: bool,
    pub ext_case: IngestExtCase,
    pub folder_mode: IngestFolderMode,
    #[serde(default)]
    pub custom_folder_template: String,
    #[serde(default = "default_true")]
    pub skip_duplicates: bool,
    pub verify_mode: IngestVerifyMode,
    #[serde(default)]
    pub hdd_serial_write: bool,
    #[serde(default)]
    pub auto_eject: bool,
}

fn default_true() -> bool {
    true
}

fn default_seq_digits() -> u8 {
    4
}

fn default_start_seq() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestPlanPreviewItem {
    pub source_id: String,
    pub source_label: String,
    pub source_relative: String,
    pub target_relative: String,
    pub media_kind: IngestMediaKind,
    pub size: u64,
    pub captured_display: String,
    pub adjusted_display: String,
    pub status: String,
    pub warning: Option<String>,
    pub camera_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestDestinationSpace {
    pub role: String,
    pub path: String,
    pub required_bytes: u64,
    pub available_bytes: Option<u64>,
    pub sufficient: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestPlanSummary {
    pub excluded_date_count: usize,
    pub excluded_manual_count: usize,
    pub planned_folders: Vec<IngestPlannedFolderSummary>,
    pub unselected_by_source: HashMap<String, usize>,
    pub plan_id: String,
    pub total_considered: usize,
    pub to_copy_count: usize,
    pub to_copy_bytes: u64,
    pub skipped_ledger_count: usize,
    pub skipped_dual_slot_count: usize,
    pub warning_count: usize,
    pub warnings: Vec<String>,
    pub effective_start_seq: u32,
    pub spaces: Vec<IngestDestinationSpace>,
    pub preview_items: Vec<IngestPlanPreviewItem>,
    pub preview_truncated: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestCardProgress {
    pub source_id: String,
    pub label: String,
    pub total_files: usize,
    pub completed_files: usize,
    pub skipped_files: usize,
    pub failed_files: usize,
    pub total_bytes: u64,
    pub copied_bytes: u64,
    pub speed_bps: u64,
    pub phase: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestDestinationProgress {
    pub role: String,
    pub path: String,
    pub completed_files: usize,
    pub failed_files: usize,
    pub copied_bytes: u64,
    pub verified_files: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestProgressEvent {
    pub job_id: String,
    pub phase: String,
    pub processed_files: usize,
    pub total_files: usize,
    pub copied_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub cards: Vec<IngestCardProgress>,
    pub destinations: Vec<IngestDestinationProgress>,
    pub done: bool,
    pub cancelled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestFailedEntry {
    pub source_id: String,
    pub source_label: String,
    pub source_path: String,
    pub target_relative: String,
    pub destination_role: String,
    pub destination_root: String,
    pub size: u64,
    pub modified_at: u64,
    pub fingerprint: String,
    pub error: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestCopiedRecord {
    pub source_id: String,
    pub source_label: String,
    pub source_relative: String,
    pub target_relative: String,
    pub size: u64,
    pub blake3: String,
    pub fingerprint: String,
    pub verified_primary: bool,
    pub verified_secondary: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestJobResult {
    #[serde(default)]
    pub partial_verified_sources: HashMap<String, usize>,
    pub job_id: String,
    pub primary_destination: String,
    pub secondary_destination: Option<String>,
    pub total_files: usize,
    pub copied_files: usize,
    pub verified_files: usize,
    pub skipped_ledger: usize,
    pub skipped_dual_slot: usize,
    pub failed_entries: Vec<IngestFailedEntry>,
    pub warnings: Vec<String>,
    pub verify_mode: IngestVerifyMode,
    pub elapsed_ms: u64,
    pub average_speed_bps: u64,
    pub cancelled: bool,
    pub safe_to_eject_sources: Vec<String>,
    pub auto_ejected_sources: Vec<String>,
    pub log_file_path: Option<String>,
    pub cards: Vec<IngestCardProgress>,
    pub destinations: Vec<IngestDestinationProgress>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockSyncCompareResult {
    pub file_a_captured: String,
    pub file_b_captured: String,
    pub offset_seconds: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestReportExportResult {
    pub path: String,
    pub format: String,
    pub entry_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum IngestDateFilter {
    All,
    SpecificDate { date: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestDateBucket {
    pub date: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestBrowseFile {
    pub source_id: String,
    pub relative_path: String,
    pub file_name: String,
    pub extension: String,
    pub media_kind: IngestMediaKind,
    pub is_raw: bool,
    pub size: u64,
    pub modified_at: u64,
    pub captured_date: String,
    pub captured_display: String,
    pub camera_key: String,
    pub pair_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_warning: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestPlannedFolderSummary {
    pub role: String,
    pub relative_dir: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestDirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_at: u64,
    pub is_photo: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestDirectoryListing {
    pub current_relative: String,
    pub exists: bool,
    pub entries: Vec<IngestDirEntry>,
    pub available_bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestPlannedFile {
    pub source_id: String,
    pub source_relative: String,
    pub target_relative: String,
    pub size: u64,
    pub conflict_renamed: bool,
}
