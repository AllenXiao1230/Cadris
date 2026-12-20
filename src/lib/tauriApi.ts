import type {HandoffStatus,SyncPreview,ArchiveRecord,CheckRequest,CopyAudit} from "./continuity";
import type { Comparison, AdoptRequest, AdoptChange, DeliveryBatch } from "./clientDelivery";
import { invoke } from "@tauri-apps/api/core";
import type {
  AiModelStatus,
  AiTier,
  AppUpdateInfo,
  AssistanceResult,
  BatchDecisionSaveResult,
  BurstBestFrame,
  CacheStatus,
  ColorLabel,
  CopyPicksResult,
  Decision,
  DecisionHistoryEntry,
  DecisionMigrationConflict,
  FaceClusterResult,
  FaceIdModelStatus,
  ImportDecisionsResult,
  MidiPortInfo,
  NativeSyncStatus,
  ReviewedSyncResult,
  PersonClusterSummary,
  Photo,
  PhotoIptc,
  PreviewProfile,
  ProofingPackRequest,
  ProofingPackResult,
  RawHistogramData,
  ReviewSession,
  ReviewSnapshot,
  SecondaryDisplayState,
  SemanticIndexResult,
  SemanticModelStatus,
  SemanticSearchMatch,
  SemanticTagSuggestion,
  SnapshotMergeResult,
  ThumbnailVariant,
  VisualSimilarityCluster,
  XmpSyncResult,
} from "../types/photo";
import type {
  ClockSyncCompareResult,
  IngestJobResult,
  IngestDirectoryListing,
  IngestPlannedFile,
  PendingIngest,
  RecoveryPreview,
  DestinationRole,
  IngestPlanRequest,
  IngestPlanSummary,
  IngestReportExportResult,
  IngestScanResult,
  IngestSourceInput,
  IngestVolume,
} from "../types/ingest";

type ReplyValue = { decision: Decision; rating: number; note: string };
export type FeedbackPreview = {
  rows: (ReplyValue & { path: string; item: string; batch: string; previous?: ReplyValue;
    changed: boolean; photographer?: ReplyValue })[];
  undoBatch?: string;
  undoCount: number;
  token: string; unmatched: number; duplicate: number; legacy: boolean;
};

export const tauriApi = {
  scanLibrary: (root: string, profile: PreviewProfile) =>
    invoke<Photo[]>("scan_library", { root, profile }),
  handoffStatus: (root: string, autoXmp?: boolean) => invoke<HandoffStatus>("handoff_status", {root, autoXmp}),
  closeLibrary: (root: string, device?:string) => invoke<void>("close_library", { root, device }),
  watchLibrary: (root: string) =>
    invoke<void>("watch_library", { root }),
  searchLibrary: (root: string, query: string) =>
    invoke<string[]>("search_library", { root, query }),
  thumbnailFor: (params: {
    root: string;
    relativePath: string;
    variant: ThumbnailVariant;
    profile: PreviewProfile;
    cacheOnly: boolean;
    refresh?: boolean;
  }) => invoke<string | null>("thumbnail_for", params),
  computeRawHistogram: (root: string, relativePath: string) =>
    invoke<RawHistogramData>("compute_raw_histogram", { root, relativePath }),

  saveReviewBatch: (root: string, edits: {relativePath: string; decision?: Decision; rating?: number; colorLabel?: ColorLabel; note?: string}[]) =>
    invoke<BatchDecisionSaveResult>("save_review_batch", { root, edits }),
  saveDecisionsBatch: (root: string, relativePaths: string[], decision: Decision) =>
    invoke<BatchDecisionSaveResult>("save_decisions_batch", { root, relativePaths, decision }),
  saveRatingsBatch: (root: string, relativePaths: string[], rating: number) =>
    invoke<void>("save_ratings_batch", { root, relativePaths, rating }),
  saveColorLabelsBatch: (root: string, relativePaths: string[], colorLabel: ColorLabel) =>
    invoke<void>("save_color_labels_batch", { root, relativePaths, colorLabel }),
  savePhotoNote: (root: string, relativePath: string, note: string) =>
    invoke<void>("save_photo_note", { root, relativePath, note }),
  saveKeywordsBatch: (
    root: string,
    relativePaths: string[],
    keywords: string[],
    mode: "replace" | "add" | "remove" = "replace",
  ) => invoke<void>("save_keywords_batch", { root, relativePaths, keywords, mode }),
  saveIptcBatch: (params: {
    root: string;
    relativePaths: string[];
    iptc: PhotoIptc;
    keywords?: string[] | null;
    keywordMode?: "replace" | "add" | "keep";
    includeNamedPeople?: boolean;
  }) => invoke<void>("save_iptc_batch", params),
  decisionHistory: (root: string, relativePath: string) =>
    invoke<DecisionHistoryEntry[]>("decision_history", { root, relativePath }),
  restoreHistoryEntry: (root: string, id: number) =>
    invoke<void>("restore_history_entry", { root, id }),
  burstBestFrames: (root: string) =>
    invoke<BurstBestFrame[]>("burst_best_frames", { root }),
  saveBurstBestFrame: (root: string, burstId: string, relativePath: string) =>
    invoke<void>("save_burst_best_frame", { root, burstId, relativePath }),

  resumeReviewSession: (root: string) =>
    invoke<ReviewSession | null>("resume_review_session", { root }),
  updateReviewSession: (params: {
    root: string;
    id: string | null;
    activePath: string | null;
    activeFilter?: "all" | Decision | null;
    workspace?: import("./portableReview").PortableView;
    device?: string;
    reviewedCount: number;
    totalCount: number;
    paused: boolean;
  }) => invoke<ReviewSession>("update_review_session", params),
  resolveLibraryFolder: (path: string) =>
    invoke<string>("resolve_library_folder", { path }),
  createReviewSnapshot: (root: string, label: string) =>
    invoke<string>("create_review_snapshot", { root, label }),
  reviewSnapshots: (root: string) =>
    invoke<ReviewSnapshot[]>("review_snapshots", { root }),
  mergeReviewSnapshot: (root: string, id: string) =>
    invoke<SnapshotMergeResult>("merge_review_snapshot", { root, id }),
  decisionMigrationConflicts: (root: string) =>
    invoke<DecisionMigrationConflict[]>("decision_migration_conflicts", { root }),
  resolveDecisionMigration: (params: {
    root: string;
    oldPath: string;
    action: "apply" | "keep" | "ignore";
    targetPath: string | null;
  }) => invoke<void>("resolve_decision_migration", params),

  exportDecisions: (root: string, format: "csv" | "json" | "xmp", destination: string) =>
    invoke<void>("export_decisions", { root, request: { format, destination } }),
  exportProofingPack: (root: string, request: ProofingPackRequest) =>
    invoke<ProofingPackResult>("export_proofing_pack", { root, request }),
  copyPicksToFolder: (
    root: string,
    request: { destination: string; relativePaths: string[]; preserveStructure: boolean },
  ) => invoke<CopyPicksResult>("copy_picks_to_folder", { root, request }),
  syncXmpSidecars: (root: string, relativePaths?: string[], includeNamedPeople?: boolean) =>
    invoke<XmpSyncResult>("sync_xmp_sidecars", {
      root,
      relativePaths: relativePaths ?? null,
      includeNamedPeople: includeNamedPeople ?? false,
    }),
  clientComparison: (root: string, pack: string | null) =>
    invoke<Comparison>("client_comparison", { root, pack }),
  adoptReplies: (root: string, request: AdoptRequest) =>
    invoke<AdoptChange[]>("adopt_replies", { root, request }),
  deliveryProgress: (root: string) =>
    invoke<{ total: number; ready: number; failed: number }>("delivery_progress", { root }),
  deliveryHistory: (root: string) => invoke<DeliveryBatch[]>("delivery_history", { root }),
  resumeDelivery: (root: string, id: string, destination: string, reissue: boolean) =>
    invoke<string>("resume_delivery", { root, id, destination, reissue }),
  pauseDelivery: (root: string) => invoke<void>("pause_delivery", { root }),
  openDeliveryFolder: (root: string, id: string) => invoke<void>("open_delivery_folder", { root, id }),
  clientFeedback: (root: string, jsonPath: string | null = null, confirm: string | null = null) =>
    invoke<FeedbackPreview | null>("client_feedback", { root, jsonPath, confirm }),
  importExternalDecisions: (params: {
    root: string;
    source: "xmp" | "finder" | "json";
    jsonPath?: string | null;
    onlyUnreviewed: boolean;
  }) => invoke<ImportDecisionsResult>("import_external_decisions", params),
  revealInFileManager: (root: string, relativePath: string) =>
    invoke<void>("reveal_in_file_manager", { root, relativePath }),
  openInExternalEditor: (root: string, relativePath: string, editorPath?: string | null) =>
    invoke<void>("open_in_external_editor", { root, relativePath, editorPath: editorPath || null }),
  previewReviewedItems: (root:string,keep:number,reject:number) => invoke<SyncPreview>("preview_reviewed_items",{root,keep,reject}),
  syncReviewedItems: (root: string, keep: number, reject: number, token:string) =>
    invoke<ReviewedSyncResult>("sync_reviewed_items", { root, keep, reject, token }),
  openReviewedFolder: (root: string) => invoke<void>("open_reviewed_folder", { root }),
  nativeSyncStatus: (root: string) =>
    invoke<NativeSyncStatus>("native_sync_status", { root }),
  retryNativeSync: (root: string) =>
    invoke<NativeSyncStatus>("retry_native_sync", { root }),
  repairNativeSync: (root: string) =>
    invoke<NativeSyncStatus>("repair_native_sync", { root }),
  cacheStatus: (root: string) =>
    invoke<CacheStatus>("cache_status", { root }),
  setCacheLimit: (root: string, limitMb: number) =>
    invoke<CacheStatus>("set_cache_limit", { root, limitMb }),
  clearThumbnailCache: (root: string) =>
    invoke<CacheStatus>("clear_thumbnail_cache", { root }),

  aiModelStatus: (tier: AiTier = "standard") => invoke<AiModelStatus>("ai_model_status", { tier }),
  downloadAiModels: (tier: AiTier = "standard") =>
    invoke<AiModelStatus>("download_ai_models", { tier }),
  deleteAiModels: (tier: AiTier = "standard") => invoke<AiModelStatus>("delete_ai_models", { tier }),
  analyzeAssistance: (
    root: string,
    relativePaths: string[],
    tier: AiTier = "standard",
    includeSemantic = true,
  ) => invoke<AssistanceResult[]>("analyze_assistance", { root, relativePaths, tier, includeSemantic }),
  cachedAssistance: (root: string, tier: AiTier = "standard") =>
    invoke<AssistanceResult[]>("cached_assistance", { root, tier }),

  semanticModelStatus: () => invoke<SemanticModelStatus>("semantic_model_status"),
  downloadSemanticModels: () => invoke<SemanticModelStatus>("download_semantic_models"),
  deleteSemanticModels: () => invoke<SemanticModelStatus>("delete_semantic_models"),
  indexSemanticLibrary: (root: string, relativePaths: string[]) =>
    invoke<SemanticIndexResult>("index_semantic_library", { root, relativePaths }),
  semanticSearchLibrary: (root: string, query: string, limit?: number) =>
    invoke<SemanticSearchMatch[]>("semantic_search_library", { root, query, limit: limit ?? 200 }),
  semanticIndexCount: (root: string) =>
    invoke<number>("semantic_index_count", { root }),
  semanticLegacyIndexCount: (root: string) =>
    invoke<number>("semantic_legacy_index_count", { root }),
  findSimilarPhotos: (root: string, relativePath: string, limit?: number, minSimilarity?: number) =>
    invoke<SemanticSearchMatch[]>("find_similar_photos", {
      root,
      relativePath,
      limit: limit ?? 120,
      minSimilarity: minSimilarity ?? 0.55,
    }),
  clusterVisualSimilarity: (root: string, threshold: number) =>
    invoke<VisualSimilarityCluster[]>("cluster_visual_similarity", { root, threshold }),
  suggestSemanticTags: (params: {
    root: string;
    relativePaths: string[];
    vocabulary: string[];
    threshold?: number;
    maxTags?: number;
  }) => invoke<SemanticTagSuggestion[]>("suggest_semantic_tags", params),

  faceIdModelStatus: () => invoke<FaceIdModelStatus>("face_id_model_status"),
  downloadFaceIdModel: () => invoke<FaceIdModelStatus>("download_face_id_model"),
  deleteFaceIdModel: () => invoke<FaceIdModelStatus>("delete_face_id_model"),
  clusterLibraryPeople: (root: string, tier: AiTier = "standard", threshold?: number) =>
    invoke<FaceClusterResult>("cluster_library_people", {
      root,
      tier,
      threshold: threshold ?? null,
    }),
  listLibraryPeople: (root: string) => invoke<PersonClusterSummary[]>("list_library_people", { root }),
  updatePersonCluster: (params: {
    root: string;
    personId: number;
    name?: string | null;
    isVip?: boolean | null;
  }) => invoke<PersonClusterSummary[]>("update_person_cluster", params),
  mergePersonClusters: (root: string, targetId: number, sourceIds: number[]) =>
    invoke<PersonClusterSummary[]>("merge_person_clusters", { root, targetId, sourceIds }),

  listMidiPorts: () => invoke<MidiPortInfo[]>("list_midi_ports"),
  connectMidiPort: (portName: string) => invoke<string>("connect_midi_port", { portName }),
  disconnectMidiPort: () => invoke<void>("disconnect_midi_port"),
  connectedMidiPort: () => invoke<string | null>("connected_midi_port"),

  exportReportFile: (destination: string, content: string) =>
    invoke<void>("export_report_file", { destination, content }),
  checkAppUpdate: () => invoke<AppUpdateInfo>("check_app_update"),
  installAppUpdate: () => invoke<string>("install_app_update"),
  openReleaseUrl: (url: string) => invoke<void>("open_release_url", { url }),

  openSecondaryDisplay: (initialState?: SecondaryDisplayState | null) =>
    invoke<boolean>("open_secondary_display", { initialState: initialState ?? null }),
  closeSecondaryDisplay: () => invoke<void>("close_secondary_display"),
  syncSecondaryDisplay: (state: SecondaryDisplayState) =>
    invoke<boolean>("sync_secondary_display", { state }),
  secondaryDisplayState: () =>
    invoke<SecondaryDisplayState | null>("secondary_display_state"),
  secondaryDisplayOpen: () => invoke<boolean>("secondary_display_open"),

  listIngestDirectoryEntries: (rootPath: string, relativeDir: string) =>
    invoke<IngestDirectoryListing>("list_ingest_directory_entries", { rootPath, relativeDir }),
  createIngestSubfolder: (rootPath: string, relativeDir: string, folderName: string) =>
    invoke<string>("create_ingest_subfolder", { rootPath, relativeDir, folderName }),
  ingestPreviewUrl: (sourcePath: string) =>
    invoke<string | null>("ingest_preview_url", { sourcePath }),
  listIngestPlannedFiles: (planId: string, role: DestinationRole, relativeDir: string) =>
    invoke<IngestPlannedFile[]>("list_ingest_planned_files", { planId, role, relativeDir }),
  listIngestVolumes: () => invoke<IngestVolume[]>("list_ingest_volumes"),
  scanIngestSources: (sources: IngestSourceInput[]) =>
    invoke<IngestScanResult>("scan_ingest_sources", { sources }),
  previewIngestPlan: (request: IngestPlanRequest) =>
    invoke<IngestPlanSummary>("preview_ingest_plan", { request }),
  compareClockSyncShots: (fileA: string, fileB: string) =>
    invoke<ClockSyncCompareResult>("compare_clock_sync_shots", { fileA, fileB }),
  listPendingIngests: () => invoke<PendingIngest[]>("list_pending_ingests"),
  listBackupHistory: () => invoke<ArchiveRecord[]>("list_backup_history"),
  exportBackupChecklist: (id:string,destination:string) => invoke<void>("export_backup_checklist",{id,destination}),
  checkBackupCopies: (request:CheckRequest,token?:string) => invoke<CopyAudit>("check_backup_copies",{request,token}),
  previewIngestRecovery: (jobId: string) => invoke<RecoveryPreview>("preview_ingest_recovery", { jobId }),
  resumeIngestJob: (jobId: string, token: string) => invoke<IngestJobResult>("resume_ingest_job", { jobId, token }),
  forgetPendingIngest: (jobId: string) => invoke<void>("forget_pending_ingest", { jobId }),
  startIngestJob: (planId: string) =>
    invoke<IngestJobResult>("start_ingest_job", { planId }),
  retryFailedIngest: (jobId?: string | null) =>
    invoke<IngestJobResult>("retry_failed_ingest", { jobId: jobId ?? null }),
  cancelIngestJob: () => invoke<boolean>("cancel_ingest_job"),
  ejectIngestVolume: (jobId: string, sourceId: string, confirmPartial = false) =>
    invoke<string>("eject_ingest_volume", { jobId, sourceId, confirmPartial }),
  exportIngestReport: (format: "mhl" | "markdown", outputPath: string, jobId?: string | null) =>
    invoke<IngestReportExportResult>("export_ingest_report", {
      jobId: jobId ?? null,
      format,
      outputPath,
    }),
};
