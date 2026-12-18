use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const GRID_THUMBNAIL_EDGE: u32 = 560;
pub const DETAIL_THUMBNAIL_EDGE: u32 = 1600;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThumbnailVariant {
    Grid,
    Detail,
    Original,
}

impl ThumbnailVariant {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "grid" => Ok(Self::Grid),
            "detail" => Ok(Self::Detail),
            "original" => Ok(Self::Original),
            _ => Err("不支援的縮圖尺寸".into()),
        }
    }

    pub fn edge(self, profile: &str) -> Option<u32> {
        match (self, profile) {
            (Self::Grid, "speed") => Some(360),
            (Self::Grid, "quality") => Some(760),
            (Self::Grid, _) => Some(GRID_THUMBNAIL_EDGE),
            (Self::Detail, "speed") => Some(1100),
            (Self::Detail, "quality") => Some(2400),
            (Self::Detail, _) => Some(DETAIL_THUMBNAIL_EDGE),
            (Self::Original, _) => None,
        }
    }

    pub fn jpeg_quality(self, profile: &str) -> u8 {
        match (self, profile) {
            (Self::Grid, "speed") => 70,
            (Self::Grid, "quality") => 84,
            (Self::Grid, _) => 76,
            (Self::Detail, "speed") => 78,
            (Self::Detail, "quality") => 92,
            (Self::Detail, _) => 84,
            (Self::Original, _) => 95,
        }
    }

    pub fn cache_key(self) -> &'static str {
        match self {
            Self::Grid => "grid-v2",
            Self::Detail => "detail-v2",
            Self::Original => "original-v3",
        }
    }

    pub fn cache_extension(self) -> &'static str {
        match self {
            Self::Grid | Self::Detail | Self::Original => "jpg",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AfFocusPoint {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoIptc {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    #[serde(default)]
    pub photo_id: String,
    pub path: String,
    pub relative_path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    pub modified_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aperture: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iso: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focal_length: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure_compensation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shooting: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_space: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub af_points: Vec<AfFocusPoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub film_simulation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gps_lat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gps_lon: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gps_place: Option<String>,
    pub decision: String,
    pub rating: u8,
    pub color_label: String,
    pub note: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub iptc: PhotoIptc,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDecisionSaveResult {
    pub native_synced: usize,
    pub pending_native_sync: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionHistoryEntry {
    pub id: i64,
    pub batch_id: String,
    pub relative_path: String,
    pub previous_decision: String,
    pub next_decision: String,
    pub previous_rating: u8,
    pub next_rating: u8,
    pub changed_at: i64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSession {
    pub library_id: String,
    pub revision: i64,
    pub photo_id: Option<String>,
    pub device: Option<String>,
    pub workspace: Option<serde_json::Value>,
    pub id: String,
    pub started_at: i64,
    pub updated_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_filter: Option<String>,
    pub reviewed_count: usize,
    pub total_count: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSnapshot {
    pub id: String,
    pub label: String,
    pub created_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDecision {
    pub relative_path: String,
    pub decision: String,
    pub rating: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotState {
    #[serde(default)]
    pub created_at: i64,
    pub decisions: Vec<SnapshotDecision>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMergeResult {
    pub restored: usize,
    pub skipped_newer: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncIssue {
    pub relative_path: String,
    pub decision: String,
    pub queued_at: i64,
    pub attempts: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSyncStatus {
    pub has_shortcuts: bool,
    pub has_finder_tags: bool,
    pub available: bool,
    pub pending: usize,
    pub issues: Vec<SyncIssue>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStatus {
    pub bytes: u64,
    pub files: usize,
    pub limit_mb: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_bytes: Option<u64>,
    pub failures: Vec<PreviewFailure>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFailure {
    pub relative_path: String,
    pub error: String,
    pub updated_at: i64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionMigrationConflict {
    pub old_path: String,
    pub fingerprint: String,
    pub decision: String,
    pub rating: u8,
    pub candidate_paths: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceFocusMetric {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub sharpness_score: u8,
    pub eyes_closed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eye_open_prob: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eye_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eye_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person_name: Option<String>,
    #[serde(default)]
    pub is_vip: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistanceResult {
    pub failed_cache_writes: usize,
    pub relative_path: String,
    pub blur_hint: bool,
    pub blink_hint: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similar_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eye_hint: Option<String>,
    pub sharpness_score: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aesthetic_score: Option<u8>,
    pub quality_score: u8,
    pub face_count: u8,
    pub faces: Vec<FaceFocusMetric>,
    pub recommended_best: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub engine: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub size_bytes: u64,
    pub installed: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelStatus {
    pub tier: String,
    pub accelerator: String,
    pub models_dir: String,
    pub all_installed: bool,
    pub total_size_bytes: u64,
    pub standard_installed: bool,
    pub pro_installed: bool,
    pub models: Vec<AiModelInfo>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiDownloadProgress {
    pub model_id: String,
    pub model_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub done: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiAnalysisProgress {
    pub root: String,
    pub processed: usize,
    pub total: usize,
    pub engine: String,
    pub done: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BurstBestFrame {
    pub burst_id: String,
    pub relative_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub format: String,
    pub destination: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyPicksRequest {
    pub destination: String,
    pub relative_paths: Vec<String>,
    pub preserve_structure: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyPicksProgress {
    pub root: String,
    pub processed: usize,
    pub total: usize,
    pub copied: usize,
    pub skipped: usize,
    pub renamed: usize,
    pub failed: usize,
    pub done: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyPicksResult {
    pub copied: usize,
    pub skipped: usize,
    pub renamed: usize,
    pub failed: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XmpSyncResult {
    pub retry_paths: Vec<String>,
    pub written: usize,
    pub skipped: usize,
    pub failed: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDecisionsResult {
    pub imported: usize,
    pub skipped: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryChange {
    pub root: String,
    pub paths: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanUpdate {
    pub root: String,
    pub phase: String,
    pub processed: usize,
    pub total: usize,
    pub is_first_open: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailWarmupUpdate {
    pub root: String,
    pub processed: usize,
    pub total: usize,
    pub newly_generated: usize,
    pub done: bool,
}

#[derive(Clone)]
pub struct PreviewSource {
    pub path: PathBuf,
    pub mime: &'static str,
}

#[derive(Clone)]
pub struct IndexedPhoto {
    pub name: String,
    pub extension: String,
    pub size: u64,
    pub modified_at: u64,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub captured_at: Option<String>,
    pub exposure: Option<String>,
    pub aperture: Option<String>,
    pub iso: Option<String>,
    pub focal_length: Option<String>,
    pub exposure_compensation: Option<String>,
    pub dimensions: Option<String>,
    pub shooting: Option<String>,
    pub orientation: Option<String>,
    pub color_space: Option<String>,
    pub af_points: Vec<AfFocusPoint>,
    pub focus_mode: Option<String>,
    pub shutter_count: Option<u32>,
    pub film_simulation: Option<String>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub gps_place: Option<String>,
    pub fingerprint: Option<String>,
}

#[derive(Clone)]
pub struct ScanCandidate {
    pub path: PathBuf,
    pub relative_path: String,
    pub size: u64,
    pub modified_at: u64,
}

#[derive(Default)]
pub struct PhotoExif {
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub captured_at: Option<String>,
    pub exposure: Option<String>,
    pub aperture: Option<String>,
    pub iso: Option<String>,
    pub focal_length: Option<String>,
    pub exposure_compensation: Option<String>,
    pub dimensions: Option<String>,
    pub shooting: Option<String>,
    pub orientation: Option<String>,
    pub color_space: Option<String>,
    pub af_points: Vec<AfFocusPoint>,
    pub focus_mode: Option<String>,
    pub shutter_count: Option<u32>,
    pub film_simulation: Option<String>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub gps_place: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub can_install_in_app: bool,
    pub release_url: String,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecondaryDisplayState {
    pub theme: String,
    pub root: Option<String>,
    pub relative_path: Option<String>,
    pub name: Option<String>,
    pub preview_url: Option<String>,
    pub preview_error: Option<String>,
    #[serde(default)]
    pub cache_only: bool,
    pub decision: String,
    pub rating: u8,
    pub color_label: String,
    pub note: String,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub exposure: Option<String>,
    pub color_space: Option<String>,
    pub captured_at: Option<String>,
    pub dimensions: Option<String>,
    pub zoom_mode: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticModelStatus {
    pub models_dir: String,
    pub all_installed: bool,
    pub models: Vec<AiModelInfo>,
    pub total_size_bytes: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticIndexProgress {
    pub root: String,
    pub processed: usize,
    pub total: usize,
    pub indexed: usize,
    pub done: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticIndexResult {
    pub total_photos: usize,
    pub indexed_count: usize,
    pub newly_computed: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticSearchMatch {
    pub relative_path: String,
    pub score: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualSimilarityCluster {
    pub id: String,
    pub paths: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceIdModelStatus {
    pub models_dir: String,
    pub installed: bool,
    pub total_size_bytes: u64,
    pub model: AiModelInfo,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonClusterSummary {
    pub id: i64,
    pub name: String,
    pub is_vip: bool,
    pub face_count: usize,
    pub photo_count: usize,
    pub cover_path: Option<String>,
    pub cover_face_box: Option<[f32; 4]>,
    pub photo_paths: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceClusterResult {
    pub people: Vec<PersonClusterSummary>,
    pub total_faces: usize,
    pub newly_clustered: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticTagSuggestion {
    pub relative_path: String,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiPortInfo {
    pub id: String,
    pub name: String,
}

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiInputEvent {
    pub port_name: String,
    pub kind: String,
    pub channel: u8,
    pub control: u8,
    pub value: u8,
    pub key: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawHistogramData {
    pub r: Vec<u32>,
    pub g: Vec<u32>,
    pub b: Vec<u32>,
    pub luma: Vec<u32>,
    pub max_count: u32,
    pub highlight_clip_pct: f32,
    pub shadow_clip_pct: f32,
    pub red_clip_pct: f32,
    pub green_clip_pct: f32,
    pub blue_clip_pct: f32,
    pub bit_depth: u16,
    pub width: u32,
    pub height: u32,
    pub camera_model: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofingPackRequest {
    pub relative_paths: Vec<String>,
    pub destination: String,
    pub title: String,
    pub watermark_text: String,
    pub max_edge: u32,
    pub mode: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofingPackResult {
    pub output_path: String,
    pub exported: usize,
    pub skipped: usize,
    pub mode: String,
}
