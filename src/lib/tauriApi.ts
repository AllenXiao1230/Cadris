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
  ImportDecisionsResult,
  NativeSyncStatus,
  Photo,
  PreviewProfile,
  ReviewSession,
  ReviewSnapshot,
  SecondaryDisplayState,
  SemanticIndexResult,
  SemanticModelStatus,
  SemanticSearchMatch,
  SnapshotMergeResult,
  ThumbnailVariant,
  VisualSimilarityCluster,
  XmpSyncResult,
} from "../types/photo";

export const tauriApi = {
  scanLibrary: (root: string, profile: PreviewProfile) =>
    invoke<Photo[]>("scan_library", { root, profile }),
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

  saveDecisionsBatch: (root: string, relativePaths: string[], decision: Decision) =>
    invoke<BatchDecisionSaveResult>("save_decisions_batch", { root, relativePaths, decision }),
  saveRatingsBatch: (root: string, relativePaths: string[], rating: number) =>
    invoke<void>("save_ratings_batch", { root, relativePaths, rating }),
  saveColorLabelsBatch: (root: string, relativePaths: string[], colorLabel: ColorLabel) =>
    invoke<void>("save_color_labels_batch", { root, relativePaths, colorLabel }),
  savePhotoNote: (root: string, relativePath: string, note: string) =>
    invoke<void>("save_photo_note", { root, relativePath, note }),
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
  copyPicksToFolder: (
    root: string,
    request: { destination: string; relativePaths: string[]; preserveStructure: boolean },
  ) => invoke<CopyPicksResult>("copy_picks_to_folder", { root, request }),
  syncXmpSidecars: (root: string, relativePaths?: string[]) =>
    invoke<XmpSyncResult>("sync_xmp_sidecars", { root, relativePaths: relativePaths ?? null }),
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

  exportReportFile: (destination: string, content: string) =>
    invoke<void>("export_report_file", { destination, content }),
  checkAppUpdate: () => invoke<AppUpdateInfo>("check_app_update"),
  openReleaseUrl: (url: string) => invoke<void>("open_release_url", { url }),

  openSecondaryDisplay: (initialState?: SecondaryDisplayState | null) =>
    invoke<boolean>("open_secondary_display", { initialState: initialState ?? null }),
  closeSecondaryDisplay: () => invoke<void>("close_secondary_display"),
  syncSecondaryDisplay: (state: SecondaryDisplayState) =>
    invoke<boolean>("sync_secondary_display", { state }),
  secondaryDisplayState: () =>
    invoke<SecondaryDisplayState | null>("secondary_display_state"),
  secondaryDisplayOpen: () => invoke<boolean>("secondary_display_open"),
};
