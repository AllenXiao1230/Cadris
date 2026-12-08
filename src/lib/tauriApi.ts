import { invoke } from "@tauri-apps/api/core";
import type {
  AiModelStatus,
  AssistanceResult,
  BatchDecisionSaveResult,
  BurstBestFrame,
  CacheStatus,
  Decision,
  DecisionHistoryEntry,
  DecisionMigrationConflict,
  NativeSyncStatus,
  Photo,
  PreviewProfile,
  ReviewSession,
  ReviewSnapshot,
  SnapshotMergeResult,
  ThumbnailVariant,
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
  }) => invoke<string | null>("thumbnail_for", params),

  saveDecisionsBatch: (root: string, relativePaths: string[], decision: Decision) =>
    invoke<BatchDecisionSaveResult>("save_decisions_batch", { root, relativePaths, decision }),
  saveRatingsBatch: (root: string, relativePaths: string[], rating: number) =>
    invoke<void>("save_ratings_batch", { root, relativePaths, rating }),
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

  aiModelStatus: () => invoke<AiModelStatus>("ai_model_status"),
  downloadAiModels: () => invoke<AiModelStatus>("download_ai_models"),
  deleteAiModels: () => invoke<AiModelStatus>("delete_ai_models"),
  analyzeAssistance: (root: string, relativePaths: string[]) =>
    invoke<AssistanceResult[]>("analyze_assistance", { root, relativePaths }),
};
