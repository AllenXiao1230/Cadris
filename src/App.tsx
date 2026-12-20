import {branchWarning,type HandoffStatus} from "./lib/continuity";
import { DeliveryReport, type DeliveryReportData } from "./components/dialogs/DeliveryReport";
import { useXmpWrites } from "./hooks/useXmpWrites";
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type UIEvent as ReactUIEvent,
} from "react";
import { ReviewedSyncDialog } from "./components/dialogs/ReviewedSyncDialog";
import { HandoffDialog } from "./components/dialogs/HandoffDialog";
import { deviceLabel, nextUnreviewed, readPortableView, stableTie, type PortableView } from "./lib/portableReview";
import { UpdateAvailableDialog } from "./components/dialogs/UpdateAvailableDialog";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { AdvancedFilters, activeFilterChips } from "./components/gallery/AdvancedFilters";
import { GalleryView } from "./components/gallery/GalleryView";
import { BackgroundActivity } from "./components/layout/BackgroundActivity";
import { AppHeader } from "./components/layout/AppHeader";
import { BottomDock } from "./components/layout/BottomDock";
import { EmptyLibraryState } from "./components/layout/EmptyLibraryState";
import { LibraryToolbar } from "./components/layout/LibraryToolbar";
import { ResumeSessionBanner } from "./components/layout/ResumeSessionBanner";
import { ReviewCompleteBanner } from "./components/layout/ReviewCompleteBanner";
import { CompareView } from "./components/review/CompareView";
import { LoupeFilmstrip } from "./components/review/LoupeFilmstrip";
import { LoupeView } from "./components/review/LoupeView";
import { GlassLayer } from "./components/liquid-glass/glass-layer";
import { useAiAssistance } from "./hooks/useAiAssistance";
import { useCommandPaletteItems } from "./hooks/useCommandPaletteItems";
import { useDeliveryTools } from "./hooks/useDeliveryTools";
import { useHardwareController } from "./hooks/useHardwareController";
import { useGridViewport } from "./hooks/useGridViewport";
import { useIngest } from "./hooks/useIngest";
import { usePeopleClustering } from "./hooks/usePeopleClustering";
import { usePhotoKeyboard } from "./hooks/usePhotoKeyboard";
import { usePreferences } from "./hooks/usePreferences";
import { useReviewActions } from "./hooks/useReviewActions";
import { useSemanticSearch } from "./hooks/useSemanticSearch";
import { useViewportPanZoom } from "./hooks/useViewportPanZoom";
import { parseCodeReplacementTable } from "./lib/codeReplacement";
import { emptyAdvancedFilter, GRID_GAP, GRID_PADDING, LOUPE_MAX_ACTUAL_SCALE, shortcutGroups } from "./lib/constants";
import { HARDWARE_PRESETS } from "./lib/hardwareController";
import {
  captureDateKey,
  comparePhotoNames,
  isMacPlatform,
  shortcutLabel,
  undoShortcutLabel,
} from "./lib/format";
import { GLASS_DIALOG_OPTICS, GLASS_POPOVER_OPTICS } from "./lib/glassOptics";
import {
  applyPhotoChanges,
  buildBurstGroups,
  buildLibraryItems,
  buildVisualGroupsFromClusters,
  collapsePhotoStacks,
  galleryRowForIndex,
  indexPhotos,
  scanOrder,
  rowAt,
  selectionForItem,
  thumbnailCacheKeys,
  verticalGridTarget,
} from "./lib/library";
import { findLibraryItemIndexForPath, pickLatestIngestedPhoto } from "./lib/liveIngest";
import { tauriApi } from "./lib/tauriApi";
import { acquireThumbnail, clearThumbnailCache, preloadThumbnail, readThumbnailSource, rememberThumbnailSource } from "./lib/thumbnailCache";
import type {
  AdvancedFilter,
  AppUpdateInfo,
  BurstInfo,
  CacheStatus,
  Decision,
  DecisionHistoryEntry,
  DecisionMigrationConflict,
  FaceFocusMetric,
  GalleryItem,
  GalleryRow,
  HardwareAction,
  HardwarePresetId,
  LastAction,
  LibraryChange,
  NativeSyncStatus,
  Photo,
  PhotoIptc,
  ReviewSession,
  ReviewSnapshot,
  ScanProgress,
  ScanUpdate,
  SemanticTagSuggestion,
  SessionUpdateMode,
  ShortcutAction,
  SortOption,
  StackMode,
  ThumbnailWarmupProgress,
  Toast,
  View,
  Workspace,
} from "./types/photo";
import "./styles/App.css";

const SettingsPage = lazy(() =>
  import("./components/settings/SettingsPage").then((module) => ({ default: module.SettingsPage })),
);
const CommandPalette = lazy(() =>
  import("./components/dialogs/CommandPalette").then((module) => ({ default: module.CommandPalette })),
);
const AiBatchApplyDialog = lazy(() =>
  import("./components/dialogs/AiBatchApplyDialog").then((module) => ({
    default: module.AiBatchApplyDialog,
  })),
);
const ClientDelivery = lazy(() => import("./components/dialogs/ClientDelivery").then(module => ({ default: module.ClientDelivery })));
const CopyPicksDialog = lazy(() =>
  import("./components/dialogs/CopyPicksDialog").then((module) => ({
    default: module.CopyPicksDialog,
  })),
);
const AnalyticsReportDialog = lazy(() =>
  import("./components/dialogs/AnalyticsReportDialog").then((module) => ({
    default: module.AnalyticsReportDialog,
  })),
);
const PeopleDialog = lazy(() =>
  import("./components/dialogs/PeopleDialog").then((module) => ({
    default: module.PeopleDialog,
  })),
);
const IptcDialog = lazy(() =>
  import("./components/dialogs/IptcDialog").then((module) => ({
    default: module.IptcDialog,
  })),
);
const IngestWorkspace = lazy(() =>
  import("./components/ingest/IngestWorkspace").then((module) => ({
    default: module.IngestWorkspace,
  })),
);
const ProofingPackDialog = lazy(() =>
  import("./components/dialogs/ProofingPackDialog").then((module) => ({
    default: module.ProofingPackDialog,
  })),
);

export default function App() {
  const {
    theme,
    setTheme,
    shortcuts,
    setShortcuts,
    resetDefaultShortcuts,
    gridSize,
    setGridSize,
    gridMode,
    setGridMode,
    autoAdvance,
    setAutoAdvance,
    burstGapMs,
    setBurstGapMs,
    previewProfile,
    setPreviewProfile,
    preloadCount,
    setPreloadCount,
    aiTier,
    setAiTier,
    autoAnalyzeOnOpen,
    setAutoAnalyzeOnOpen,
    visualSimilarityThreshold,
    setVisualSimilarityThreshold,
    rawCacheOnly,
    setRawCacheOnly,
    autoSyncXmp,
    setAutoSyncXmp,
    externalEditorPath,
    setExternalEditorPath,
    recentLibraries,
    rememberRecentLibrary,
    removeRecentLibrary,
    filmstripOpen,
    toggleFilmstrip,
    showReviewHint,
    dismissReviewHint,
    iptcTemplates,
    setIptcTemplates,
    codeReplacementRaw,
    setCodeReplacementRaw,
    codeReplacementDelimiter,
    setCodeReplacementDelimiter,
    autoTagVocabulary,
    setAutoTagVocabulary,
    includeNamedPeopleInXmp,
    setIncludeNamedPeopleInXmp,
    hardwareEnabled,
    setHardwareEnabled,
    hardwarePreset,
    setHardwarePreset,
    hardwareBindings,
    setHardwareBindings,
  } = usePreferences();

  const {
    loupeScale,
    loupePan,
    loupeStageRef,
    updateLoupeScale,
    setLoupeNativeScale,
    toggleLoupeDetail,
    focusLoupePoint,
    resetLoupe,
    startLoupePan,
    moveLoupePan,
    endLoupePan,
    nudgeLoupePan,
    compareZoom,
    setCompareZoom,
    comparePan,
    setComparePan,
    startComparePan,
    moveComparePan,
    endComparePan,
    nudgeComparePan,
    resetCompare,
  } = useViewportPanZoom();

  const [root, setRoot] = useState("");
  const [{ photos, photoIndex }, setLibrary] = useState(() => ({ photos: [] as Photo[], photoIndex: indexPhotos([]) }));
  const [ratiosByPath, setRatiosByPath] = useState<Record<string, number>>({});
  const [active, setActive] = useState(0);
  const [view, setView] = useState<View>("grid");
  const [sortBy, setSortBy] = useState<SortOption>("name-asc");
  const [editingShortcut, setEditingShortcut] = useState<ShortcutAction | null>(null);
  const [shortcutStatus, setShortcutStatus] = useState("");
  const [filter, setFilter] = useState<"all" | Decision>("all");
  const [advancedFilter, setAdvancedFilter] = useState<AdvancedFilter>(emptyAdvancedFilter);
  const [filterBarOpen, setFilterBarOpen] = useState(false);
  const [showAdvancedFilters, setShowAdvancedFilters] = useState(false);
  const [loupeMetrics, setLoupeMetrics] = useState<{ fit: number; nativeScale: number; maxScale: number } | null>(null);
  const [search, setSearch] = useState("");
  const [searchResults, setSearchResults] = useState<string[] | null>(null);
  const [externalChanges, setExternalChanges] = useState(0);
  const [liveIngest, setLiveIngest] = useState(false);
  const [liveIngestPaused, setLiveIngestPaused] = useState(false);
  const [liveIngestNewCount, setLiveIngestNewCount] = useState(0);
  const [status, setStatus] = useState("開啟一個照片資料夾，開始篩選。");
  const [cacheStatus, setCacheStatus] = useState<CacheStatus | null>(null);
  const [syncStatus, setSyncStatus] = useState<NativeSyncStatus | null>(null);
  const [migrationConflicts, setMigrationConflicts] = useState<DecisionMigrationConflict[]>([]);
  const [reviewSession, setReviewSession] = useState<ReviewSession | null>(null);
  const [burstBestFrames, setBurstBestFrames] = useState<Map<string, string>>(new Map());
  const [decisionHistory, setDecisionHistory] = useState<DecisionHistoryEntry[]>([]);
  const [reviewSnapshots, setReviewSnapshots] = useState<ReviewSnapshot[]>([]);
  const [workspace, setWorkspace] = useState<Workspace>("cull");
  const workspaceRef = useRef<Workspace>("cull");
  workspaceRef.current = workspace;
  const [settings, setSettings] = useState(false);
  const [toast, setToast] = useState<Toast | null>(null);
  const [reviewCompleteDismissed, setReviewCompleteDismissed] = useState(false);
  const [undoStack, setUndoStack] = useState<LastAction[]>([]);
  const [saving, setSaving] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgress | null>(null);
  const [thumbnailProgress, setThumbnailProgress] = useState<ThumbnailWarmupProgress | null>(null);
  const [comparison, setComparison] = useState<string[]>([]);
  const [selection, setSelection] = useState<string[]>([]);
  const [selectionAnchor, setSelectionAnchor] = useState<number | null>(null);
  const [gridScrollTop, setGridScrollTop] = useState(0);
  const [stackMode, setStackMode] = useState<StackMode>("none");
  const [expandedBursts, setExpandedBursts] = useState<Set<string>>(() => new Set());
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [dragOverLibrary, setDragOverLibrary] = useState(false);
  const [showClipping, setShowClipping] = useState(false);
  const [showFocusPeaking, setShowFocusPeaking] = useState(false);
  const [showAfOverlay, setShowAfOverlay] = useState(false);
  const [activeFaceIndex, setActiveFaceIndex] = useState(-1);
  const [aiBatchDialogOpen, setAiBatchDialogOpen] = useState(false);
  const [analyticsOpen, setAnalyticsOpen] = useState(false);
  const [peopleDialogOpen, setPeopleDialogOpen] = useState(false);
  const [iptcDialogOpen, setIptcDialogOpen] = useState(false);
  const [clientMode, setClientMode] = useState<"compare" | "history" | null>(null);
  const [proofingPackOpen, setProofingPackOpen] = useState(false);
  const [recordingHardwareAction, setRecordingHardwareAction] = useState<HardwareAction | null>(null);
  const [secondaryOpen, setSecondaryOpen] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [updateReminder, setUpdateReminder] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [resumeOffer, setResumeOffer] = useState<{
    session: ReviewSession; photoName: string; relativePath: string; missing: boolean;
  } | null>(null);
  const [resumeProblem, setResumeProblem] = useState("");
  const [resumeMode, setResumeMode] = useState<"original" | "next" | null>(null);
  const [deliveryReport, reportDelivery] = useState<DeliveryReportData | null>(null);
  const [reviewSyncOpen, setReviewSyncOpen] = useState(false);
  const [handoffInfo,setHandoffInfo] = useState<HandoffStatus>();
  const [reopening,setReopening] = useState(false);
  const [branch,setBranch] = useState("");
  const [deferChoice,setDeferChoice] = useState<{resolve:(approved:boolean)=>void}>();
  const [handoffOpen, setHandoffOpen] = useState(false);
  const [handoffError, setHandoffError] = useState("");
  const [closing, setClosing] = useState(false);
  const closingRef = useRef(false);
  const sessionQueue = useRef<Promise<unknown>>(Promise.resolve());

  const toastTimerRef = useRef<number | null>(null);
  const gridScrollFrameRef = useRef<number | null>(null);
  const pendingGridScrollTopRef = useRef(0);
  const ratioFrameRef = useRef<number | null>(null);
  const pendingRatiosRef = useRef(new Map<string, number>());
  const scanningRootRef = useRef("");
  const scanInProgressRef = useRef<string | null>(null);
  const scanGenerationRef = useRef(0);
  const libraryGenerationRef = useRef(0);
  const sessionSeqRef = useRef(0);
  const preferredActivePathRef = useRef<string | null>(null);
  const followActiveRef = useRef(false);
  const autoAnalyzedRootsRef = useRef<Set<string>>(new Set());
  const photosRef = useRef<Photo[]>(photos);
  photosRef.current = photos;
  const liveIngestRef = useRef(liveIngest);
  liveIngestRef.current = liveIngest;
  const liveIngestPausedRef = useRef(liveIngestPaused);
  liveIngestPausedRef.current = liveIngestPaused;
  const liveIngestLatestPathRef = useRef<string | null>(null);
  const liveIngestRefreshingRef = useRef(false);
  const liveIngestPendingPathsRef = useRef<string[]>([]);

  const notify = useCallback((message: string, undo = false) => {
    setToast({ message, undo });
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), undo ? 8000 : 3000);
  }, []);

  const {
    semanticModelStatus,
    semanticDownloadProgress,
    downloadingSemantic,
    semanticError,
    semanticIndexProgress,
    indexingSemantic,
    semanticIndexedCount,
    semanticLegacyCount,
    semanticMode,
    setSemanticMode,
    semanticMatches,
    searchingSemantic,
    visualClusters,
    clusteringVisual,
    similarSource,
    similarMatches,
    downloadSemanticModels,
    deleteSemanticModels,
    indexSemanticLibrary,
    refreshSemanticIndexCount,
    findSimilarToPhoto,
    clearSimilarSearch,
  } = useSemanticSearch({
    root,
    photos,
    search,
    stackMode,
    visualSimilarityThreshold,
    notify,
  });

  const {
    assistanceByPath,
    aiModelStatus,
    aiDownloadProgress,
    aiAnalysisProgress,
    downloadingAiModels,
    aiDownloadError,
    analyzingAi,
    downloadAiModels,
    deleteAiModels,
    runAssistance,
    clearAssistance,
    reloadCachedAssistance,
  } = useAiAssistance({
    root: root || null,
    aiTier,
    photos,
    libraryGenerationRef,
    setStatus,
    onSemanticSynced: () => {
      void refreshSemanticIndexCount();
    },
  });

  const {
    faceIdModelStatus,
    downloadingFaceId,
    faceIdDownloadProgress,
    people,
    clusteringPeople,
    activePersonId,
    setActivePersonId,
    refreshPeople,
    downloadFaceIdModel,
    deleteFaceIdModel,
    runClusterPeople,
    renamePerson,
    togglePersonVip,
    mergePeople,
  } = usePeopleClustering({
    root: root || null,
    aiTier,
    onAssistanceChanged: () => {
      void reloadCachedAssistance();
    },
    showToast: notify,
  });

  const codeReplacementTable = useMemo(
    () => parseCodeReplacementTable(codeReplacementRaw),
    [codeReplacementRaw],
  );
  const photosByPath = useMemo(() => {
    const map = new Map<string, Photo>();
    for (const photo of photos) map.set(photo.relativePath, photo);
    return map;
  }, [photos]);
  const activePerson = useMemo(
    () => (activePersonId !== null ? people.find((p) => p.id === activePersonId) ?? null : null),
    [activePersonId, people],
  );
  const activePersonPaths = useMemo(
    () => (activePerson ? new Set(activePerson.photoPaths) : null),
    [activePerson],
  );

  const lastAction = undoStack[undoStack.length - 1] ?? null;
  const nativeTagSystem = isMacPlatform() ? "Finder 標籤" : "系統標籤";

  const stats = useMemo(() => {
    const next = { all: photos.length, unreviewed: 0, keep: 0, reject: 0 };
    for (const photo of photos) next[photo.decision] += 1;
    return next;
  }, [photos]);
  const searchPaths = useMemo(() => new Set(searchResults ?? []), [searchResults]);
  const semanticScoreByPath = useMemo(
    () => new Map((semanticMatches ?? []).map((item) => [item.relativePath, item.score])),
    [semanticMatches],
  );
  const similarScoreByPath = useMemo(
    () => new Map((similarMatches ?? []).map((item) => [item.relativePath, item.score])),
    [similarMatches],
  );
  const selectedPaths = useMemo(() => new Set(selection), [selection]);
  const orderedEntries = useMemo(() => scanOrder(photoIndex, sortBy), [photoIndex, sortBy]);
  const failedPreviewPaths = useMemo(
    () => new Set(cacheStatus?.failures.map((failure) => failure.relativePath) ?? []),
    [cacheStatus?.failures],
  );

  const visible = useMemo(() => {
    const term = search.trim().toLocaleLowerCase();
    const focalTerm = advancedFilter.focal.toLocaleLowerCase();
    const isoTerm = advancedFilter.iso.toLocaleLowerCase();
    const apertureTerm = advancedFilter.aperture.toLocaleLowerCase();
    const minRatingNum = advancedFilter.minRating ? Number(advancedFilter.minRating) : 0;
    const minSizeBytes = advancedFilter.minSize ? Number(advancedFilter.minSize) * 1_000_000 : 0;
    const maxSizeBytes = advancedFilter.maxSize ? Number(advancedFilter.maxSize) * 1_000_000 : 0;

    function matchesFilter(photo: Photo) {
      if (filter !== "all" && photo.decision !== filter) return false;
      if (advancedFilter.camera && photo.camera !== advancedFilter.camera) return false;
      if (advancedFilter.lens && photo.lens !== advancedFilter.lens) return false;
      if (focalTerm && !(photo.focalLength ?? "").toLocaleLowerCase().includes(focalTerm)) return false;
      if (isoTerm && !((photo.iso ?? photo.exposure ?? "").toLocaleLowerCase().includes(isoTerm))) return false;
      if (apertureTerm && !((photo.aperture ?? photo.exposure ?? "").toLocaleLowerCase().includes(apertureTerm))) return false;
      if (advancedFilter.dateFrom || advancedFilter.dateTo) {
        const captured = captureDateKey(photo.capturedAt);
        if (advancedFilter.dateFrom && (!captured || captured < advancedFilter.dateFrom)) return false;
        if (advancedFilter.dateTo && (!captured || captured > advancedFilter.dateTo)) return false;
      }
      if (minRatingNum && photo.rating < minRatingNum) return false;
      if (advancedFilter.colorLabel !== "all" && (photo.colorLabel ?? "none") !== advancedFilter.colorLabel) return false;
      if (minSizeBytes && photo.size < minSizeBytes) return false;
      if (maxSizeBytes && photo.size > maxSizeBytes) return false;
      if (advancedFilter.assistance !== "all") {
        const assist = assistanceByPath.get(photo.relativePath);
        if (advancedFilter.assistance === "best" && !assist?.recommendedBest) return false;
        if (advancedFilter.assistance === "blur" && !assist?.blurHint) return false;
        if (advancedFilter.assistance === "blink" && !assist?.blinkHint) return false;
        if (advancedFilter.assistance === "exposure" && !assist?.exposureHint) return false;
        if (advancedFilter.assistance === "similar" && !assist?.similarGroup) return false;
      }
      if (advancedFilter.gpsOnly && (photo.gpsLat === undefined || photo.gpsLon === undefined)) return false;
      if (advancedFilter.location && photo.gpsPlace !== advancedFilter.location) return false;
      if (advancedFilter.preview === "failed" && !failedPreviewPaths.has(photo.relativePath)) return false;
      if (advancedFilter.preview === "ready" && failedPreviewPaths.has(photo.relativePath)) return false;
      if (similarSource && similarMatches && !similarScoreByPath.has(photo.relativePath)) return false;
      if (activePersonPaths && !activePersonPaths.has(photo.relativePath)) return false;
      if (!term) return true;
      if (semanticMode && semanticMatches) return semanticScoreByPath.has(photo.relativePath);
      if (searchResults) {
        return searchPaths.has(photo.relativePath)
          || Boolean(photo.gpsPlace?.toLocaleLowerCase().includes(term))
          || Boolean(photo.keywords?.some((kw) => kw.toLocaleLowerCase().includes(term)));
      }
      return photo.name.toLocaleLowerCase().includes(term)
        || photo.camera?.toLocaleLowerCase().includes(term)
        || photo.lens?.toLocaleLowerCase().includes(term)
        || Boolean(photo.gpsPlace?.toLocaleLowerCase().includes(term))
        || Boolean(photo.keywords?.some((kw) => kw.toLocaleLowerCase().includes(term)));
    }
    const matches: Photo[] = [];
    for (let i = 0; i < photos.length; i++) {
      const photo = photos[orderedEntries ? orderedEntries[i].position : i];
      if (matchesFilter(photo)) matches.push(photo);
    }
    const useSimilarOrder = Boolean(similarSource && similarMatches);
    const useSemanticOrder = Boolean(semanticMode && term && semanticMatches);
    if (orderedEntries && !useSemanticOrder && !useSimilarOrder) return matches;
    return matches.sort((left, right) => {
      if (useSimilarOrder) {
        const rightSim = similarScoreByPath.get(right.relativePath) ?? -1;
        const leftSim = similarScoreByPath.get(left.relativePath) ?? -1;
        if (rightSim !== leftSim) return rightSim - leftSim;
      }
      if (useSemanticOrder) {
        const rightSem = semanticScoreByPath.get(right.relativePath) ?? -1;
        const leftSem = semanticScoreByPath.get(left.relativePath) ?? -1;
        if (rightSem !== leftSem) return rightSem - leftSem;
      }
      if (sortBy === "rating-desc") return right.rating - left.rating || comparePhotoNames(left.name, right.name) || stableTie(left, right);
      if (sortBy === "quality-desc") {
        const rightScore = assistanceByPath.get(right.relativePath)?.qualityScore ?? -1;
        const leftScore = assistanceByPath.get(left.relativePath)?.qualityScore ?? -1;
        return rightScore - leftScore || comparePhotoNames(left.name, right.name) || stableTie(left, right);
      }
      return 0; // Stable sort preserves the precomputed name or capture order on tied scores.
    });
  }, [photos, filter, search, searchPaths, searchResults, semanticMode, semanticMatches, semanticScoreByPath, similarSource, similarMatches, similarScoreByPath, activePersonPaths, sortBy, advancedFilter, assistanceByPath, failedPreviewPaths, orderedEntries]);

  const preLibraryItems = useMemo(() => buildLibraryItems(visible, photoIndex), [visible, photoIndex]);
  const preBurstGroups = useMemo(() => buildBurstGroups(preLibraryItems, burstGapMs, photoIndex), [preLibraryItems, burstGapMs, photoIndex]);
  const preBurstPaths = useMemo(
    () => new Set(advancedFilter.burstOnly ? preBurstGroups.flatMap((group) => group.photos.map((photo) => photo.relativePath)) : []),
    [preBurstGroups, advancedFilter.burstOnly],
  );
  const filteredLibraryItems = useMemo(
    () => !advancedFilter.burstOnly && !advancedFilter.pairedOnly ? preLibraryItems : preLibraryItems.filter(
      (item) => (!advancedFilter.burstOnly || item.photos.some((photo) => preBurstPaths.has(photo.relativePath)))
        && (!advancedFilter.pairedOnly || item.kind === "pair"),
    ),
    [preLibraryItems, advancedFilter.burstOnly, advancedFilter.pairedOnly, preBurstPaths],
  );
  const burstGroups = useMemo(
    () => (advancedFilter.burstOnly || advancedFilter.pairedOnly ? buildBurstGroups(filteredLibraryItems, burstGapMs, photoIndex) : preBurstGroups),
    [advancedFilter.burstOnly, advancedFilter.pairedOnly, burstGapMs, filteredLibraryItems, preBurstGroups, photoIndex],
  );
  const { groups: visualGroups, usedFallback: visualUsedFallback } = useMemo(
    () => buildVisualGroupsFromClusters(filteredLibraryItems, visualClusters, assistanceByPath),
    [filteredLibraryItems, visualClusters, assistanceByPath],
  );
  const libraryItems = useMemo(() => {
    if (stackMode === "burst") {
      return collapsePhotoStacks(filteredLibraryItems, burstGroups, burstBestFrames, assistanceByPath, expandedBursts, "burst");
    }
    if (stackMode === "visual") {
      return collapsePhotoStacks(filteredLibraryItems, visualGroups, burstBestFrames, assistanceByPath, expandedBursts, "visual");
    }
    return filteredLibraryItems;
  }, [stackMode, filteredLibraryItems, burstGroups, visualGroups, burstBestFrames, assistanceByPath, expandedBursts]);
  const visibleIndexByPath = useMemo(() => {
    const index = new Map<string, number>();
    libraryItems.forEach((item, position) => {
      for (const photo of item.photos) index.set(photo.relativePath, position);
    });
    return index;
  }, [libraryItems]);
  const { selectedItems, selectedPhotos } = useMemo(() => {
    const positions = new Set<number>();
    const selected: number[] = [];
    for (const path of selection) {
      const visibleIndex = visibleIndexByPath.get(path);
      const entry = photoIndex.get(path);
      if (visibleIndex === undefined || !entry) continue;
      positions.add(visibleIndex);
      selected.push(entry.position);
    }
    // The dock counts pairs in display order. Batch writes use individual files in scan order.
    return {
      selectedItems: [...positions].sort((a, b) => a - b).map((i) => libraryItems[i]),
      selectedPhotos: selected.sort((a, b) => a - b).map((i) => photos[i]),
    };
  }, [selection, visibleIndexByPath, photoIndex, libraryItems, photos]);
  const burstByPhoto = useMemo(() => {
    const next = new Map<string, BurstInfo>();
    burstGroups.forEach((group) => group.photos.forEach((photo, position) => next.set(photo.relativePath, { position, total: group.photos.length, group })));
    return next;
  }, [burstGroups]);
  const currentItem = libraryItems[active] ?? libraryItems[0];
  const current = currentItem?.primary;
  const comparisonPhotos = useMemo(
    () => comparison.flatMap((path) => {
      const entry = photoIndex.get(path);
      return entry ? [photos[entry.position]] : [];
    }),
    [comparison, photoIndex, photos],
  );
  const currentBurst = current ? burstByPhoto.get(current.relativePath) : undefined;
  const aiBestPhotos = useMemo(
    () => assistanceByPath.size
      ? photos.filter((photo) => assistanceByPath.get(photo.relativePath)?.recommendedBest)
      : [],
    [photos, assistanceByPath],
  );
  const reviewed = stats.all - stats.unreviewed;
  const advancedFilterCount = activeFilterChips(advancedFilter).length;
  const filterBarActiveCount = (filter !== "all" ? 1 : 0) + (search.trim() ? 1 : 0) + advancedFilterCount;

  const { gridViewportRef, gridBounds, saveGridPosition } = useGridViewport(
    workspace === "cull" && !settings && view === "grid" && libraryItems.length > 0,
    root,
    setGridScrollTop,
  );
  const columnCount = Math.max(1, Math.floor((Math.max(gridBounds.width - GRID_PADDING * 2, gridSize) + GRID_GAP) / (gridSize + GRID_GAP)));
  const cardWidth = Math.max(gridSize, (Math.max(gridBounds.width - GRID_PADDING * 2, gridSize) - (columnCount - 1) * GRID_GAP) / columnCount);
  const cardHeight = gridMode === "square" ? Math.round(cardWidth) : Math.round(cardWidth * 0.75 + 76);
  const rowStride = cardHeight + GRID_GAP;
  const rowCount = Math.ceil(libraryItems.length / columnCount);
  const firstRow = Math.max(0, Math.floor(Math.max(0, gridScrollTop - GRID_PADDING) / rowStride) - 2);
  const lastRow = Math.min(rowCount, Math.ceil((Math.max(0, gridScrollTop - GRID_PADDING) + Math.max(gridBounds.height, rowStride)) / rowStride) + 2);
  const virtualStart = firstRow * columnCount;
  const virtualEnd = lastRow * columnCount;
  const virtualItems = useMemo(
    () => libraryItems.slice(virtualStart, virtualEnd),
    [libraryItems, virtualStart, virtualEnd],
  );

  const galleryRows = useMemo(() => {
    if (gridMode !== "photo" || !libraryItems.length) return [] as GalleryRow[];
    const availableWidth = Math.max(320, gridBounds.width - GRID_PADDING * 2);
    const preferredHeight = Math.max(120, Math.min(260, gridSize));
    const rows: GalleryRow[] = [];
    let pending: GalleryItem[] = [];
    let ratioTotal = 0;
    let top = GRID_PADDING;
    const finishRow = () => {
      if (!pending.length) return;
      const height = Math.max(92, (availableWidth - GRID_GAP * (pending.length - 1)) / ratioTotal);
      const items = pending.map((item) => ({ ...item, width: item.ratio * height }));
      rows.push({ items, height, top });
      top += height + GRID_GAP;
      pending = [];
      ratioTotal = 0;
    };
    libraryItems.forEach((item, index) => {
      const ratio = Math.max(0.45, Math.min(3.2, ratiosByPath[item.primary.relativePath] ?? item.primary.ratio ?? 4 / 3));
      if (pending.length && (ratioTotal + ratio) * preferredHeight + GRID_GAP * pending.length > availableWidth) finishRow();
      pending.push({ item, index, ratio, width: 0 });
      ratioTotal += ratio;
    });
    finishRow();
    return rows;
  }, [libraryItems, ratiosByPath, gridBounds.width, gridMode, gridSize]);

  const firstGalleryRow = Math.max(0, rowAt(galleryRows, Math.max(0, gridScrollTop - GRID_PADDING)) - 2);
  const lastGalleryRow = Math.min(galleryRows.length, rowAt(galleryRows, gridScrollTop + Math.max(gridBounds.height, 300)) + 3);
  const galleryHeight = galleryRows.length ? galleryRows[galleryRows.length - 1].top + galleryRows[galleryRows.length - 1].height + GRID_PADDING : gridBounds.height;
  const activeGalleryRow = useMemo(() => galleryRowForIndex(galleryRows, active), [active, galleryRows]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    if (reviewed < stats.all && reviewCompleteDismissed) setReviewCompleteDismissed(false);
  }, [reviewed, stats.all, reviewCompleteDismissed]);

  const closeSettings = useCallback(() => {
    setEditingShortcut(null);
    setRecordingHardwareAction(null);
    setSettings(false);
  }, []);

  const rememberRatio = useCallback((relativePath: string, image: HTMLImageElement) => {
    const ratio = image.naturalWidth / image.naturalHeight;
    if (!Number.isFinite(ratio) || ratio <= 0) return;
    pendingRatiosRef.current.set(relativePath, ratio);
    if (ratioFrameRef.current !== null) return;
    ratioFrameRef.current = window.requestAnimationFrame(() => {
      ratioFrameRef.current = null;
      const ratios = pendingRatiosRef.current;
      pendingRatiosRef.current = new Map();
      setRatiosByPath((currentRatios) => {
        let changed = false;
        const next = { ...currentRatios };
        ratios.forEach((nextRatio, path) => {
          if (Math.abs((currentRatios[path] ?? 0) - nextRatio) <= 0.01) return;
          next[path] = nextRatio;
          changed = true;
        });
        return changed ? next : currentRatios;
      });
    });
  }, []);

  async function choose() {
    if (scanning) return;
    try {
      const folder = await open({ directory: true, multiple: false, title: "選擇照片資料夾" });
      if (typeof folder === "string") await scan(folder);
    } catch {
      setStatus("無法開啟資料夾選取對話框。");
    }
  }

  async function refreshLibraryTools(folder = root, expectedGeneration = libraryGenerationRef.current) {
    if (!folder) return null;
    const [cache, sync, session, bestFrames, snapshots, conflicts] = await Promise.all([
      tauriApi.cacheStatus(folder).catch(() => null),
      tauriApi.nativeSyncStatus(folder).catch(() => null),
      tauriApi.resumeReviewSession(folder).catch(() => null),
      tauriApi.burstBestFrames(folder).catch(() => []),
      tauriApi.reviewSnapshots(folder).catch(() => []),
      tauriApi.decisionMigrationConflicts(folder).catch(() => []),
    ]);
    if (libraryGenerationRef.current !== expectedGeneration) return null;
    setCacheStatus(cache);
    setSyncStatus(sync);
    setReviewSession(session);
    setBurstBestFrames(new Map(bestFrames.map((frame) => [frame.burstId, frame.relativePath])));
    setReviewSnapshots(snapshots);
    setMigrationConflicts(conflicts);
    return { session };
  }

  async function scan(folder: string) {
    if (closingRef.current || clientMode || proofingPackOpen || copyingPicks || reviewSyncOpen || installingUpdate) return;
    if (scanInProgressRef.current) {
      setStatus("圖庫正在更新；完成後即可重新整理。");
      return;
    }
    const changedLibrary = root !== folder;
    if (changedLibrary && root && !await closeForHandoff(false)) {
      setStatus("圖庫尚未關閉，請完成目前的工作後再切換。");
      return;
    }
    const previousActivePath = current?.relativePath ?? null;
    const previousView = view;
    const generation = scanGenerationRef.current + 1;
    if (changedLibrary) {
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
      setToast(null);
      libraryGenerationRef.current += 1;
      sessionSeqRef.current += 1;
    }
    const libGen = libraryGenerationRef.current;
    const isCurrentScan = () => scanGenerationRef.current === generation && scanInProgressRef.current === folder;
    scanGenerationRef.current = generation;
    scanInProgressRef.current = folder;
    scanningRootRef.current = folder;
    setScanning(true);
    setScanProgress({ phase: "讀取圖庫索引", processed: 0, total: 0 });
    setThumbnailProgress(null);
    if (changedLibrary) {
      clearThumbnailCache();
      clearAssistance();
      setLibrary({ photos: [], photoIndex: indexPhotos([]) });
      setRatiosByPath({});
      setActive(0);
      setView("grid");
      setUndoStack([]);
      setComparison([]);
      setSelection([]);
      setSelectionAnchor(null);
      resetCompare();
      setSearchResults(null);
      setReviewCompleteDismissed(false);
      setResumeOffer(null);
      setResumeProblem("");
      setResumeMode(null);
      setReviewSession(null);
      setStackMode("none");
      setExpandedBursts(new Set());
      clearSimilarSearch();
    }
    setRoot(folder);
    setStatus("正在建立圖庫索引…");
    try {
      const data = await tauriApi.scanLibrary(folder, previewProfile);
      if (!isCurrentScan()) return;
      const availablePaths = indexPhotos(data);
      const reviewedCount = data.filter((photo) => photo.decision !== "unreviewed").length;
      setLibrary({ photos: data, photoIndex: availablePaths });
      rememberRecentLibrary(folder, data.length, reviewedCount);
      if (changedLibrary) {
        setActive(0);
        setView("grid");
        setLiveIngest(false);
        setLiveIngestPaused(false);
        setLiveIngestNewCount(0);
        liveIngestLatestPathRef.current = null;
        liveIngestPendingPathsRef.current = [];
        setUndoStack([]);
        setComparison([]);
        setSelection([]);
        setSelectionAnchor(null);
        resetCompare();
        setSearchResults(null);
      } else {
        preferredActivePathRef.current = previousActivePath;
        setSelection((items) => items.filter((path) => availablePaths.has(path)));
        setComparison((items) => items.filter((path) => availablePaths.has(path)));
        setUndoStack((stack) => stack.filter((action) => action.photos.every((photo) => availablePaths.has(photo.relativePath))));
        setView(data.length ? previousView : "grid");
      }
      setExternalChanges(0);
      const [watching, tools] = await Promise.all([
        tauriApi.watchLibrary(folder).then(() => true).catch(() => false),
        refreshLibraryTools(folder, libGen),
        refreshPeople(folder),
      ]);
      if (!isCurrentScan()) return;
      if (changedLibrary) {
        const info = await tauriApi.handoffStatus(folder,autoSyncXmp).catch(()=>null);
        if(!isCurrentScan()) return;
        if(info){
          const warning=branchWarning(folder,info);
          if(!warning) branchWarning(folder,info,true);
          if(warning || info.wasDirty || info.xmp.length || info.bulk || info.deliveries || info.finder || info.closedAt){
            setBranch(warning);
            setHandoffError("");
            setHandoffInfo(info);
            setReopening(true);
            setHandoffOpen(true);
          }
        }
      }
      if (changedLibrary && tools?.session && data.length) {
        const session = tools.session;
        const saved = session.photoId
          ? data.find(photo => photo.photoId === session.photoId)
          : data.find(photo => photo.relativePath === session.activePath);
        if (session.workspace || session.pausedAt || (session.activePath && (!saved ||
          data[0].relativePath !== saved.relativePath || (session.activeFilter && session.activeFilter !== "all")))) {
          setResumeOffer({
            session, photoName: saved?.name ?? session.activePath?.split("/").pop() ?? "上次的篩選畫面",
            relativePath: saved?.relativePath ?? "", missing: !saved && Boolean(session.activePath || session.photoId),
          });
        }
      }
      if (!tools?.session && data.length) {
        try {
          const session = await tauriApi.updateReviewSession({
            root: folder,
            id: null,
            activePath: changedLibrary ? data[0].relativePath : previousActivePath ?? data[0].relativePath,
            activeFilter: changedLibrary ? "all" : filter,
            reviewedCount,
            totalCount: data.length,
            paused: false,
          });
          if (isCurrentScan() && libraryGenerationRef.current === libGen) setReviewSession(session);
        } catch {
          /* The photo review flow stays usable even if session metadata is unavailable. */
        }
      }
      setStatus(
        data.length
          ? `已載入 ${data.length} 張影像。篩選決定儲存在此圖庫的 .cadris 資料夾。${watching ? " 正在監看外部更新。" : " 此圖庫目前無法監看外部更新。"}`
          : "這個資料夾沒有支援的影像；請改選含照片的資料夾。",
      );
    } catch (error) {
      if (isCurrentScan()) {
        setScanProgress(null);
        if (changedLibrary) {
          await tauriApi.closeLibrary(folder).catch(() => {});
          setRoot("");
          setLibrary({ photos: [], photoIndex: indexPhotos([]) });
        }
        const message = "無法開啟圖庫。 " + String(error);
        setStatus(message);
        notify(message);
      }
    } finally {
      if (isCurrentScan()) {
        scanInProgressRef.current = null;
        setScanning(false);
        setScanProgress(null);
      }
    }
  }

  function addAiBestToComparison() {
    const paths = [...aiBestPhotos]
      .sort((left, right) => (assistanceByPath.get(right.relativePath)?.qualityScore ?? 0) - (assistanceByPath.get(left.relativePath)?.qualityScore ?? 0))
      .map((photo) => photo.relativePath)
      .filter((path) => !comparison.includes(path))
      .slice(0, Math.max(0, 8 - comparison.length));
    if (!paths.length) {
      notify("無法加入 AI 最佳照片：比較清單已滿，或都已加入。");
      return;
    }
    setComparison((items) => [...items, ...paths]);
    notify(`已加入 ${paths.length} 張 AI 推薦最佳照片比較`);
  }

  async function saveSnapshot() {
    if (!root) return;
    const libGen = libraryGenerationRef.current;
    try {
      await tauriApi.createReviewSnapshot(root, "手動快照");
      await refreshLibraryTools(root, libGen);
      if (libraryGenerationRef.current !== libGen) return;
      setStatus("已建立可攜的決定快照。");
      notify("已建立快照");
    } catch {
      setStatus("無法建立決定快照。");
    }
  }

  async function mergeSnapshot(id: string) {
    if (!root) return;
    try {
      const result = await tauriApi.mergeReviewSnapshot(root, id);
      await scan(root);
      setStatus(`已從快照還原 ${result.restored} 項決定${result.skippedNewer ? `；略過 ${result.skippedNewer} 項較新的決定` : ""}。`);
    } catch {
      setStatus("無法合併決定快照。");
    }
  }

  const portableView = useMemo<PortableView>(() => ({
    version: 1, search, advancedFilter, sortBy, stackMode, expanded: [...expandedBursts],
    gridMode, gridSize, view: view === "loupe" ? "loupe" : "grid", burstGapMs,
    threshold: visualSimilarityThreshold, semantic: semanticMode, personId: activePersonId,
    similarPath: similarSource?.relativePath,
  }), [search, advancedFilter, sortBy, stackMode, expandedBursts, gridMode, gridSize, view, burstGapMs,
    visualSimilarityThreshold, semanticMode, activePersonId, similarSource?.relativePath]);

  const updateSession = useCallback(async (mode: SessionUpdateMode | "handoff" = "save", silent = false, alias = deviceLabel()) => {
    if (!root || !photos.length || (closingRef.current && mode !== "handoff")) return;
    if (resumeOffer && mode === "save") return;
    const libGen = libraryGenerationRef.current;
    const seq = ++sessionSeqRef.current;
    const paused = mode === "pause" || (mode !== "resume" && Boolean(reviewSession?.pausedAt));
    const write = sessionQueue.current.catch(() => {}).then(() => tauriApi.updateReviewSession({
      root, id: reviewSession?.id ?? null, activePath: current?.relativePath ?? null,
      activeFilter: filter, reviewedCount: reviewed, totalCount: stats.all, paused,
      workspace: portableView, device: alias,
    }));
    sessionQueue.current = write;
    try {
      const session = await write;
      if (libraryGenerationRef.current !== libGen || sessionSeqRef.current !== seq) return;
      setReviewSession(session);
      if (!silent) {
        setStatus(mode === "pause" ? "工作階段已暫停，可從相同圖庫繼續。" : mode === "resume" ? "工作階段已繼續。" : "工作階段已儲存，目前位置可繼續。");
      }
    } catch (error) {
      if (mode === "handoff") throw error;
      if (libraryGenerationRef.current === libGen) setStatus("無法儲存工作階段，請檢查磁碟。");
    }
  }, [current?.relativePath, filter, photos.length, reviewSession?.id, reviewSession?.pausedAt, reviewed, root, stats.all, portableView, resumeOffer]);

  async function closeForHandoff(showResult: boolean, alias = deviceLabel()) {
    if (!root || clientMode || proofingPackOpen || copyingPicks || reviewSyncOpen || closingRef.current || saving || scanning || backupBusy) return false;
    closingRef.current = true;
    setClosing(true);
    setHandoffError("");
    try {
      await flushNotes();
      await flushXmp();
      const info = await tauriApi.handoffStatus(root);
      if (!info.bulk && pendingCount() > info.xmp.reduce((n,x)=>n+x.paths.length,0))
        throw Error("XMP 待辦尚未完整保存，請在交付選單重新同步。");
      if (info.bulk || info.xmp.length || info.finder || info.deliveries) {
        const unchanged=showResult && handoffInfo && JSON.stringify(handoffInfo)===JSON.stringify(info);
        if(!unchanged){
          setHandoffInfo(info);
          setReopening(false);
          setHandoffOpen(true);
          setHandoffError("仍有待辦，請檢查後選擇是否稍後處理。");
          const approved=await new Promise<boolean>(resolve=>setDeferChoice({resolve}));
          setDeferChoice(undefined);
          if(!approved){setHandoffOpen(false);return false;}
          if(JSON.stringify(await tauriApi.handoffStatus(root))!==JSON.stringify(info))
            throw Error("待辦已變更，請重新檢查。");
        }
      }
      if (secondaryOpen) {
        await tauriApi.closeSecondaryDisplay();
        setSecondaryOpen(false);
      }
      await sessionQueue.current.catch(() => {});
      if (!resumeOffer && !reviewSession?.pausedAt) await updateSession("handoff", true, alias);
      await tauriApi.closeLibrary(root,alias);
      branchWarning(root,{...info,revision:info.revision+1},true);
      libraryGenerationRef.current++;
      sessionSeqRef.current++;
      clearThumbnailCache();
      clearAssistance();
      clearSimilarSearch();
      setReviewSession(null);
      setResumeOffer(null);
      setResumeMode(null);
      setSelection([]);
      setComparison([]);
      setUndoStack([]);
      setThumbnailProgress(null);
      setLiveIngest(false);
      setLibrary({ photos: [], photoIndex: indexPhotos([]) });
      setView("grid");
      setActive(0);
      setSearch("");
      setSearchResults(null);
      setFilter("all");
      setAdvancedFilter(emptyAdvancedFilter);
      setStackMode("none");
      setSemanticMode(false);
      setRoot("");
      setHandoffOpen(false);
      setExternalChanges(0);
      setToast(null);
      if (showResult) {
        try { localStorage.setItem("cadris.device-label", alias); } catch { /* optional local alias */ }
        const message = "圖庫已關閉，請用系統安全退出磁碟。";
        setStatus(message);
        notify(message);
      }
      return true;
    } catch (error) {
      const message = "圖庫尚未關閉，請勿拔除磁碟。 " + String(error);
      setHandoffError(message);
      setStatus(message);
      if (!showResult) notify(message);
      return false;
    } finally {
      closingRef.current = false;
      setClosing(false);
    }
  }

  async function retrySync(repair = false) {
    if (!root) return;
    const libGen = libraryGenerationRef.current;
    try {
      const next = repair ? await tauriApi.repairNativeSync(root) : await tauriApi.retryNativeSync(root);
      if (libraryGenerationRef.current !== libGen) return;
      setSyncStatus(next);
      setStatus(next.pending ? `仍有 ${next.pending} 項${nativeTagSystem}同步等待重試。` : `${nativeTagSystem}同步佇列已完成。`);
    } catch {
      setStatus(`無法更新${nativeTagSystem}同步佇列。`);
    }
  }

  async function updateCacheLimit(limitMb: number) {
    if (!root) return;
    const libGen = libraryGenerationRef.current;
    try {
      const next = await tauriApi.setCacheLimit(root, limitMb);
      if (libraryGenerationRef.current === libGen) setCacheStatus(next);
    } catch {
      setStatus("無法更新快取上限。");
    }
  }

  async function clearDerivedCache() {
    if (!root) return;
    const libGen = libraryGenerationRef.current;
    try {
      clearThumbnailCache();
      const next = await tauriApi.clearThumbnailCache(root);
      if (libraryGenerationRef.current !== libGen) return;
      setCacheStatus(next);
      setStatus("已清除縮圖快取；原始照片與篩選決定未變更。");
    } catch {
      setStatus("無法清除縮圖快取。請稍後再試一次。");
    }
  }

  async function resolveMigration(oldPath: string, action: "keep" | "ignore" | "apply", targetPath?: string) {
    if (!root) return;
    try {
      await tauriApi.resolveDecisionMigration({ root, oldPath, action, targetPath: targetPath ?? null });
      await scan(root);
      setStatus(action === "apply" ? "已將既有決定套用到選取的照片。" : action === "keep" ? "已保留原本的決定記錄。" : "已捨棄不再需要的舊決定。");
    } catch {
      setStatus("無法處理這項路徑變更；照片可能已更新，請重新整理後再試。");
    }
  }

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<ScanUpdate>("cadris://scan-progress", (event) => {
      const update = event.payload;
      if (disposed || update.root !== scanningRootRef.current || scanInProgressRef.current !== update.root) return;
      setScanProgress({ phase: update.phase, processed: update.processed, total: update.total, isFirstOpen: update.isFirstOpen });
      const progress = update.total ? ` ${Math.min(update.processed, update.total)} / ${update.total}` : update.processed ? ` ${update.processed}` : "";
      setStatus(update.phase + progress + (update.phase === "完成" ? "" : "…"));
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const query = search.trim();
    if (!root || !query || semanticMode) {
      setSearchResults(null);
      return;
    }
    let cancelled = false;
    setSearchResults(null);
    const timer = window.setTimeout(() => {
      void tauriApi.searchLibrary(root, query)
        .then((paths) => { if (!cancelled) setSearchResults(paths); })
        .catch(() => { if (!cancelled) setSearchResults(null); });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [root, search, semanticMode]);

  const refreshLiveIngest = useCallback(async (changedPaths: string[]) => {
    if (!root || !liveIngestRef.current || closingRef.current) return;
    if (liveIngestRefreshingRef.current) {
      liveIngestPendingPathsRef.current.push(...changedPaths);
      return;
    }
    const targetRoot = root;
    const expectedGen = libraryGenerationRef.current;
    liveIngestRefreshingRef.current = true;
    try {
      let batch = [...changedPaths];
      while (batch.length > 0 || liveIngestPendingPathsRef.current.length > 0) {
        if (closingRef.current || libraryGenerationRef.current !== expectedGen) return;
        if (liveIngestPendingPathsRef.current.length > 0) {
          batch = [...batch, ...liveIngestPendingPathsRef.current];
          liveIngestPendingPathsRef.current = [];
        }
        const previousPaths = new Set(photosRef.current.map((photo) => photo.relativePath));
        const data = await tauriApi.scanLibrary(targetRoot, previewProfile);
        if (libraryGenerationRef.current !== expectedGen || !liveIngestRef.current) {
          return;
        }
        const availablePaths = indexPhotos(data);
        const reviewedCount = data.filter((photo) => photo.decision !== "unreviewed").length;
        setLibrary({ photos: data, photoIndex: availablePaths });
        rememberRecentLibrary(targetRoot, data.length, reviewedCount);
        setExternalChanges(0);

        const newlyAddedCount = data.filter((photo) => !previousPaths.has(photo.relativePath)).length;
        const latest = pickLatestIngestedPhoto(data, batch, previousPaths);
        if (latest) {
          liveIngestLatestPathRef.current = latest.relativePath;
          if (!liveIngestPausedRef.current) {
            preferredActivePathRef.current = latest.relativePath;
            followActiveRef.current = true;
            setSelection([latest.relativePath]);
            setLiveIngestNewCount(0);
            if (newlyAddedCount > 0) {
              setStatus(`即時追隨：已匯入最新照片 ${latest.name}（共 ${data.length} 張）`);
            }
          } else if (newlyAddedCount > 0) {
            setLiveIngestNewCount((count) => Math.min(999, count + newlyAddedCount));
          }
        }
        batch = [];
      }
    } catch {
      // Keep live ingest active and fall back to external change badge if scan fails transiently.
      setExternalChanges((count) => Math.min(999, count + Math.max(1, changedPaths.length)));
    } finally {
      liveIngestRefreshingRef.current = false;
    }
  }, [previewProfile, rememberRecentLibrary, root]);

  const toggleLiveIngest = useCallback(() => {
    if (!root) return;
    setLiveIngest((currentEnabled) => {
      const next = !currentEnabled;
      setLiveIngestPaused(false);
      setLiveIngestNewCount(0);
      if (next) {
        const latest = pickLatestIngestedPhoto(photosRef.current, [], new Set());
        if (latest) {
          liveIngestLatestPathRef.current = latest.relativePath;
          const idx = findLibraryItemIndexForPath(libraryItems, latest.relativePath);
          if (idx >= 0) {
            followActiveRef.current = true;
            setActive(idx);
            setSelection(libraryItems[idx].photos.map((photo) => photo.relativePath));
          } else {
            preferredActivePathRef.current = latest.relativePath;
          }
        }
        notify("已開啟棚拍即時追隨：新寫入完成的照片將自動顯示並同步第二螢幕");
      } else {
        notify("已停止棚拍即時追隨");
      }
      return next;
    });
  }, [libraryItems, notify, root]);

  const resumeLiveIngest = useCallback(() => {
    setLiveIngestPaused(false);
    setLiveIngestNewCount(0);
    const targetPath =
      liveIngestLatestPathRef.current ??
      pickLatestIngestedPhoto(photosRef.current, [], new Set())?.relativePath ??
      null;
    if (!targetPath) return;
    const idx = findLibraryItemIndexForPath(libraryItems, targetPath);
    if (idx >= 0) {
      followActiveRef.current = true;
      setActive(idx);
      setSelection(libraryItems[idx].photos.map((photo) => photo.relativePath));
      setSelectionAnchor(idx);
      resetLoupe();
    } else {
      preferredActivePathRef.current = targetPath;
    }
  }, [libraryItems, resetLoupe]);

  useEffect(() => {
    if (!root) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<LibraryChange>("cadris://library-changed", (event) => {
      if (disposed || event.payload.root !== root) return;
      if (liveIngestRef.current) {
        void refreshLiveIngest(event.payload.paths);
      } else {
        setExternalChanges((count) => Math.min(999, count + Math.max(1, event.payload.paths.length)));
      }
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [refreshLiveIngest, root]);

  useEffect(() => {
    if (!root) {
      setThumbnailProgress(null);
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<ThumbnailWarmupProgress>("cadris://thumbnail-progress", (event) => {
      const update = event.payload;
      if (disposed || update.root !== root) return;
      if (update.done) {
        setThumbnailProgress(null);
        if (update.newlyGenerated > 0) {
          void tauriApi.cacheStatus(root).then((next) => {
            if (!disposed) setCacheStatus(next);
          }).catch(() => undefined);
        }
        return;
      }
      setThumbnailProgress(update);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [root]);

  useEffect(() => {
    if (!root || !current || view !== "loupe") {
      setDecisionHistory([]);
      return;
    }
    let cancelled = false;
    void tauriApi.decisionHistory(root, current.relativePath)
      .then((entries) => { if (!cancelled) setDecisionHistory(entries); })
      .catch(() => { if (!cancelled) setDecisionHistory([]); });
    return () => { cancelled = true; };
  }, [root, view, current?.relativePath, current?.decision, current?.rating]);

  const moveToIndex = useCallback((nextIndex: number) => {
    const bounded = Math.max(0, Math.min(libraryItems.length - 1, nextIndex));
    const nextItem = libraryItems[bounded];
    followActiveRef.current = true;
    setActive(bounded);
    if (nextItem) {
      setSelection(nextItem.photos.map((photo) => photo.relativePath));
      setSelectionAnchor(bounded);
      if (
        liveIngestRef.current &&
        liveIngestLatestPathRef.current &&
        !nextItem.photos.some((photo) => photo.relativePath === liveIngestLatestPathRef.current)
      ) {
        setLiveIngestPaused(true);
      }
    }
    resetLoupe();
  }, [libraryItems, resetLoupe]);

  const move = useCallback((by: number) => moveToIndex(active + by), [active, moveToIndex]);

  const moveVertical = useCallback((rowsDelta: number) => {
    const nextIndex = verticalGridTarget(active, rowsDelta, libraryItems.length, gridMode, columnCount, galleryRows);
    moveToIndex(nextIndex);
  }, [active, columnCount, galleryRows, gridMode, libraryItems.length, moveToIndex]);

  const { queueXmp, flushXmp, pendingCount, syncInplaceXmp, lastFailure } = useXmpWrites(root, includeNamedPeopleInXmp, notify, reportDelivery,autoSyncXmp,!scanning);
  const {
    flushNotes, draftCount,
    decision,
    rating,
    applyColorLabel,
    savePhotoNote,
    markBurstBest,
    restoreHistory,
    undo,
    pickComparisonWinner,
    applyAiBatchPlan,
  } = useReviewActions({
    queueXmp,
    root,
    photos,
    updatePhotos: (...changes) => setLibrary((library) => ({
      ...library,
      photos: applyPhotoChanges(library.photos, library.photoIndex, changes),
    })),
    selectedPhotos,
    currentItem,
    current,
    currentBurst,
    comparisonPhotos,
    filter,
    autoAdvance,
    autoSyncXmp,
    showReviewHint,
    dismissReviewHint,
    nativeTagSystem,
    saving,
    setSaving,
    lastAction,
    setUndoStack,
    setBurstBestFrames,
    setDecisionHistory,
    setAiBatchDialogOpen,
    libraryGenerationRef,
    setStatus,
    notify,
    move,
  });

  const {
    copyPicksOpen,
    setCopyPicksOpen,
    openCopyPicks,
    copyingPicks,
    copyPicksProgress,
    copyPicksResult,
    exportLibrary,
    startCopyPicks,
    showFeedback,
    importExternalDecisions,
    chooseExternalEditor,
    revealCurrentPhoto,
    openCurrentInExternalEditor,
  } = useDeliveryTools({
    report: reportDelivery,
    root,
    current,
    externalEditorPath,
    setExternalEditorPath,
    libraryGenerationRef,
    rescanLibrary: scan,
    setStatus,
    notify,
  });

  function toggleComparison(photo = current) {
    if (!photo) return;
    if (comparison.includes(photo.relativePath)) {
      setComparison((items) => items.filter((relativePath) => relativePath !== photo.relativePath));
      if (view === "compare" && comparison.length <= 2) setView("loupe");
      notify("已從比較清單移除");
      return;
    }
    if (comparison.length >= 8) {
      notify("比較最多可放入 8 張照片");
      return;
    }
    setComparison((items) => [...items, photo.relativePath]);
    notify(`已加入比較 · ${comparison.length + 1} / 8`);
  }

  function addBurstToComparison() {
    if (!current) return;
    const burst = burstByPhoto.get(current.relativePath)?.group;
    if (!burst) {
      notify("這張照片不在自動偵測的連拍組中");
      return;
    }
    const ordered = [current, ...burst.photos.filter((photo) => photo.relativePath !== current.relativePath)];
    const available = ordered.filter((photo) => !comparison.includes(photo.relativePath)).slice(0, Math.max(0, 8 - comparison.length));
    if (!available.length) {
      notify("無法加入連拍照片：比較清單已滿，或這組照片都已加入。");
      return;
    }
    setComparison((items) => [...items, ...available.map((photo) => photo.relativePath)]);
    notify(`已加入 ${available.length} 張連拍照片比較`);
  }

  function addSelectionToComparison() {
    const paths = selectedItems
      .map((item) => item.primary.relativePath)
      .filter((path) => !comparison.includes(path))
      .slice(0, Math.max(0, 8 - comparison.length));
    if (!paths.length) {
      notify("無法加入選取照片：比較清單已滿，或選取照片都已加入。");
      return;
    }
    setComparison((items) => [...items, ...paths]);
    notify(`已加入 ${paths.length} 張選取照片比較`);
  }

  function openComparison() {
    if (comparisonPhotos.length < 2) {
      notify("請先將至少 2 張照片加入比較清單。");
      return;
    }
    resetCompare();
    setView("compare");
  }

  function dismissResume(firstUnreviewed: boolean) {
    setResumeMode(null);
    setResumeOffer(null);
    setResumeProblem("");
    setSearch("");
    setActivePersonId(null);
    setSemanticMode(false);
    clearSimilarSearch();
    setAdvancedFilter(emptyAdvancedFilter);
    setFilter(firstUnreviewed ? "unreviewed" : "all");
    setStackMode("none");
    setView("grid");
    setActive(0);
  }

  function restoreWorkspace(mode: "original" | "next") {
    if (!resumeOffer) return;
    const { session } = resumeOffer;
    const saved = readPortableView(session.workspace);
    if (session.workspace && !saved) {
      setResumeProblem("上次的畫面設定無法讀取。");
      return;
    }
    if (saved?.personId != null && !people.some(person => person.id === saved.personId)) {
      setResumeProblem("上次篩選的人物已不存在。");
      return;
    }
    if (saved?.semantic && !semanticModelStatus?.allInstalled) {
      setResumeProblem("這台裝置尚未安裝語意搜尋模型。");
      return;
    }
    clearSimilarSearch();
    if (saved?.similarPath) {
      const source = photos.find(photo => photo.relativePath === saved.similarPath);
      if (!source || semanticIndexedCount < 1) {
        setResumeProblem("找不到相似搜尋的參考照片或索引。");
        return;
      }
      void findSimilarToPhoto(source);
    }
    setAdvancedFilter(saved?.advancedFilter ?? emptyAdvancedFilter);
    setSearch(saved?.search ?? "");
    setSemanticMode(saved?.semantic ?? false);
    setActivePersonId(saved?.personId ?? null);
    setFilter(mode === "next" ? "unreviewed" : session.activeFilter ?? "all");
    setStackMode(saved?.stackMode ?? "none");
    setExpandedBursts(new Set(saved?.expanded));
    if (saved) {
      setSortBy(saved.sortBy);
      setGridSize(saved.gridSize);
      setGridMode(saved.gridMode);
      setBurstGapMs(saved.burstGapMs);
      setVisualSimilarityThreshold(saved.threshold);
      setFilterBarOpen(Boolean(saved.search || activeFilterChips(saved.advancedFilter).length || session.activeFilter !== "all"));
    }
    setResumeMode(mode);
  }

  const expandBurst = useCallback((groupId: string) => {
    setExpandedBursts((currentExpanded) => {
      if (currentExpanded.has(groupId)) return currentExpanded;
      const next = new Set(currentExpanded);
      next.add(groupId);
      return next;
    });
    notify(groupId.startsWith("visual") ? "已展開這組相似場景" : "已展開這組連拍");
  }, [notify]);

  const expandActiveBurst = useCallback(() => {
    if (!currentItem?.stackGroupId) return false;
    expandBurst(currentItem.stackGroupId);
    return true;
  }, [currentItem?.stackGroupId, expandBurst]);

  const handleStackModeChange = useCallback((nextMode: StackMode) => {
    setStackMode(nextMode);
    setExpandedBursts(new Set());
    if (nextMode === "burst") {
      notify("已切換為時間連拍堆疊");
    } else if (nextMode === "visual") {
      notify(
        semanticIndexedCount >= 2
          ? `已切換為視覺相似場景堆疊（相似度 ${Math.round(visualSimilarityThreshold * 100)}%）`
          : "已切換為視覺場景（目前使用本機 pHash 退路，建立 SigLIP 2 索引可使用即時相似度滑桿）",
      );
    } else {
      notify("已展開全部堆疊");
    }
  }, [notify, semanticIndexedCount, visualSimilarityThreshold]);

  const findSimilarCurrent = useCallback(() => {
    if (!current) return;
    setView("grid");
    void findSimilarToPhoto(current);
  }, [current, findSimilarToPhoto]);

  const focusFace = useCallback((index: number, face: FaceFocusMetric) => {
    setActiveFaceIndex(index);
    const hasEye = face.eyeX !== undefined && face.eyeY !== undefined;
    focusLoupePoint(face.eyeX ?? (face.x1 + face.x2) / 2, face.eyeY ?? (face.y1 + face.y2) / 2);
    notify(`人臉 #${index + 1}${hasEye ? " · 對焦眼" : ""} · 清晰度 ${face.sharpnessScore}${face.eyesClosed ? " · 疑似閉眼" : ""}`);
  }, [focusLoupePoint]);

  const cycleFaceFocus = useCallback(() => {
    const faces = current ? assistanceByPath.get(current.relativePath)?.faces ?? [] : [];
    if (!faces.length) {
      notify("此照片尚未偵測到人臉（可先執行 AI 分析）");
      return;
    }
    const nextIndex = activeFaceIndex + 1;
    if (nextIndex >= faces.length) {
      setActiveFaceIndex(-1);
      resetLoupe();
      notify("已恢復全圖顯示");
      return;
    }
    focusFace(nextIndex, faces[nextIndex]);
  }, [activeFaceIndex, assistanceByPath, current, focusFace, notify, resetLoupe]);

  const selectionStateRef = useRef({ libraryItems, selection, selectionAnchor });
  selectionStateRef.current = { libraryItems, selection, selectionAnchor };

  const selectPhoto = useCallback((index: number, event?: ReactMouseEvent<HTMLButtonElement>) => {
    const { libraryItems: items, selection: currentSelection, selectionAnchor: anchor } = selectionStateRef.current;
    const next = selectionForItem(items, index, currentSelection, anchor, event ?? {});
    setSelection(next.selection);
    setSelectionAnchor(next.anchor);
    followActiveRef.current = false;
    setActive(index);
    resetLoupe();
  }, [resetLoupe]);

  const selectAllVisible = useCallback(() => {
    const { libraryItems: items } = selectionStateRef.current;
    if (!items.length) return;
    setSelection(items.flatMap((item) => item.photos.map((photo) => photo.relativePath)));
    setSelectionAnchor(0);
    notify(`已全選 ${items.length} 個項目`);
  }, []);

  const focusPhoto = useCallback((index: number) => {
    followActiveRef.current = false;
    setActive(index);
  }, []);

  const openLoupeView = useCallback(() => setView("loupe"), []);

  function handleGridScroll(event: ReactUIEvent<HTMLElement>) {
    pendingGridScrollTopRef.current = event.currentTarget.scrollTop;
    if (gridScrollFrameRef.current !== null) return;
    gridScrollFrameRef.current = window.requestAnimationFrame(() => {
      gridScrollFrameRef.current = null;
      const next = pendingGridScrollTopRef.current;
      setGridScrollTop((currentTop) => {
        if (gridMode === "photo") {
          return rowAt(galleryRows, Math.max(0, currentTop - GRID_PADDING)) === rowAt(galleryRows, Math.max(0, next - GRID_PADDING)) ? currentTop : next;
        }
        return Math.floor(Math.max(0, currentTop - GRID_PADDING) / rowStride) === Math.floor(Math.max(0, next - GRID_PADDING) / rowStride) ? currentTop : next;
      });
    });
  }

  function openSettings() {
    saveGridPosition();
    setSettings(true);
  }

  function startShortcutEdit(action: ShortcutAction) {
    setEditingShortcut(action);
    const label = shortcutGroups.flatMap((group) => group.actions).find((item) => item.action === action)?.label;
    setShortcutStatus(`正在設定「${label}」：請按下一個單一按鍵。按 Esc 取消。`);
  }

  function restoreShortcuts() {
    resetDefaultShortcuts();
    setEditingShortcut(null);
    setShortcutStatus("已還原 Lightroom CC 預設快捷鍵。");
  }

  function applySmartCollection(value: string) {
    if (value === "unreviewed" || value === "keep" || value === "reject") {
      setFilter(value);
      setAdvancedFilter(emptyAdvancedFilter);
      return;
    }
    setFilter("all");
    setAdvancedFilter({
      ...emptyAdvancedFilter,
      burstOnly: value === "burst",
      pairedOnly: value === "pair",
      minRating: value === "rated" ? "1" : "",
      assistance: value === "ai-best" ? "best" : value === "ai-blink" ? "blink" : value === "assistance" ? "blur" : "all",
    });
  }

  useEffect(() => () => { if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current); }, []);
  useEffect(() => () => { if (gridScrollFrameRef.current !== null) window.cancelAnimationFrame(gridScrollFrameRef.current); }, []);
  useEffect(() => () => { if (ratioFrameRef.current !== null) window.cancelAnimationFrame(ratioFrameRef.current); }, []);

  const scanRef = useRef(scan);
  scanRef.current = scan;

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    try {
      void getCurrentWindow().onDragDropEvent((event) => {
        if (disposed) return;
        if (workspaceRef.current !== "cull") {
          setDragOverLibrary(false);
          return;
        }
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          setDragOverLibrary(true);
          return;
        }
        setDragOverLibrary(false);
        if (payload.type === "drop" && payload.paths.length > 0) {
          const dropped = payload.paths[0];
          void tauriApi.resolveLibraryFolder(dropped)
            .catch(() => dropped)
            .then((folder) => {
              if (!disposed && folder) {
                setSettings(false);
                void scanRef.current(folder);
              }
            });
        }
      }).then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      }).catch(() => undefined);
    } catch {
      /* Non-Tauri browser environments have no native window drag-and-drop events. */
    }
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!root || !photos.length) return;
    rememberRecentLibrary(root, photos.length, reviewed);
  }, [root, photos.length, reviewed, rememberRecentLibrary]);

  useEffect(() => {
    if (!root || !photos.length || !reviewSession || reviewSession.pausedAt || resumeOffer || closing || scanning) return;
    const timer = window.setTimeout(() => void updateSession("save", true), 1200);
    return () => window.clearTimeout(timer);
  }, [root, photos.length, current?.relativePath, filter, reviewed, reviewSession?.id, reviewSession?.pausedAt, updateSession, resumeOffer, closing, scanning]);

  useEffect(() => {
    if (!root || settings || !preloadCount || !libraryItems.length) return;
    const targets = libraryItems.slice(active + 1, active + 1 + preloadCount).map((item) => item.primary);
    const cancels: (() => void)[] = [];
    const timer = window.setTimeout(() => {
      for (const photo of targets) {
        const { profile, cacheOnly, cacheKey, requestKey } = thumbnailCacheKeys(root, photo, "grid", previewProfile, rawCacheOnly);
        cancels.push(
          preloadThumbnail(
            requestKey,
            "grid",
            cacheKey,
            () => tauriApi.thumbnailFor({ root, relativePath: photo.relativePath, variant: "grid", profile, cacheOnly }).then((source) => source ?? ""),
          ),
        );
      }
    }, 120);
    return () => {
      window.clearTimeout(timer);
      cancels.forEach((cancel) => cancel());
    };
  }, [root, settings, libraryItems, active, preloadCount, previewProfile, rawCacheOnly]);

  useEffect(() => {
    if (!root || settings || !preloadCount || view !== "loupe") return;
    const next = libraryItems[active + 1]?.primary;
    if (!next) return;
    let cancel: (() => void) | undefined;
    // Full-resolution RAW/HEIC work cannot be cancelled after IPC dispatch.
    const timer = window.setTimeout(() => {
      const { profile, cacheOnly, cacheKey, requestKey } = thumbnailCacheKeys(root, next, "original", previewProfile, rawCacheOnly);
      cancel = preloadThumbnail(requestKey, "original", cacheKey, () =>
        tauriApi.thumbnailFor({ root, relativePath: next.relativePath, variant: "original", profile, cacheOnly }).then((source) => source ?? ""),
      );
    }, 350);
    return () => {
      window.clearTimeout(timer);
      cancel?.();
    };
  }, [root, settings, preloadCount, view, libraryItems, active, previewProfile, rawCacheOnly]);

  useEffect(() => { setActive(0); setSelection([]); setSelectionAnchor(null); }, [filter, search, sortBy, advancedFilter]);
  useEffect(() => {
    setSelection((items) => {
      const visibleSelection = items.filter((path) => visibleIndexByPath.has(path));
      return visibleSelection.length === items.length ? items : visibleSelection;
    });
  }, [visibleIndexByPath]);
  useEffect(() => {
    const preferredPath = preferredActivePathRef.current;
    if (!preferredPath) return;
    const nextIndex = visibleIndexByPath.get(preferredPath);
    if (nextIndex !== undefined) setActive(nextIndex);
    preferredActivePathRef.current = null;
  }, [visibleIndexByPath]);
  useEffect(() => {
    if (!resumeMode || !resumeOffer) return;
    const saved = readPortableView(resumeOffer.session.workspace);
    const waiting = (search.trim() && (semanticMode ? !semanticMatches || searchingSemantic : !searchResults))
      || (saved?.similarPath && !similarSource) || (stackMode === "visual" && clusteringVisual);
    if (waiting) {
      const timeout = window.setTimeout(() => {
        setResumeProblem("上次的搜尋結果暫時無法載入。");
        setResumeMode(null);
      }, 15000);
      return () => window.clearTimeout(timeout);
    }
    const path = resumeMode === "original" ? resumeOffer.relativePath :
      nextUnreviewed(photos, new Set(filteredLibraryItems.flatMap(item => item.photos.map(p => p.relativePath))),
        resumeOffer.relativePath, sortBy, assistanceByPath)?.relativePath;
    const index = path ? visibleIndexByPath.get(path) : undefined;
    if (index === undefined) {
      const stack = libraryItems.find(item => item.stackMembers?.some(p => p.relativePath === path));
      if (stack?.stackGroupId) {
        setExpandedBursts(previous => new Set(previous).add(stack.stackGroupId!));
        return;
      }
      setResumeMode(null);
      setResumeProblem(resumeMode === "next" ? "上次位置之後沒有符合條件的未審照片。" : "上次的照片已不符合原篩選條件。");
      return;
    }
    setActive(index);
    followActiveRef.current = true;
    setView(saved?.view ?? "grid");
    setResumeMode(null);
    setResumeOffer(null);
    notify("已接續 " + libraryItems[index].primary.name);
  }, [resumeMode, resumeOffer, search, semanticMode, semanticMatches, searchingSemantic, searchResults,
    similarSource, stackMode, clusteringVisual, visibleIndexByPath, libraryItems, photos, sortBy, assistanceByPath, filteredLibraryItems, notify]);

  useEffect(() => { setActive((index) => Math.max(0, Math.min(index, Math.max(libraryItems.length - 1, 0)))); }, [libraryItems.length]);
  useEffect(() => { resetLoupe(); setActiveFaceIndex(-1); }, [current?.relativePath, resetLoupe]);
  useEffect(() => {
    if (
      workspace !== "cull" || settings || view !== "loupe" || analyticsOpen || aiBatchDialogOpen
      || commandPaletteOpen || copyPicksOpen || peopleDialogOpen || iptcDialogOpen || proofingPackOpen
    ) return;
    const frame = window.requestAnimationFrame(() => loupeStageRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [workspace, view, settings, current?.relativePath, loupeStageRef, analyticsOpen, aiBatchDialogOpen, commandPaletteOpen, copyPicksOpen, peopleDialogOpen, iptcDialogOpen, proofingPackOpen]);
  useEffect(() => {
    setComparison((items) => {
      const next = items.filter((relativePath) => photoIndex.has(relativePath));
      return next.length === items.length ? items : next;
    });
  }, [photoIndex]);
  useEffect(() => {
    const viewport = gridViewportRef.current;
    if (!viewport) return;
    viewport.scrollTop = 0;
    setGridScrollTop(0);
  }, [filter, search, sortBy, advancedFilter, gridSize, gridMode]);
  useEffect(() => {
    const viewport = gridViewportRef.current;
    if (!followActiveRef.current || !viewport || view !== "grid" || !libraryItems.length) return;
    if (gridMode === "photo") {
      const row = galleryRows[activeGalleryRow];
      if (!row) { followActiveRef.current = false; return; }
      const bottom = row.top + row.height;
      if (row.top < viewport.scrollTop) viewport.scrollTop = Math.max(0, row.top - GRID_PADDING);
      if (bottom > viewport.scrollTop + viewport.clientHeight) viewport.scrollTop = bottom - viewport.clientHeight + GRID_PADDING;
      followActiveRef.current = false;
      return;
    }
    const row = Math.floor(active / columnCount);
    const top = row * rowStride + GRID_PADDING;
    const bottom = top + cardHeight;
    if (top < viewport.scrollTop) viewport.scrollTop = Math.max(0, top - GRID_PADDING);
    if (bottom > viewport.scrollTop + viewport.clientHeight) viewport.scrollTop = bottom - viewport.clientHeight + GRID_PADDING;
    followActiveRef.current = false;
  }, [active, activeGalleryRow, cardHeight, columnCount, galleryRows, gridMode, libraryItems.length, rowStride, view]);

  useEffect(() => {
    if (!autoAnalyzeOnOpen || !root || scanning || !photos.length || analyzingAi) return;
    if (!aiModelStatus?.allInstalled && !semanticModelStatus?.allInstalled) return;
    if (autoAnalyzedRootsRef.current.has(root)) return;
    autoAnalyzedRootsRef.current.add(root);
    const timer = window.setTimeout(() => {
      void runAssistance();
    }, 600);
    return () => window.clearTimeout(timer);
  }, [autoAnalyzeOnOpen, root, scanning, photos.length, analyzingAi, aiModelStatus?.allInstalled, semanticModelStatus?.allInstalled, runAssistance]);

  useEffect(() => {
    if (workspace !== "cull" || !similarSource) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || settings || commandPaletteOpen || aiBatchDialogOpen || copyPicksOpen || analyticsOpen || showAdvancedFilters) return;
      if (selection.length > 0) return;
      clearSimilarSearch();
      notify("已退出找相似照片檢視");
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [workspace, similarSource, settings, commandPaletteOpen, aiBatchDialogOpen, copyPicksOpen, analyticsOpen, showAdvancedFilters, selection.length, clearSimilarSearch, notify]);

  const toggleSemanticMode = useCallback(() => {
    if (!semanticModelStatus?.allInstalled) {
      openSettings();
      notify("請先於「設定 → 離線語意搜尋」下載選配 SigLIP 2 模型");
      return;
    }
    if (!semanticMode && semanticIndexedCount === 0 && photos.length > 0) {
      notify("尚未建立 SigLIP 2 圖庫語意索引，請先點擊設定頁「建立圖庫語意索引」");
    }
    if (!semanticMode) setFilterBarOpen(true);
    setSemanticMode((on) => !on);
  }, [semanticModelStatus?.allInstalled, semanticMode, semanticIndexedCount, photos.length, openSettings, notify, setSemanticMode]);

  const buildSecondaryPayload = useCallback(
    async (photo: Photo | undefined, signal?: AbortSignal) => {
      let previewUrl: string | null = null;
      let previewError: string | null = null;
      if (root && photo) {
        const { profile, cacheOnly, cacheKey, requestKey } = thumbnailCacheKeys(root, photo, "original", previewProfile, rawCacheOnly);
        previewUrl = readThumbnailSource("original", cacheKey) ?? null;
        if (!previewUrl) {
          const request = acquireThumbnail(requestKey, "original", () =>
            tauriApi.thumbnailFor({ root, relativePath: photo.relativePath, variant: "original", profile, cacheOnly }).then((source) => source ?? ""),
          );
          signal?.addEventListener("abort", request.release);
          try {
            const source = await request.promise;
            rememberThumbnailSource("original", cacheKey, source, request.generation);
            previewUrl = source || null;
            previewError = request.failure ?? null;
          } finally {
            signal?.removeEventListener("abort", request.release);
            request.release();
          }
        }
      }
      return {
        theme,
        root: root || null,
        relativePath: photo?.relativePath ?? null,
        name: photo?.name ?? null,
        previewUrl,
        previewError,
        cacheOnly: rawCacheOnly,
        decision: photo?.decision ?? ("unreviewed" as Decision),
        rating: photo?.rating ?? 0,
        colorLabel: photo?.colorLabel ?? ("none" as const),
        note: photo?.note ?? "",
        camera: photo?.camera ?? null,
        lens: photo?.lens ?? null,
        exposure: photo?.exposure ?? null,
        colorSpace: photo?.colorSpace ?? null,
        capturedAt: photo?.capturedAt ?? null,
        dimensions: photo?.dimensions ?? null,
        zoomMode: "fit" as const,
      };
    },
    [root, previewProfile, rawCacheOnly, theme],
  );

  const toggleSecondaryDisplay = useCallback(async () => {
    try {
      if (secondaryOpen) {
        await tauriApi.closeSecondaryDisplay();
        setSecondaryOpen(false);
        notify("已關閉雙螢幕審片預覽視窗");
      } else {
        const initial = await buildSecondaryPayload(current);
        await tauriApi.openSecondaryDisplay(initial);
        setSecondaryOpen(true);
        notify("已開啟雙螢幕審片預覽視窗");
      }
    } catch (error) {
      notify(String(error));
    }
  }, [secondaryOpen, buildSecondaryPayload, current, notify]);

  useEffect(() => {
    if (!secondaryOpen) return;
    const controller = new AbortController();
    const { signal } = controller;
    const timer = window.setTimeout(() => {
      void buildSecondaryPayload(current, signal)
        .then(async (payload) => {
          if (signal.aborted) return;
          const stillOpen = await tauriApi.syncSecondaryDisplay(payload);
          if (!signal.aborted && !stillOpen) setSecondaryOpen(false);
        })
        .catch(() => {});
    }, 60);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [secondaryOpen, current, buildSecondaryPayload]);

  // StrictMode replays effects. Reuse one request for this main-window lifetime.
  const startupRequest = useRef<Promise<AppUpdateInfo> | null>(null);
  useEffect(() => {
    let current = true;
    setCheckingUpdate(true);
    startupRequest.current ??= tauriApi.checkAppUpdate();
    void startupRequest.current.then(info => {
      if (!current || !info) return;
      setUpdateInfo(info);
      if (info.hasUpdate && info.latestVersion) setUpdateReminder(true);
    }).catch(() => {
      // Offline startup is normal. Only report errors from explicit checks.
    }).finally(() => { if (current) setCheckingUpdate(false); });
    return () => { current = false; };
  }, []);

  const checkForUpdates = useCallback(async () => {
    if (checkingUpdate) return;
    setUpdateReminder(false);
    setCheckingUpdate(true);
    setUpdateError(null);
    try {
      const info = await tauriApi.checkAppUpdate();
      setUpdateInfo(info);
      notify(info.message);
    } catch (error) {
      const message = String(error);
      setUpdateError(message);
      notify(message);
    } finally {
      setCheckingUpdate(false);
    }
  }, [checkingUpdate, notify]);

  async function installSignedUpdate() {
    if (installingUpdate || closingRef.current) return;
    if (backupBusy || saving || scanning || copyingPicks || analyzingAi || indexingSemantic || clusteringPeople || clientMode || proofingPackOpen || reviewSyncOpen || deliveryReport) {
      setUpdateError("還有工作進行中，請等候完成或取消後再安裝。");
      return;
    }
    setInstallingUpdate(true);
    setUpdateError(null);
    try {
      if (root && !await closeForHandoff(false)) throw Error("無法安全關閉圖庫，已取消更新。");
      const msg = await tauriApi.installAppUpdate();
      setUpdateReminder(false);
      notify(msg);
    } catch (error) {
      const message = String(error);
      setUpdateError(message);
      notify(message);
    } finally {
      setInstallingUpdate(false);
    }
  }

  const openReleasePage = useCallback(
    async (url: string) => {
      try {
        await tauriApi.openReleaseUrl(url);
      } catch (error) {
        notify(String(error));
      }
    },
    [notify],
  );

  const exportAnalyticsReport = useCallback(
    async (format: "md" | "json", content: string) => {
      const folderName = root
        ? root.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || "cadris"
        : "cadris";
      try {
        const destination = await save({
          defaultPath: `${folderName}-report.${format}`,
          filters: [
            {
              name: format === "md" ? "Markdown 報告" : "JSON 統計資料",
              extensions: [format],
            },
          ],
          title: "匯出審片統計與交片報告",
        });
        if (!destination) return;
        await tauriApi.exportReportFile(destination, content);
        notify(`已匯出審片報告（.${format}）`);
      } catch (error) {
        notify(`無法匯出報告：${String(error)}`);
      }
    },
    [root, notify],
  );

  const switchWorkspace = useCallback(
    (next: Workspace, announce = false) => {
      const changed = workspaceRef.current !== next;
      setSettings(false);
      setCommandPaletteOpen(false);
      if (changed && next !== "cull") saveGridPosition();
      if (next !== "cull") {
        setShowAdvancedFilters(false);
        setAiBatchDialogOpen(false);
        setCopyPicksOpen(false);
        setAnalyticsOpen(false);
        setPeopleDialogOpen(false);
        setIptcDialogOpen(false);
        setProofingPackOpen(false);
      }
      setWorkspace(next);
      if (announce && changed) {
        notify(next === "ingest" ? "已切換至「備份」工作區" : "已切換至「選片」工作區");
      }
    },
    [notify, setCopyPicksOpen, saveGridPosition],
  );

  const ingest = useIngest({
    active: workspace === "ingest",
    notify,
    onEnterCullWorkspace: () => switchWorkspace("cull"),
    onOpenLibraryFolder: async (folder) => {
      setSettings(false);
      await scan(folder);
    },
  });

  const dialogOpen = Boolean(clientMode || deliveryReport) || reviewSyncOpen || handoffOpen || closing || ingest.panel !== null || aiBatchDialogOpen || copyPicksOpen || analyticsOpen ||
    peopleDialogOpen || iptcDialogOpen || proofingPackOpen;
  const backupBusy = ingest.running || ingest.checkingEject || ingest.checkingRecovery || ingest.creatingFolder;
  const windowCloseRef = useRef<() => Promise<boolean>>(async () => true);
  windowCloseRef.current = async () => {
    if (deliveryReport || clientMode || proofingPackOpen || installingUpdate || reviewSyncOpen || closingRef.current || saving || scanning || backupBusy || copyingPicks) {
      notify("仍有工作進行中，請等候完成或取消後再關閉。");
      return false;
    }
    if (!root) return true;
    return closeForHandoff(false);
  };
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    try {
      void getCurrentWindow().onCloseRequested(async event => {
        if (disposed || !await windowCloseRef.current()) event.preventDefault();
      }).then(stop => {
        if (disposed) stop();
        else unlisten = stop;
      }).catch(() => {});
    } catch { /* Browser previews do not have a Tauri window. */ }
    return () => { disposed = true; unlisten?.(); };
  }, []);

  const showUpdate = updateReminder && updateInfo?.hasUpdate && !settings && !commandPaletteOpen &&
    !dialogOpen && !backupBusy && !scanning && !saving && !analyzingAi && !indexingSemantic && !clusteringPeople;
  const ingestProgressPercent = useMemo(() => {
    if (!ingest.running || !ingest.progress || ingest.progress.totalBytes <= 0) return null;
    return Math.min(100, Math.round((ingest.progress.copiedBytes / ingest.progress.totalBytes) * 100));
  }, [ingest.progress, ingest.running]);

  const explorer = /^Win/i.test(navigator.platform);
  const reviewSync = explorer || isMacPlatform() ? {
    id: "action:sync-reviewed",
    group: "交付",
    label: explorer ? "同步已審項目到檔案總管…" : "同步已審項目到 Finder…",
    keywords: "Finder Windows Explorer 檔案總管 同步 已審 保留 淘汰 星等 色標 捷徑",
    disabled: !root || scanning || saving || closing || backupBusy || copyingPicks ||
      (reviewed === 0 && !(explorer ? syncStatus?.hasShortcuts : syncStatus?.hasFinderTags || syncStatus?.pending)),
    onSelect: () => setReviewSyncOpen(true),
  } : undefined;
  const commandPaletteItems = useCommandPaletteItems({
    deliveryActions: [
      { id: "action:client-compare", label: "比對與採用客戶回覆…", group: "交付", disabled: !root || scanning || saving || copyingPicks,
        onSelect: () => {
          const generation = libraryGenerationRef.current;
          void flushNotes().then(() => {
            if (generation === libraryGenerationRef.current && !closingRef.current) setClientMode("compare");
          }).catch(() => notify("備註尚未儲存，請完成後再比對。"));
        } },
      { id: "action:delivery-history", label: "交付紀錄與續傳…", group: "交付", disabled: !root || scanning || saving || copyingPicks,
        onSelect: () => setClientMode("history") },
      { id: "action:client-import", label: "匯入客戶回覆（JSON）…", group: "交付", disabled: !root || scanning || saving, onSelect: () => void importExternalDecisions("json") },
      { id: "action:client-replies", label: "查看已保存的客戶回覆…", group: "交付", disabled: !root || scanning, onSelect: () => void showFeedback() },
      ...(lastFailure ? [{ id: "action:xmp-errors", label: "查看 XMP 失敗清單…", group: "交付", onSelect: () => reportDelivery(lastFailure) }] : []),
    ],
    reviewSync,
    workspace,
    onSwitchWorkspace: (next) => switchWorkspace(next, true),
    root,
    scanning,
    photosCount: photos.length,
    current,
    comparisonCount: comparisonPhotos.length,
    burstGroupCount: burstGroups.length,
    visualGroupCount: visualGroups.length,
    stackMode,
    filmstripOpen,
    analyzingAi,
    aiAnalyzedCount: assistanceByPath.size,
    aiBestCount: aiBestPhotos.length,
    showClipping,
    showFocusPeaking,
    settings,
    shortcuts,
    stats,
    theme,
    recentLibraries,
    setSettings,
    setView,
    setFilter,
    setAdvancedFilter,
    setShowClipping,
    setShowFocusPeaking,
    setAiBatchDialogOpen,
    setTheme,
    openSettings,
    closeSettings,
    choose,
    scan,
    openComparison,
    setStackMode: handleStackModeChange,
    toggleFilmstrip,
    runAssistance,
    addAiBestToComparison,
    saveSnapshot,
    openCopyPicks,
    syncInplaceXmp: () => syncInplaceXmp(),
    revealCurrentPhoto,
    openCurrentInExternalEditor,
    exportLibrary,
    applySmartCollection,
    notify,
    openAnalyticsReport: () => setAnalyticsOpen(true),
    showAfOverlay,
    setShowAfOverlay,
    openPeopleDialog: () => setPeopleDialogOpen(true),
    peopleCount: people.length,
    openIptcDialog: () => setIptcDialogOpen(true),
    openProofingPack: () => setProofingPackOpen(true),
    ingestRunning: ingest.running,
    liveIngest,
    toggleLiveIngest,
    secondaryOpen,
    toggleSecondaryDisplay: () => void toggleSecondaryDisplay(),
    semanticMode,
    semanticReady: Boolean(semanticModelStatus?.allInstalled),
    semanticIndexedCount,
    toggleSemanticMode,
    indexSemanticLibrary,
    findSimilarCurrent,
    checkForUpdates,
  });

  const savePhotoKeywords = useCallback(
    async (relativePath: string, keywords: string[]) => {
      if (!root) return;
      try {
        await tauriApi.saveKeywordsBatch(root, [relativePath], keywords, "replace");
        setLibrary((library) => ({
          ...library,
          photos: library.photos.map((photo) =>
            photo.relativePath === relativePath ? { ...photo, keywords } : photo,
          ),
        }));
      } catch (error) {
        notify(`儲存關鍵字失敗：${String(error)}`);
      }
    },
    [notify, root],
  );

  const applyIptcBatch = useCallback(
    async (params: {
      relativePaths: string[];
      iptc: PhotoIptc;
      keywords: string[];
      keywordMode: "add" | "replace" | "keep";
      includeNamedPeople: boolean;
    }) => {
      if (!root || params.relativePaths.length === 0) return;
      try {
        await tauriApi.saveIptcBatch({
          root,
          relativePaths: params.relativePaths,
          iptc: params.iptc,
          keywords: params.keywordMode === "keep" ? null : params.keywords,
          keywordMode: params.keywordMode,
          includeNamedPeople: params.includeNamedPeople,
        });
        const pathSet = new Set(params.relativePaths);
        setLibrary((library) => ({
          ...library,
          photos: library.photos.map((photo) => {
            if (!pathSet.has(photo.relativePath)) return photo;
            const mergedIptc: PhotoIptc = {
              creator: params.iptc.creator ?? photo.iptc?.creator,
              copyright: params.iptc.copyright ?? photo.iptc?.copyright,
              city: params.iptc.city ?? photo.iptc?.city,
              country: params.iptc.country ?? photo.iptc?.country,
            };
            let nextKeywords = photo.keywords ?? [];
            if (params.keywordMode === "replace") {
              nextKeywords = [...params.keywords];
            } else if (params.keywordMode === "add") {
              nextKeywords = [...nextKeywords];
              for (const kw of params.keywords) {
                if (!nextKeywords.some((e) => e.toLowerCase() === kw.toLowerCase())) {
                  nextKeywords.push(kw);
                }
              }
            }
            return { ...photo, keywords: nextKeywords, iptc: mergedIptc };
          }),
        }));
        notify(`已套用 IPTC 編目資料至 ${params.relativePaths.length} 張照片`);
      } catch (error) {
        notify(`套用 IPTC 失敗：${String(error)}`);
      }
    },
    [notify, root],
  );

  const applyAutoTags = useCallback(
    async (suggestions: SemanticTagSuggestion[]) => {
      if (!root || suggestions.length === 0) return;
      try {
        await Promise.all(
          suggestions.map((entry) => tauriApi.saveKeywordsBatch(root, [entry.relativePath], entry.tags, "add")),
        );
        const byPath = new Map(suggestions.map((s) => [s.relativePath, s.tags]));
        setLibrary((library) => ({
          ...library,
          photos: library.photos.map((photo) => {
            const added = byPath.get(photo.relativePath);
            if (!added) return photo;
            const merged = [...(photo.keywords ?? [])];
            for (const tag of added) {
              if (!merged.some((e) => e.toLowerCase() === tag.toLowerCase())) merged.push(tag);
            }
            return { ...photo, keywords: merged };
          }),
        }));
        notify(`已為 ${suggestions.length} 張照片附加 SigLIP 2 自動標籤`);
      } catch (error) {
        notify(`寫入自動標籤失敗：${String(error)}`);
      }
    },
    [notify, root],
  );

  const handleHardwareAction = useCallback(
    (action: HardwareAction) => {
      switch (action) {
        case "keep": void decision("keep", true); break;
        case "reject": void decision("reject", true); break;
        case "unreviewed": void decision("unreviewed", true); break;
        case "rating-0": void rating(0, true); break;
        case "rating-1": void rating(1, true); break;
        case "rating-2": void rating(2, true); break;
        case "rating-3": void rating(3, true); break;
        case "rating-4": void rating(4, true); break;
        case "rating-5": void rating(5, true); break;
        case "color-red": void applyColorLabel("red"); break;
        case "color-yellow": void applyColorLabel("yellow"); break;
        case "color-blue": void applyColorLabel("blue"); break;
        case "color-purple": void applyColorLabel("purple"); break;
        case "previous": move(-1); break;
        case "next": move(1); break;
        case "toggle-view":
          if (view === "grid" && current) setView("loupe");
          else if (view === "loupe") toggleLoupeDetail();
          else if (view === "compare") { setCompareZoom((z) => !z); setComparePan({ x: 0, y: 0 }); }
          break;
        case "cycle-face-focus":
          if (view === "loupe") cycleFaceFocus();
          break;
        case "toggle-af-overlay":
          if (view === "loupe") setShowAfOverlay((on) => !on);
          break;
        case "compare-toggle": toggleComparison(); break;
        case "undo": void undo(); break;
      }
    },
    [applyColorLabel, current, cycleFaceFocus, decision, move, rating, setComparePan, setCompareZoom, toggleComparison, toggleLoupeDetail, undo, view],
  );

  const {
    connectedGamepads,
    midiPorts,
    connectedMidiPort,
    refreshMidiPorts,
    connectMidiPort,
    disconnectMidiPort,
  } = useHardwareController({
    enabled: hardwareEnabled,
    bindings: hardwareBindings,
    suppressed: workspace !== "cull" || settings || commandPaletteOpen || dialogOpen || Boolean(showUpdate),
    onAction: handleHardwareAction,
    onAnalogPan: (dx, dy) => {
      if (view === "loupe" && loupeScale > 1) nudgeLoupePan({ x: dx, y: dy });
      else if (view === "compare" && compareZoom) nudgeComparePan({ x: dx, y: dy });
    },
    recordingAction: recordingHardwareAction,
    onCaptureBinding: (action, inputKey) => {
      setHardwarePreset("custom");
      setHardwareBindings((prev) => {
        const next = { ...prev };
        for (const [existingAction, existingKey] of Object.entries(next)) {
          if (existingKey === inputKey) delete next[existingAction as HardwareAction];
        }
        next[action] = inputKey;
        return next;
      });
      setRecordingHardwareAction(null);
      notify(`已綁定硬體輸入：${inputKey}`);
    },
    showToast: notify,
  });

  const handleSelectHardwarePreset = useCallback(
    (preset: HardwarePresetId) => {
      setHardwarePreset(preset);
      if (preset !== "custom") {
        setHardwareBindings({ ...HARDWARE_PRESETS[preset] });
      }
    },
    [setHardwareBindings, setHardwarePreset],
  );

  usePhotoKeyboard({
    workspace,
    onSwitchWorkspace: (next) => switchWorkspace(next, true),
    editingShortcut,
    setEditingShortcut,
    shortcuts,
    setShortcuts,
    setShortcutStatus,
    settings,
    onCloseSettings: closeSettings,
    commandPaletteOpen,
    modalOpen: dialogOpen || Boolean(showUpdate),
    onToggleCommandPalette: () => setCommandPaletteOpen((openState) => !openState),
    onToggleFilmstrip: toggleFilmstrip,
    onToggleClipping: () => setShowClipping((on) => {
      notify(on ? "已關閉過曝／死黑警示" : "已開啟過曝／死黑警示");
      return !on;
    }),
    onToggleFocusPeaking: () => setShowFocusPeaking((on) => {
      notify(on ? "已關閉對焦峰值" : "已開啟對焦峰值");
      return !on;
    }),
    onToggleAfOverlay: () => setShowAfOverlay((on) => {
      notify(on ? "已關閉相機 AF 對焦點疊層" : "已開啟相機 AF 對焦點疊層");
      return !on;
    }),
    onCycleFaceFocus: cycleFaceFocus,
    onExpandActiveBurst: expandActiveBurst,
    selection,
    setSelection,
    setSelectionAnchor,
    selectAll: selectAllVisible,
    view,
    setView,
    hasCurrent: Boolean(current),
    resetLoupe,
    toggleLoupeDetail,
    setCompareZoom,
    setComparePan,
    move,
    moveVertical,
    toggleComparison: () => toggleComparison(),
    decision,
    rating,
    colorLabel: applyColorLabel,
    onRevealCurrent: revealCurrentPhoto,
    onOpenExternalEditor: openCurrentInExternalEditor,
    undo,
    gridSize,
    setGridSize,
    notify,
  });

  return (
    <main className="app" data-theme={theme} data-workspace={workspace} data-view={view} data-advanced-filters-open={showAdvancedFilters || undefined} aria-busy={scanning || undefined}>
      <div className="ambient-backdrop" aria-hidden="true" />
      <AppHeader
        workspace={workspace}
        onSelectWorkspace={(next) => switchWorkspace(next)}
        ingestStatus={{
          pendingCount: ingest.pending.length,
          running: ingest.running,
          percent: ingestProgressPercent,
          detectedCards: ingest.volumes.length,
          loadingVolumes: ingest.loadingVolumes,
          onRefreshVolumes: () => void ingest.refreshVolumes(),
        }}
        root={root}
        scanning={scanning}
        activity={
          <BackgroundActivity
            root={root}
            scan={scanProgress}
            thumbnails={thumbnailProgress}
            analysis={aiAnalysisProgress}
            index={semanticIndexProgress}
            aiDownload={aiDownloadProgress}
            semanticDownload={semanticDownloadProgress}
            ingest={ingest.progress}
            onOpenIngest={() => switchWorkspace("ingest")}
          />
        }
        externalChanges={externalChanges}
        commands={commandPaletteItems}
        progress={workspace === "cull" && !settings && photos.length > 0 ? { reviewed, total: stats.all } : undefined}
        filterBar={workspace === "cull" && !settings && photos.length > 0 ? {
          open: filterBarOpen,
          activeCount: filterBarActiveCount,
          onToggle: () => {
            setFilterBarOpen((openState) => {
              if (openState) setShowAdvancedFilters(false);
              return !openState;
            });
          },
        } : undefined}
        onChooseFolder={() => void choose()}
        onRefreshLibrary={() => void scan(root)}
        onHandoff={() => {
          setHandoffError(""); setHandoffInfo(undefined);setBranch("");setReopening(false);setHandoffOpen(true);
          void tauriApi.handoffStatus(root).then(setHandoffInfo).catch(e=>setHandoffError(String(e)));
        }}
        handoffDisabled={saving || scanning || closing || backupBusy || copyingPicks || analyzingAi || indexingSemantic || clusteringPeople}
        onOpenCommandPalette={() => setCommandPaletteOpen(true)}
        onOpenSettings={settings ? closeSettings : openSettings}
      />

      <div id="workspace-panel" role="tabpanel" aria-labelledby={"workspace-" + workspace} style={{ display: "contents" }}>
      {workspace === "cull" && !settings && photos.length > 0 && (
        <>
          {filterBarOpen && (
            <LibraryToolbar
              filterCount={advancedFilterCount}
              filter={filter}
              stats={stats}
              showAdvancedFilters={showAdvancedFilters}
              advancedFilters={
                <AdvancedFilters
                  value={advancedFilter}
                  photos={photos}
                  onChange={setAdvancedFilter}
                  onReset={() => setAdvancedFilter(emptyAdvancedFilter)}
                  onClose={() => setShowAdvancedFilters(false)}
                  onSmartCollection={applySmartCollection}
                />
              }
              burstGroupCount={burstGroups.length}
              visualGroupCount={visualGroups.length}
              stackMode={stackMode}
              visualSimilarityThreshold={visualSimilarityThreshold}
              visualClustering={clusteringVisual}
              visualUsedFallback={visualUsedFallback && semanticIndexedCount < 2}
              search={search}
              semanticMode={semanticMode}
              semanticReady={Boolean(semanticModelStatus?.allInstalled)}
              searchingSemantic={searchingSemantic}
              liveIngest={liveIngest}
              liveIngestPaused={liveIngestPaused}
              liveIngestNewCount={liveIngestNewCount}
              sortBy={sortBy}
              onFilterChange={setFilter}
              onToggleAdvancedFilters={() => setShowAdvancedFilters((shown) => !shown)}
              onCloseAdvancedFilters={() => setShowAdvancedFilters(false)}
              onStackModeChange={handleStackModeChange}
              onVisualSimilarityThresholdChange={setVisualSimilarityThreshold}
              onSearchChange={setSearch}
              onToggleSemanticMode={toggleSemanticMode}
              onToggleLiveIngest={toggleLiveIngest}
              onResumeLiveIngest={resumeLiveIngest}
              onSortChange={setSortBy}
            />
          )}

          {liveIngest && !filterBarOpen && (
            <section className="similar-filter-banner" role="status" aria-live="polite">
              <span>
                <strong>棚拍即時追隨中</strong> · {liveIngestPaused ? "已暫停自動跳轉（手動檢視舊照）" : "新拍入照片將自動跳至最新並同步第二螢幕"}
              </span>
              <div>
                {liveIngestPaused && (
                  <button type="button" onClick={resumeLiveIngest}>
                    {liveIngestNewCount > 0 ? `新進 ${liveIngestNewCount} 張 · 回到最新` : "回到最新"}
                  </button>
                )}
                <button type="button" onClick={toggleLiveIngest}>停止追隨</button>
              </div>
            </section>
          )}

          {activePerson && (
            <section className="similar-filter-banner" role="status" aria-live="polite">
              <span>
                <strong>人物篩選</strong> · {activePerson.isVip ? "★ VIP " : ""}{activePerson.name}（{activePerson.photoCount} 張照片）
              </span>
              <div>
                <button type="button" onClick={() => setPeopleDialogOpen(true)}>管理人物</button>
                <button type="button" onClick={() => setActivePersonId(null)}>返回全部照片</button>
              </div>
            </section>
          )}

          {similarSource && (
            <section className="similar-filter-banner" role="status" aria-live="polite">
              <span>
                <strong>找相似照片</strong> · 以「{similarSource.name}」排序，找到 {Math.max(0, (similarMatches?.length ?? 1) - 1)} 張相似畫面
              </span>
              <button type="button" onClick={clearSimilarSearch}>返回全部照片</button>
            </section>
          )}

          {stackMode === "visual" && visualUsedFallback && semanticIndexedCount < 2 && (
            <section className="visual-fallback-banner" role="status" aria-live="polite">
              <span>
                <strong>視覺相似場景（pHash 退路）</strong> · 建立 SigLIP 2 語意索引即可使用即時相似度滑桿（75%–95%）精細分群
              </span>
              {semanticModelStatus?.allInstalled ? (
                <button type="button" disabled={indexingSemantic} onClick={() => void indexSemanticLibrary()}>
                  {indexingSemantic ? "建立索引中…" : "建立 SigLIP 2 索引"}
                </button>
              ) : (
                <button type="button" onClick={openSettings}>前往下載 SigLIP 2</button>
              )}
            </section>
          )}

          {resumeOffer && (
            <ResumeSessionBanner
              photoName={resumeOffer.photoName}
              session={resumeOffer.session}
              resultCount={filteredLibraryItems.reduce((n, item) => n + item.photos.length, 0)}
              reviewedCount={reviewed}
              totalCount={photos.length}
              problem={resumeProblem}
              missing={resumeOffer.missing}
              onResume={() => restoreWorkspace("original")}
              onNext={() => restoreWorkspace("next")}
              onFirst={() => dismissResume(true)}
              onDismiss={() => dismissResume(false)}
            />
          )}

          {reviewed === stats.all && !reviewCompleteDismissed && (
            <ReviewCompleteBanner
              totalCount={stats.all}
              onInspectKeep={() => { setFilter("keep"); setView("grid"); }}
              onCompareCandidates={() => {
                setFilter("keep");
                if (comparisonPhotos.length >= 2) openComparison();
                else notify("先將保留候選加入比較");
              }}
              onOpenCopyPicks={openCopyPicks}
              onOpenExportSettings={openSettings}
              onDismiss={() => setReviewCompleteDismissed(true)}
            />
          )}
        </>
      )}

      {settings ? (
        <Suspense fallback={<div className="suspense-loading" role="status" aria-live="polite">正在載入設定…</div>}>
          <SettingsPage
            root={root}
            theme={theme}
            setTheme={setTheme}
            gridSize={gridSize}
            setGridSize={setGridSize}
            autoAdvance={autoAdvance}
            setAutoAdvance={setAutoAdvance}
            shortcuts={shortcuts}
            editingShortcut={editingShortcut}
            shortcutStatus={shortcutStatus}
            onClose={closeSettings}
            onStartShortcutEdit={startShortcutEdit}
            onRestoreShortcuts={restoreShortcuts}
            burstGapMs={burstGapMs}
            setBurstGapMs={setBurstGapMs}
            previewProfile={previewProfile}
            setPreviewProfile={setPreviewProfile}
            preloadCount={preloadCount}
            setPreloadCount={setPreloadCount}
            rawCacheOnly={rawCacheOnly}
            setRawCacheOnly={setRawCacheOnly}
            cacheStatus={cacheStatus}
            syncStatus={syncStatus}
            migrationConflicts={migrationConflicts}
            reviewSession={reviewSession}
            reviewSnapshots={reviewSnapshots}
            onUpdateCacheLimit={(limit) => void updateCacheLimit(limit)}
            onClearDerivedCache={() => void clearDerivedCache()}
            onRetrySync={(repair) => void retrySync(repair)}
            onResolveMigration={(oldPath, action, targetPath) => void resolveMigration(oldPath, action, targetPath)}
            onUpdateSession={(mode) => void updateSession(mode)}
            onSnapshot={() => void saveSnapshot()}
            onMergeSnapshot={(id) => void mergeSnapshot(id)}
            aiTier={aiTier}
            onChangeAiTier={setAiTier}
            autoAnalyzeOnOpen={autoAnalyzeOnOpen}
            setAutoAnalyzeOnOpen={setAutoAnalyzeOnOpen}
            aiModelStatus={aiModelStatus}
            aiDownloadProgress={aiDownloadProgress}
            downloadingAiModels={downloadingAiModels}
            aiDownloadError={aiDownloadError}
            analyzingAi={analyzingAi}
            onDownloadAiModels={() => void downloadAiModels()}
            onDeleteAiModels={() => void deleteAiModels()}
            onRunAssistance={() => void runAssistance()}
            autoSyncXmp={autoSyncXmp}
            setAutoSyncXmp={setAutoSyncXmp}
            externalEditorPath={externalEditorPath}
            onChooseExternalEditor={() => void chooseExternalEditor()}
            onClearExternalEditor={() => { setExternalEditorPath(""); notify("已恢復系統預設外部編輯器"); }}
            onOpenCopyPicks={openCopyPicks}
            reviewSync={reviewSync}
            onSyncInplaceXmp={() => void syncInplaceXmp()}
            onImportDecisions={(source) => void importExternalDecisions(source)}
            onExport={(format) => void exportLibrary(format)}
            semanticModelStatus={semanticModelStatus}
            semanticDownloadProgress={semanticDownloadProgress}
            downloadingSemantic={downloadingSemantic}
            semanticError={semanticError}
            semanticIndexProgress={semanticIndexProgress}
            indexingSemantic={indexingSemantic}
            semanticIndexedCount={semanticIndexedCount}
            semanticLegacyCount={semanticLegacyCount}
            totalPhotosCount={photos.length}
            onDownloadSemanticModels={() => void downloadSemanticModels()}
            onDeleteSemanticModels={() => void deleteSemanticModels()}
            onIndexSemanticLibrary={() => void indexSemanticLibrary()}
            faceIdModelStatus={faceIdModelStatus}
            downloadingFaceId={downloadingFaceId}
            faceIdDownloadProgress={faceIdDownloadProgress}
            onDownloadFaceIdModel={() => void downloadFaceIdModel()}
            onDeleteFaceIdModel={() => void deleteFaceIdModel()}
            onOpenPeopleDialog={() => { setSettings(false); setPeopleDialogOpen(true); }}
            hardwareEnabled={hardwareEnabled}
            setHardwareEnabled={setHardwareEnabled}
            hardwarePreset={hardwarePreset}
            onSelectHardwarePreset={handleSelectHardwarePreset}
            hardwareBindings={hardwareBindings}
            onClearHardwareBinding={(action) => {
              setHardwarePreset("custom");
              setHardwareBindings((prev) => {
                const next = { ...prev };
                delete next[action];
                return next;
              });
            }}
            recordingHardwareAction={recordingHardwareAction}
            onStartHardwareRecord={setRecordingHardwareAction}
            connectedGamepads={connectedGamepads}
            midiPorts={midiPorts}
            connectedMidiPort={connectedMidiPort}
            onRefreshMidiPorts={() => void refreshMidiPorts()}
            onConnectMidiPort={(portName) => void connectMidiPort(portName)}
            onDisconnectMidiPort={() => void disconnectMidiPort()}
            updateInfo={updateInfo}
            checkingUpdate={checkingUpdate}
            installingUpdate={installingUpdate}
            updateError={updateError}
            onCheckUpdate={() => void checkForUpdates()}
            onInstallUpdate={backupBusy ? undefined : () => void installSignedUpdate()}
            onOpenReleasePage={(url) => void openReleasePage(url)}
          />
        </Suspense>
      ) : workspace === "ingest" ? (
        <Suspense fallback={<div className="suspense-loading" role="status" aria-live="polite">正在載入記憶卡備份工作區…</div>}>
          <IngestWorkspace model={ingest}
            onSwitchToCull={() => switchWorkspace("cull")}
          />
        </Suspense>
      ) : !photos.length && scanProgress ? (
        <section className="empty scan-empty">
          <h1>{scanProgress.isFirstOpen ? "首次開啟圖庫" : "正在載入圖庫"}</h1>
          <p>{scanProgress.phase}</p>
        </section>
      ) : !photos.length ? (
        <EmptyLibraryState
          root={root}
          scanning={scanning}
          shortcuts={shortcuts}
          recentLibraries={recentLibraries}
          onChooseFolder={() => void choose()}
          onOpenIngest={() => switchWorkspace("ingest")}
          onOpenRecent={(path) => void scan(path)}
          onRemoveRecent={removeRecentLibrary}
        />
      ) : (
        <>
          {view === "grid" && libraryItems.length > 0 ? (
            <GalleryView
              root={root}
              gridMode={gridMode}
              previewProfile={previewProfile}
              rawCacheOnly={rawCacheOnly}
              libraryItems={libraryItems}
              gridViewportRef={gridViewportRef}
              gridBounds={gridBounds}
              rowCount={rowCount}
              cardHeight={cardHeight}
              firstRow={firstRow}
              columnCount={columnCount}
              virtualStart={virtualStart}
              virtualItems={virtualItems}
              galleryHeight={galleryHeight}
              galleryRows={galleryRows}
              firstGalleryRow={firstGalleryRow}
              lastGalleryRow={lastGalleryRow}
              burstByPhoto={burstByPhoto}
              burstBestFrames={burstBestFrames}
              assistanceByPath={assistanceByPath}
              selectedPaths={selectedPaths}
              comparison={comparison}
              active={active}
              onFocusPhoto={focusPhoto}
              onSelectPhoto={selectPhoto}
              onOpenLoupe={openLoupeView}
              onExpandBurst={expandBurst}
              onScroll={handleGridScroll}
              onRememberRatio={rememberRatio}
            />
          ) : view === "loupe" && current ? (
            <>
              <LoupeView
                root={root}
                previewProfile={previewProfile}
                rawCacheOnly={rawCacheOnly}
                current={current}
                currentItem={currentItem}
                currentBurst={currentBurst}
                isBurstBest={Boolean(currentBurst && burstBestFrames.get(currentBurst.group.id) === current.relativePath)}
                assistance={assistanceByPath.get(current.relativePath)}
                history={decisionHistory}
                shortcuts={shortcuts}
                scale={loupeScale}
                pan={loupePan}
                showClipping={showClipping}
                showFocusPeaking={showFocusPeaking}
                showAfOverlay={showAfOverlay}
                activeFaceIndex={activeFaceIndex}
                stageRef={loupeStageRef}
                onStartPan={startLoupePan}
                onMovePan={moveLoupePan}
                onEndPan={endLoupePan}
                onNudgePan={nudgeLoupePan}
                onScale={updateLoupeScale}
                onSetNativeScale={setLoupeNativeScale}
                onReset={() => { resetLoupe(); setActiveFaceIndex(-1); }}
                onMetricsChange={setLoupeMetrics}
                onFocusFace={focusFace}
                onRememberRatio={rememberRatio}
                onAddBurstToComparison={addBurstToComparison}
                onMarkBurstBest={() => void markBurstBest()}
                onRestoreHistory={restoreHistory}
                onColorLabel={(color) => void applyColorLabel(color)}
                onSaveNote={savePhotoNote}
                onSaveKeywords={(relativePath, keywords) => void savePhotoKeywords(relativePath, keywords)}
                codeReplacementTable={codeReplacementTable}
                codeReplacementDelimiter={codeReplacementDelimiter}
                onRevealInFileManager={revealCurrentPhoto}
                onOpenExternalEditor={openCurrentInExternalEditor}
              />
              {filmstripOpen && (
                <LoupeFilmstrip
                  root={root}
                  items={libraryItems}
                  active={active}
                  previewProfile={previewProfile}
                  rawCacheOnly={rawCacheOnly}
                  assistanceByPath={assistanceByPath}
                  onSelect={moveToIndex}
                />
              )}
            </>
          ) : view === "compare" && comparisonPhotos.length >= 2 ? (
            <CompareView
              root={root}
              previewProfile={previewProfile}
              rawCacheOnly={rawCacheOnly}
              photos={comparisonPhotos}
              assistanceByPath={assistanceByPath}
              zoom={compareZoom}
              pan={comparePan}
              onToggleZoom={() => { setCompareZoom((value) => !value); setComparePan({ x: 0, y: 0 }); }}
              onResetPan={() => setComparePan({ x: 0, y: 0 })}
              onSetRegion={(region) => {
                const amount = 180;
                setCompareZoom(true);
                setComparePan(region === "center" ? { x: 0, y: 0 } : { x: region.includes("right") ? -amount : amount, y: region.includes("bottom") ? -amount : amount });
              }}
              onReturnToGrid={() => setView("grid")}
              onRemove={toggleComparison}
              onPickWinner={(photo) => void pickComparisonWinner(photo)}
              onStartPan={startComparePan}
              onMovePan={moveComparePan}
              onEndPan={endComparePan}
              onNudgePan={nudgeComparePan}
            />
          ) : (
            <section className="empty empty-results">
              <h1>{view === "compare" ? "至少加入兩張照片才能比較" : "沒有符合篩選的照片"}</h1>
              <p>{view === "compare" ? `回到圖庫，以 ${shortcutLabel(shortcuts["compare-toggle"])} 將照片放入比較清單。` : "調整篩選條件或搜尋文字，繼續檢視圖庫。"}</p>
              {view === "compare" ? (
                <button type="button" className="primary" onClick={() => setView("grid")}>回到圖庫</button>
              ) : (
                <button type="button" className="primary" onClick={() => {
                  setSearch("");
                  setFilter("all");
                  setAdvancedFilter(emptyAdvancedFilter);
                  setSemanticMode(false);
                  clearSimilarSearch();
                }}>清除搜尋與篩選</button>
              )}
            </section>
          )}

          {showReviewHint && libraryItems.length > 0 && view === "grid" && !showAdvancedFilters && (
            <section className="workflow-hint" aria-label="第一輪篩選提示">
              <span>
                <strong>第一輪篩選</strong>
                <kbd>{shortcutLabel(shortcuts.keep)}</kbd> 保留　<kbd>{shortcutLabel(shortcuts.reject)}</kbd> 淘汰　<kbd>{shortcutLabel(shortcuts.unreviewed)}</kbd> 清除　<kbd>{shortcutLabel(shortcuts["toggle-view"])}</kbd> 單張　<kbd>{shortcutLabel(shortcuts["compare-toggle"])}</kbd> 加入比較
              </span>
              <button type="button" onClick={dismissReviewHint}>知道了</button>
            </section>
          )}

          <BottomDock
            view={view}
            gridMode={gridMode}
            gridSize={gridSize}
            current={current}
            selectedCount={selectedItems.length}
            comparison={comparison}
            saving={saving}
            shortcuts={shortcuts}
            loupe={view === "loupe" && current ? {
              scale: loupeScale,
              fitScale: loupeMetrics?.fit ?? 1,
              nativeScale: loupeMetrics?.nativeScale ?? 1,
              maxScale: loupeMetrics?.maxScale ?? LOUPE_MAX_ACTUAL_SCALE,
              filmstripOpen,
              showClipping,
              showFocusPeaking,
              showAfOverlay,
              hasAfPoints: Boolean(current.afPoints && current.afPoints.length > 0),
              onScale: updateLoupeScale,
              onSetNativeScale: setLoupeNativeScale,
              onReset: () => { resetLoupe(); setActiveFaceIndex(-1); },
              onToggleClipping: () => setShowClipping((on) => !on),
              onToggleFocusPeaking: () => setShowFocusPeaking((on) => !on),
              onToggleAfOverlay: () => setShowAfOverlay((on) => !on),
              onToggleFilmstrip: toggleFilmstrip,
            } : undefined}
            onSetView={setView}
            onSetGridMode={setGridMode}
            onSetGridSize={setGridSize}
            onOpenComparison={openComparison}
            onDecision={(next) => void decision(next)}
            onRating={(next) => void rating(next)}
            onToggleComparison={() => toggleComparison()}
            onAddSelectionToComparison={addSelectionToComparison}
          />
        </>
      )}

      </div>

      {commandPaletteOpen && (
        <Suspense fallback={null}>
          <CommandPalette
            open={commandPaletteOpen}
            commands={commandPaletteItems}
            onClose={() => setCommandPaletteOpen(false)}
          />
        </Suspense>
      )}

      {aiBatchDialogOpen && (
        <Suspense fallback={null}>
          <AiBatchApplyDialog
            open={aiBatchDialogOpen}
            photos={photos}
            assistanceByPath={assistanceByPath}
            similarityGroups={visualGroups.length > 0 ? visualGroups : burstGroups}
            saving={saving}
            onApply={(plan) => void applyAiBatchPlan(plan)}
            onClose={() => setAiBatchDialogOpen(false)}
          />
        </Suspense>
      )}

      {clientMode && root && <Suspense fallback={null}>
        <ClientDelivery root={root} mode={clientMode} photos={photos} onClose={() => setClientMode(null)}
          onChange={changes => {
            const touched = new Set(changes.map(change => change.path));
            setLibrary(library => ({
              ...library,
              photos: applyPhotoChanges(library.photos, library.photoIndex,
                changes.map(({ path, after }) => ({ paths: [path], patch: after }))),
            }));
            setUndoStack(stack => stack.filter(action => !action.photos.some(p => touched.has(p.relativePath))));
            if (autoSyncXmp) queueXmp([...touched]);
            setStatus("已更新 " + changes.length + " 張照片，可在客戶回覆比對復原最近一次採用。");
          }} />
      </Suspense>}
      {copyPicksOpen && (
        <Suspense fallback={null}>
          <CopyPicksDialog
            open={copyPicksOpen}
            photos={photos}
            visiblePhotos={visible}
            onPause={() => void tauriApi.pauseDelivery(root).catch(e => notify(String(e)))}
            copying={copyingPicks}
            progress={copyPicksProgress}
            lastResult={copyPicksResult}
            onStartCopy={(params) => void startCopyPicks(params)}
            onClose={() => setCopyPicksOpen(false)}
          />
        </Suspense>
      )}

      {analyticsOpen && (
        <Suspense fallback={null}>
          <AnalyticsReportDialog
            open={analyticsOpen}
            libraryName={root ? root.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || root : "Cadris"}
            allPhotos={photos}
            visiblePhotos={visible}
            assistanceByPath={assistanceByPath}
            onClose={() => setAnalyticsOpen(false)}
            onExportReport={exportAnalyticsReport}
            onNotify={notify}
          />
        </Suspense>
      )}

      {peopleDialogOpen && (
        <Suspense fallback={null}>
          <PeopleDialog
            open={peopleDialogOpen}
            root={root || null}
            photosByPath={photosByPath}
            profile={previewProfile}
            rawCacheOnly={rawCacheOnly}
            people={people}
            activePersonId={activePersonId}
            clustering={clusteringPeople}
            modelStatus={faceIdModelStatus}
            downloadingModel={downloadingFaceId}
            downloadProgress={faceIdDownloadProgress}
            onDownloadModel={() => void downloadFaceIdModel()}
            onRunCluster={() => void runClusterPeople()}
            onSelectPerson={setActivePersonId}
            onRenamePerson={(id, name) => void renamePerson(id, name)}
            onToggleVip={(id, isVip) => void togglePersonVip(id, isVip)}
            onMergePeople={(targetId, sourceIds) => void mergePeople(targetId, sourceIds)}
            onClose={() => setPeopleDialogOpen(false)}
          />
        </Suspense>
      )}

      {proofingPackOpen && root && (
        <Suspense fallback={null}>
          <ProofingPackDialog
            open={proofingPackOpen}
            root={root}
            photos={photos}
            selectedPaths={selection}
            visiblePhotos={visible}
            onNotify={notify}
            onClose={() => setProofingPackOpen(false)}
          />
        </Suspense>
      )}

      {iptcDialogOpen && (
        <Suspense fallback={null}>
          <IptcDialog
            open={iptcDialogOpen}
            root={root || null}
            targetPhotos={selectedPhotos.length > 0 ? selectedPhotos : visible}
            templates={iptcTemplates}
            onSaveTemplates={setIptcTemplates}
            codeReplacementRaw={codeReplacementRaw}
            onChangeCodeReplacementRaw={setCodeReplacementRaw}
            codeReplacementDelimiter={codeReplacementDelimiter}
            onChangeCodeReplacementDelimiter={setCodeReplacementDelimiter}
            autoTagVocabulary={autoTagVocabulary}
            onChangeAutoTagVocabulary={setAutoTagVocabulary}
            includeNamedPeopleInXmp={includeNamedPeopleInXmp}
            onChangeIncludeNamedPeopleInXmp={setIncludeNamedPeopleInXmp}
            semanticReady={Boolean(semanticModelStatus?.allInstalled) && semanticIndexedCount > 0}
            onApplyIptcBatch={applyIptcBatch}
            onApplyAutoTags={applyAutoTags}
            onSyncXmp={()=>syncInplaceXmp()}
            showToast={notify}
            onClose={() => setIptcDialogOpen(false)}
          />
        </Suspense>
      )}

      {deliveryReport && <DeliveryReport data={deliveryReport} close={() => reportDelivery(null)} />}
      {reviewSyncOpen && root && (
        <ReviewedSyncDialog
          root={root}
          keep={stats.keep}
          reject={stats.reject}
          explorer={explorer}
          onStatus={setSyncStatus}
          onClose={() => setReviewSyncOpen(false)}
        />
      )}
      {handoffOpen && <HandoffDialog deciding={!!deferChoice} busy={closing && !deferChoice} error={handoffError} info={handoffInfo} root={root} drafts={draftCount()}
        reopening={reopening} branch={branch} explorer={explorer}
        onReview={()=>{setHandoffOpen(false);setReviewSyncOpen(true);}}
        onDelivery={()=>{setHandoffOpen(false);setClientMode("history");}}
        onRetry={()=>{setHandoffOpen(false);void syncInplaceXmp(handoffInfo?.bulk ? undefined : handoffInfo?.xmp.flatMap(x=>x.paths));}}
        pending={!!resumeOffer} paused={!!reviewSession?.pausedAt} onClose={() => deferChoice?deferChoice.resolve(false):setHandoffOpen(false)}
        onConfirm={alias => {
          if(deferChoice) deferChoice.resolve(true);
          else if(reopening && handoffInfo){branchWarning(root,handoffInfo,true);setHandoffOpen(false);}
          else void closeForHandoff(true, alias);
        }} />}

      {showUpdate && updateInfo && (
        <UpdateAvailableDialog info={updateInfo} error={updateError} installing={installingUpdate}
          onDismiss={() => setUpdateReminder(false)} onInstall={() => void installSignedUpdate()}
          onDownload={url => void openReleasePage(url)} />
      )}

      {dragOverLibrary && (
        <div className="drop-library-overlay" aria-live="polite">
          <div data-glass-host="" className="drop-library-card">
            <GlassLayer material="clear" blur={5} tint={0.72} swell={false} pull={false} optics={GLASS_DIALOG_OPTICS} />
            <strong>放開以開啟照片資料夾</strong>
            <span>拖入資料夾或任一張照片，Cadris 會直接開啟其所屬圖庫（不搬動原檔）。</span>
          </div>
        </div>
      )}

      {toast && (
        <div data-glass-host="" className="shortcut-toast">
          <GlassLayer material="clear" blur={3} tint={0.64} swell={false} pull={false} optics={GLASS_POPOVER_OPTICS} />
          <span role="status" title={toast.message}>{toast.message}</span>
          {toast.undo && (
            <button type="button" onClick={() => void undo()} disabled={!lastAction || saving}>
              復原 <kbd>{undoShortcutLabel()}</kbd>
            </button>
          )}
        </div>
      )}
      <span className="sr-only" aria-live="polite">{status}</span>
    </main>
  );
}
