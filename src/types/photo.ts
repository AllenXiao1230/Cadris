export type Decision = "unreviewed" | "keep" | "reject";
export type ColorLabel = "none" | "red" | "yellow" | "blue" | "purple";
export type View = "grid" | "loupe" | "compare";
export type GridMode = "square" | "photo";
export type PreviewProfile = "speed" | "balanced" | "quality";
export type StackMode = "none" | "burst" | "visual";
export type SortOption = "name-asc" | "name-desc" | "captured-newest" | "captured-oldest" | "rating-desc" | "quality-desc";
export type ShortcutAction =
  | "keep"
  | "reject"
  | "unreviewed"
  | "rating-0"
  | "rating-1"
  | "rating-2"
  | "rating-3"
  | "rating-4"
  | "rating-5"
  | "color-red"
  | "color-yellow"
  | "color-blue"
  | "color-purple"
  | "previous"
  | "next"
  | "toggle-view"
  | "toggle-filmstrip"
  | "toggle-clipping"
  | "toggle-focus-peaking"
  | "cycle-face-focus"
  | "grid"
  | "compare-toggle"
  | "zoom-out"
  | "zoom-in";
export type ShortcutMap = Record<ShortcutAction, string>;

export type Photo = {
  path: string;
  relativePath: string;
  name: string;
  extension: string;
  size: number;
  modifiedAt: number;
  camera?: string;
  lens?: string;
  capturedAt?: string;
  exposure?: string;
  aperture?: string;
  iso?: string;
  focalLength?: string;
  exposureCompensation?: string;
  dimensions?: string;
  shooting?: string;
  orientation?: string;
  colorSpace?: string;
  decision: Decision;
  rating: number;
  colorLabel?: ColorLabel;
  note?: string;
  ratio?: number;
};

export type AdvancedFilter = {
  camera: string;
  lens: string;
  focal: string;
  iso: string;
  aperture: string;
  dateFrom: string;
  dateTo: string;
  minRating: string;
  minSize: string;
  maxSize: string;
  burstOnly: boolean;
  pairedOnly: boolean;
  colorLabel: "all" | ColorLabel;
  preview: "all" | "ready" | "failed";
  assistance: "all" | "best" | "blur" | "blink" | "exposure" | "similar";
};

export type BatchDecisionSaveResult = { nativeSynced: number; pendingNativeSync: number };
export type LastAction = {
  photos: (Pick<Photo, "relativePath" | "name"> & { before: Decision | number | ColorLabel })[];
  field: "decision" | "rating" | "colorLabel";
  after: Decision | number | ColorLabel;
};

export type LibraryItem = {
  key: string;
  kind: "photo" | "pair";
  primary: Photo;
  photos: Photo[];
  stackGroupId?: string;
  stackKind?: "burst" | "visual";
  stackCount?: number;
  stackMembers?: Photo[];
};
export type RecentLibrary = {
  path: string;
  name: string;
  totalCount: number;
  reviewedCount: number;
  lastOpenedAt: number;
};
export type GalleryItem = { item: LibraryItem; index: number; ratio: number; width: number };
export type GalleryRow = { items: GalleryItem[]; height: number; top: number };
export type BurstGroup = { id: string; photos: Photo[] };
export type BurstInfo = { position: number; total: number; group: BurstGroup };
export type LibraryChange = { root: string; paths: string[] };
export type ScanUpdate = { root: string; phase: string; processed: number; total: number; isFirstOpen?: boolean };
export type ThumbnailWarmupProgress = {
  root: string;
  processed: number;
  total: number;
  newlyGenerated: number;
  done: boolean;
};
export type FaceFocusMetric = {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  sharpnessScore: number;
  eyesClosed: boolean;
  eyeOpenProb?: number;
  /** Normalized position of the sharper eye (Pro SCRFD landmarks only). */
  eyeX?: number;
  eyeY?: number;
};

export type AssistanceResult = {
  relativePath: string;
  blurHint: boolean;
  blinkHint?: boolean;
  exposureHint?: string;
  similarGroup?: string;
  eyeHint?: string;
  sharpnessScore: number;
  aestheticScore?: number;
  qualityScore: number;
  faceCount: number;
  faces?: FaceFocusMetric[];
  recommendedBest: boolean;
  summary?: string;
  engine: string;
};
export type AiModelInfo = {
  id: string;
  name: string;
  description: string;
  sizeBytes: number;
  installed: boolean;
};
export type AiTier = "standard" | "pro";
export type AiModelStatus = {
  tier: AiTier;
  accelerator: string;
  modelsDir: string;
  allInstalled: boolean;
  totalSizeBytes: number;
  standardInstalled: boolean;
  proInstalled: boolean;
  models: AiModelInfo[];
};
export type AiDownloadProgress = {
  modelId: string;
  modelName: string;
  downloadedBytes: number;
  totalBytes: number;
  done: boolean;
};
export type AiAnalysisProgress = {
  root: string;
  processed: number;
  total: number;
  engine: string;
  done: boolean;
};
export type CacheStatus = {
  bytes: number;
  files: number;
  limitMb: number;
  availableBytes?: number;
  failures: { relativePath: string; error: string; updatedAt: number }[];
};
export type NativeSyncStatus = {
  available: boolean;
  pending: number;
  issues: { relativePath: string; decision: string; attempts: number; lastError?: string }[];
};
export type DecisionMigrationConflict = {
  oldPath: string;
  fingerprint: string;
  decision: Decision;
  rating: number;
  candidatePaths: string[];
};
export type ReviewSession = {
  id: string;
  activePath?: string;
  activeFilter?: "all" | Decision;
  reviewedCount: number;
  totalCount: number;
  pausedAt?: number;
};
export type BurstBestFrame = { burstId: string; relativePath: string };
export type DecisionHistoryEntry = {
  id: number;
  previousDecision: Decision;
  nextDecision: Decision;
  previousRating: number;
  nextRating: number;
  changedAt: number;
};
export type ReviewSnapshot = { id: string; label: string; createdAt: number };
export type SnapshotMergeResult = { restored: number; skippedNewer: number };
export type SessionUpdateMode = "save" | "pause" | "resume";
export type ScanProgress = { phase: string; processed: number; total: number; isFirstOpen?: boolean };
export type Toast = { message: string; undo?: boolean };
export type ThumbnailVariant = "grid" | "detail" | "original";
export type Theme = "midnight" | "graphite" | "warm" | "ocean" | "plum" | "amber" | "slate" | "black";
export type SelectionModifiers = { shiftKey?: boolean; metaKey?: boolean; ctrlKey?: boolean };
export type CompareRegion = "center" | "top-left" | "top-right" | "bottom-left" | "bottom-right";
export type CopyPicksProgress = {
  root: string;
  processed: number;
  total: number;
  copied: number;
  skipped: number;
  renamed: number;
  failed: number;
  done: boolean;
};
export type CopyPicksResult = {
  copied: number;
  skipped: number;
  renamed: number;
  failed: string[];
};
export type XmpSyncResult = {
  written: number;
  skipped: number;
  failed: string[];
};
export type ImportDecisionsResult = {
  imported: number;
  skipped: number;
};
export type AppUpdateInfo = {
  currentVersion: string;
  latestVersion?: string | null;
  hasUpdate: boolean;
  releaseUrl: string;
  releaseNotes?: string | null;
  publishedAt?: string | null;
  message: string;
};
export type SecondaryDisplayState = {
  theme: Theme;
  root: string | null;
  relativePath: string | null;
  name: string | null;
  previewUrl: string | null;
  previewError?: string | null;
  cacheOnly?: boolean;
  decision: Decision;
  rating: number;
  colorLabel: ColorLabel;
  note: string;
  camera: string | null;
  lens: string | null;
  exposure: string | null;
  colorSpace: string | null;
  capturedAt: string | null;
  dimensions: string | null;
  zoomMode: "fit" | "1:1";
};
export type SemanticModelStatus = {
  modelsDir: string;
  allInstalled: boolean;
  models: AiModelInfo[];
  totalSizeBytes: number;
};
export type SemanticIndexProgress = {
  root: string;
  processed: number;
  total: number;
  indexed: number;
  done: boolean;
};
export type SemanticIndexResult = {
  totalPhotos: number;
  indexedCount: number;
  newlyComputed: number;
};
export type SemanticSearchMatch = {
  relativePath: string;
  score: number;
};
export type VisualSimilarityCluster = {
  id: string;
  paths: string[];
};
