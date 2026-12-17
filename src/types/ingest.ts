export type IngestVolume = {
  id: string;
  name: string;
  path: string;
  removable: boolean;
  hasDcim: boolean;
  totalBytes: number;
  freeBytes: number;
};

export type IngestMediaKind = "photo" | "video" | "sidecar";

export type IngestRenameMode =
  | "timestampSubsec"
  | "timestampOrigNum"
  | "timestampSeq"
  | "prefixSeq"
  | "original"
  | "custom";

export type IngestFolderMode =
  | "date"
  | "dateJob"
  | "mediaTypeSplit"
  | "flat"
  | "preserve"
  | "custom";

export type IngestVerifyMode = "readBack" | "streamHash" | "sizeOnly";

export type IngestExtCase = "keep" | "lower" | "upper";

export type IngestSourceInput = {
  id: string;
  label: string;
  path: string;
  removable: boolean;
  offsetSeconds: number;
};

export type IngestCameraSummary = {
  cameraKey: string;
  displayName: string;
  sourceIds: string[];
  fileCount: number;
  earliestCapture: string | null;
  latestCapture: string | null;
};

export type IngestSourceSummary = {
  sourceId: string;
  label: string;
  path: string;
  removable: boolean;
  photoCount: number;
  videoCount: number;
  sidecarCount: number;
  totalBytes: number;
  missingExifCount: number;
  warningCount: number;
  cameras: string[];
};

export type IngestDateFilter = { mode: "all" } | { mode: "specificDate"; date: string };
export type IngestDateBucket = { date: string; fileCount: number; totalBytes: number };
export type IngestBrowseFile = {
  sourceId: string;
  relativePath: string;
  fileName: string;
  extension: string;
  mediaKind: IngestMediaKind;
  isRaw: boolean;
  size: number;
  modifiedAt: number;
  capturedDate: string;
  capturedDisplay: string;
  cameraKey: string;
  pairKey: string;
  healthWarning?: string;
};
export type DestinationRole = "primary" | "secondary";
export type IngestPlannedFolderSummary = {
  role: DestinationRole;
  relativeDir: string;
  fileCount: number;
  totalBytes: number;
};
export type IngestPlannedFile = {
  sourceId: string;
  sourceRelative: string;
  targetRelative: string;
  conflictRenamed: boolean;
  size: number;
};
export type IngestDirEntry = {
  name: string;
  isDir: boolean;
  size: number;
  modifiedAt: number;
  isPhoto: boolean;
};
export type IngestDirectoryListing = {
  currentRelative: string;
  exists: boolean;
  entries: IngestDirEntry[];
  availableBytes: number | null;
};

export type IngestScanResult = {
  files: IngestBrowseFile[];
  availableDates: IngestDateBucket[];
  scanId: string;
  sources: IngestSourceSummary[];
  cameras: IngestCameraSummary[];
  totalFiles: number;
  totalBytes: number;
  warnings: string[];
};

export type IngestPlanRequest = {
  dateFilter?: IngestDateFilter;
  excludedKeys?: string[];
  scanId: string;
  sources: IngestSourceInput[];
  cameraOffsets: Record<string, number>;
  primaryDestination: string;
  secondaryDestination: string | null;
  includeVideos: boolean;
  includeSidecars: boolean;
  renameMode: IngestRenameMode;
  customTemplate: string;
  prefix: string;
  jobName: string;
  seqDigits: number;
  startSeq: number;
  continueSeqFromLedger: boolean;
  extCase: IngestExtCase;
  folderMode: IngestFolderMode;
  customFolderTemplate: string;
  skipDuplicates: boolean;
  verifyMode: IngestVerifyMode;
  hddSerialWrite: boolean;
  autoEject: boolean;
};

export type IngestPlanPreviewItem = {
  sourceId: string;
  sourceLabel: string;
  sourceRelative: string;
  targetRelative: string;
  mediaKind: IngestMediaKind;
  size: number;
  capturedDisplay: string;
  adjustedDisplay: string;
  status: "copy" | "skip-ledger" | "skip-dual-slot" | "conflict-renamed" | string;
  warning: string | null;
  cameraName: string;
};

export type IngestDestinationSpace = {
  role: "primary" | "secondary" | string;
  path: string;
  requiredBytes: number;
  availableBytes: number | null;
  sufficient: boolean;
  error: string | null;
};

export type IngestPlanSummary = {
  excludedDateCount: number;
  excludedManualCount: number;
  plannedFolders: IngestPlannedFolderSummary[];
  unselectedBySource: Record<string, number>;
  planId: string;
  totalConsidered: number;
  toCopyCount: number;
  toCopyBytes: number;
  skippedLedgerCount: number;
  skippedDualSlotCount: number;
  warningCount: number;
  warnings: string[];
  effectiveStartSeq: number;
  spaces: IngestDestinationSpace[];
  previewItems: IngestPlanPreviewItem[];
  previewTruncated: boolean;
};

export type IngestCardProgress = {
  sourceId: string;
  label: string;
  totalFiles: number;
  completedFiles: number;
  skippedFiles: number;
  failedFiles: number;
  totalBytes: number;
  copiedBytes: number;
  speedBps: number;
  phase: string;
};

export type IngestDestinationProgress = {
  role: string;
  path: string;
  completedFiles: number;
  failedFiles: number;
  copiedBytes: number;
  verifiedFiles: number;
};

export type IngestProgressEvent = {
  jobId: string;
  phase: string;
  processedFiles: number;
  totalFiles: number;
  copiedBytes: number;
  totalBytes: number;
  speedBps: number;
  etaSeconds: number | null;
  cards: IngestCardProgress[];
  destinations: IngestDestinationProgress[];
  done: boolean;
  cancelled: boolean;
};

export type IngestFailedEntry = {
  sourceId: string;
  sourceLabel: string;
  sourcePath: string;
  targetRelative: string;
  destinationRole: string;
  destinationRoot: string;
  size: number;
  modifiedAt: number;
  fingerprint: string;
  error: string;
};

export type IngestJobResult = {
  partialVerifiedSources: Record<string, number>;
  jobId: string;
  primaryDestination: string;
  secondaryDestination: string | null;
  totalFiles: number;
  copiedFiles: number;
  verifiedFiles: number;
  skippedLedger: number;
  skippedDualSlot: number;
  failedEntries: IngestFailedEntry[];
  warnings: string[];
  verifyMode: IngestVerifyMode;
  elapsedMs: number;
  averageSpeedBps: number;
  cancelled: boolean;
  safeToEjectSources: string[];
  autoEjectedSources: string[];
  logFilePath: string | null;
  cards: IngestCardProgress[];
  destinations: IngestDestinationProgress[];
};

export type ClockSyncCompareResult = {
  fileACaptured: string;
  fileBCaptured: string;
  offsetSeconds: number;
};

export type IngestReportExportResult = {
  path: string;
  format: string;
  entryCount: number;
};

export type IngestConfig = {
  primaryDestination: string;
  secondaryDestination: string;
  includeVideos: boolean;
  includeSidecars: boolean;
  renameMode: IngestRenameMode;
  customTemplate: string;
  prefix: string;
  jobName: string;
  seqDigits: number;
  startSeq: number;
  continueSeqFromLedger: boolean;
  extCase: IngestExtCase;
  folderMode: IngestFolderMode;
  customFolderTemplate: string;
  skipDuplicates: boolean;
  verifyMode: IngestVerifyMode;
  hddSerialWrite: boolean;
  autoEject: boolean;
};

export type IngestPreset = {
  id: string;
  name: string;
  config: IngestConfig;
};

export type PendingIngest = {
  jobId: string;
  createdAt: number;
  sources: string[];
  primaryDestination: string;
  totalFiles: number;
  excluded: number;
  error: string | null;
};

export type RecoveryRow = {
  target: string;
  source: string;
  status: "pending" | "failed" | "missing" | "conflict" | "verified";
  size: number;
};

export type RecoveryTarget = {
  space: IngestDestinationSpace;
  verified: number;
  pending: number;
  conflicts: number;
  rows: RecoveryRow[];
};

export type RecoveryPreview = {
  jobId: string;
  token: string;
  targets: RecoveryTarget[];
  canResume: boolean;
};
