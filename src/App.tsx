import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type UIEvent as ReactUIEvent,
} from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { AdvancedFilters } from "./components/gallery/AdvancedFilters";
import { AiBatchApplyDialog, type AiBatchPlan } from "./components/gallery/AiBatchApplyDialog";
import { GalleryView } from "./components/gallery/GalleryView";
import { AiAnalysisBar } from "./components/layout/AiAnalysisBar";
import { AppHeader } from "./components/layout/AppHeader";
import { BottomDock } from "./components/layout/BottomDock";
import { CommandPalette, type CommandItem } from "./components/layout/CommandPalette";
import { CopyPicksDialog } from "./components/layout/CopyPicksDialog";
import { EmptyLibraryState } from "./components/layout/EmptyLibraryState";
import { LibraryToolbar } from "./components/layout/LibraryToolbar";
import { ResumeSessionBanner } from "./components/layout/ResumeSessionBanner";
import { ReviewCompleteBanner } from "./components/layout/ReviewCompleteBanner";
import { ScanProgressDialog } from "./components/layout/ScanProgressDialog";
import { ThumbnailWarmupBar } from "./components/layout/ThumbnailWarmupBar";
import { CompareView } from "./components/review/CompareView";
import { LoupeFilmstrip } from "./components/review/LoupeFilmstrip";
import { LoupeView } from "./components/review/LoupeView";
import { SettingsPage } from "./components/settings/SettingsPage";
import { GlassLayer } from "./components/liquid-glass/glass-layer";
import { useAiAssistance } from "./hooks/useAiAssistance";
import { usePhotoKeyboard } from "./hooks/usePhotoKeyboard";
import { usePreferences } from "./hooks/usePreferences";
import { useViewportPanZoom } from "./hooks/useViewportPanZoom";
import { colorLabels, emptyAdvancedFilter, GRID_GAP, GRID_PADDING, labels, shortcutGroups, themeLabels } from "./lib/constants";
import {
  captureDateKey,
  captureTime,
  comparePhotoNames,
  comparePhotoNamesNumeric,
  isMacPlatform,
  ratingLabel,
  shortcutLabel,
  undoShortcutLabel,
} from "./lib/format";
import { GLASS_DIALOG_OPTICS, GLASS_POPOVER_OPTICS } from "./lib/glassOptics";
import {
  buildBurstGroups,
  buildLibraryItems,
  collapseBurstItems,
  rowAt,
  selectionForItem,
  thumbnailCacheKeys,
  verticalGridTarget,
} from "./lib/library";
import { tauriApi } from "./lib/tauriApi";
import { clearThumbnailCache, preloadThumbnail } from "./lib/thumbnailCache";
import type {
  AdvancedFilter,
  BurstInfo,
  CacheStatus,
  ColorLabel,
  CopyPicksProgress,
  CopyPicksResult,
  Decision,
  DecisionHistoryEntry,
  DecisionMigrationConflict,
  FaceFocusMetric,
  GalleryItem,
  GalleryRow,
  LastAction,
  LibraryChange,
  NativeSyncStatus,
  Photo,
  ReviewSession,
  ReviewSnapshot,
  ScanProgress,
  ScanUpdate,
  SessionUpdateMode,
  ShortcutAction,
  SortOption,
  Theme,
  ThumbnailWarmupProgress,
  Toast,
  View,
} from "./types/photo";
import "./styles/App.css";

const MAX_UNDO_HISTORY = 50;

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
  } = usePreferences();

  const {
    loupeScale,
    loupePan,
    loupeInteracting,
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
  const [photos, setPhotos] = useState<Photo[]>([]);
  const [ratiosByPath, setRatiosByPath] = useState<Record<string, number>>({});
  const [active, setActive] = useState(0);
  const [view, setView] = useState<View>("grid");
  const [sortBy, setSortBy] = useState<SortOption>("name-asc");
  const [editingShortcut, setEditingShortcut] = useState<ShortcutAction | null>(null);
  const [shortcutStatus, setShortcutStatus] = useState("");
  const [filter, setFilter] = useState<"all" | Decision>("all");
  const [advancedFilter, setAdvancedFilter] = useState<AdvancedFilter>(emptyAdvancedFilter);
  const [showAdvancedFilters, setShowAdvancedFilters] = useState(false);
  const [search, setSearch] = useState("");
  const [searchResults, setSearchResults] = useState<string[] | null>(null);
  const [externalChanges, setExternalChanges] = useState(0);
  const [status, setStatus] = useState("開啟一個照片資料夾，開始篩選。");
  const [cacheStatus, setCacheStatus] = useState<CacheStatus | null>(null);
  const [syncStatus, setSyncStatus] = useState<NativeSyncStatus | null>(null);
  const [migrationConflicts, setMigrationConflicts] = useState<DecisionMigrationConflict[]>([]);
  const [reviewSession, setReviewSession] = useState<ReviewSession | null>(null);
  const [burstBestFrames, setBurstBestFrames] = useState<Map<string, string>>(new Map());
  const [decisionHistory, setDecisionHistory] = useState<DecisionHistoryEntry[]>([]);
  const [reviewSnapshots, setReviewSnapshots] = useState<ReviewSnapshot[]>([]);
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
  const [gridBounds, setGridBounds] = useState({ width: 0, height: 0 });
  const [collapseBursts, setCollapseBursts] = useState(false);
  const [expandedBursts, setExpandedBursts] = useState<Set<string>>(() => new Set());
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [dragOverLibrary, setDragOverLibrary] = useState(false);
  const [showClipping, setShowClipping] = useState(false);
  const [showFocusPeaking, setShowFocusPeaking] = useState(false);
  const [activeFaceIndex, setActiveFaceIndex] = useState(-1);
  const [aiBatchDialogOpen, setAiBatchDialogOpen] = useState(false);
  const [copyPicksOpen, setCopyPicksOpen] = useState(false);
  const [copyingPicks, setCopyingPicks] = useState(false);
  const [copyPicksProgress, setCopyPicksProgress] = useState<CopyPicksProgress | null>(null);
  const [copyPicksResult, setCopyPicksResult] = useState<CopyPicksResult | null>(null);
  const [resumeOffer, setResumeOffer] = useState<{
    photoName: string;
    relativePath: string;
    activeFilter?: "all" | Decision;
    reviewedCount: number;
    totalCount: number;
  } | null>(null);

  const gridViewportRef = useRef<HTMLElement>(null);
  const toastTimerRef = useRef<number | null>(null);
  const settingsScrollTopRef = useRef<number | null>(null);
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

  const {
    assistance,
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
  } = useAiAssistance({
    root: root || null,
    photos,
    libraryGenerationRef,
    setStatus,
  });

  const lastAction = undoStack[undoStack.length - 1] ?? null;
  const nativeTagSystem = isMacPlatform() ? "Finder 標籤" : "系統標籤";

  const stats = useMemo(() => {
    const next = { all: photos.length, unreviewed: 0, keep: 0, reject: 0 };
    for (const photo of photos) next[photo.decision] += 1;
    return next;
  }, [photos]);
  const searchPaths = useMemo(() => new Set(searchResults ?? []), [searchResults]);
  const selectedPaths = useMemo(() => new Set(selection), [selection]);
  const photoByPath = useMemo(() => new Map(photos.map((photo) => [photo.relativePath, photo])), [photos]);
  const photoIndexByPath = useMemo(() => new Map(photos.map((photo, index) => [photo.relativePath, index])), [photos]);
  const capturedAtMsByPath = useMemo(
    () => new Map(photos.map((photo) => [photo.relativePath, captureTime(photo.capturedAt)])),
    [photos],
  );
  const failedPreviewPaths = useMemo(
    () => new Set(cacheStatus?.failures.map((failure) => failure.relativePath) ?? []),
    [cacheStatus?.failures],
  );
  const assistanceByPath = useMemo(() => new Map(Object.entries(assistance)), [assistance]);

  const visible = useMemo(() => {
    const term = search.trim().toLocaleLowerCase();
    const focalTerm = advancedFilter.focal.toLocaleLowerCase();
    const isoTerm = advancedFilter.iso.toLocaleLowerCase();
    const apertureTerm = advancedFilter.aperture.toLocaleLowerCase();
    const minRatingNum = advancedFilter.minRating ? Number(advancedFilter.minRating) : 0;
    const minSizeBytes = advancedFilter.minSize ? Number(advancedFilter.minSize) * 1_000_000 : 0;
    const maxSizeBytes = advancedFilter.maxSize ? Number(advancedFilter.maxSize) * 1_000_000 : 0;

    const matches = photos.filter((photo) => {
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
      if (advancedFilter.preview === "failed" && !failedPreviewPaths.has(photo.relativePath)) return false;
      if (advancedFilter.preview === "ready" && failedPreviewPaths.has(photo.relativePath)) return false;
      if (!term) return true;
      if (searchResults) return searchPaths.has(photo.relativePath);
      return [photo.name, photo.camera, photo.lens]
        .filter((value): value is string => Boolean(value))
        .some((value) => value.toLocaleLowerCase().includes(term));
    });
    return matches.sort((left, right) => {
      if (sortBy === "name-desc") return comparePhotoNamesNumeric(right.name, left.name);
      if (sortBy === "captured-newest") {
        return (capturedAtMsByPath.get(right.relativePath) ?? 0) - (capturedAtMsByPath.get(left.relativePath) ?? 0)
          || comparePhotoNames(left.name, right.name);
      }
      if (sortBy === "captured-oldest") {
        return (capturedAtMsByPath.get(left.relativePath) ?? 0) - (capturedAtMsByPath.get(right.relativePath) ?? 0)
          || comparePhotoNames(left.name, right.name);
      }
      if (sortBy === "rating-desc") return right.rating - left.rating || comparePhotoNames(left.name, right.name);
      if (sortBy === "quality-desc") {
        const rightScore = assistanceByPath.get(right.relativePath)?.qualityScore ?? -1;
        const leftScore = assistanceByPath.get(left.relativePath)?.qualityScore ?? -1;
        return rightScore - leftScore || comparePhotoNames(left.name, right.name);
      }
      return comparePhotoNamesNumeric(left.name, right.name);
    });
  }, [photos, filter, search, searchPaths, searchResults, sortBy, advancedFilter, assistanceByPath, failedPreviewPaths, capturedAtMsByPath]);

  const preLibraryItems = useMemo(() => buildLibraryItems(visible), [visible]);
  const preBurstGroups = useMemo(() => buildBurstGroups(preLibraryItems, burstGapMs), [preLibraryItems, burstGapMs]);
  const preBurstPaths = useMemo(
    () => new Set(preBurstGroups.flatMap((group) => group.photos.map((photo) => photo.relativePath))),
    [preBurstGroups],
  );
  const filteredLibraryItems = useMemo(
    () => preLibraryItems.filter(
      (item) => (!advancedFilter.burstOnly || item.photos.some((photo) => preBurstPaths.has(photo.relativePath)))
        && (!advancedFilter.pairedOnly || item.kind === "pair"),
    ),
    [preLibraryItems, advancedFilter.burstOnly, advancedFilter.pairedOnly, preBurstPaths],
  );
  const burstGroups = useMemo(
    () => (advancedFilter.burstOnly || advancedFilter.pairedOnly ? buildBurstGroups(filteredLibraryItems, burstGapMs) : preBurstGroups),
    [advancedFilter.burstOnly, advancedFilter.pairedOnly, burstGapMs, filteredLibraryItems, preBurstGroups],
  );
  const libraryItems = useMemo(
    () => (collapseBursts
      ? collapseBurstItems(filteredLibraryItems, burstGroups, burstBestFrames, assistanceByPath, expandedBursts)
      : filteredLibraryItems),
    [collapseBursts, filteredLibraryItems, burstGroups, burstBestFrames, assistanceByPath, expandedBursts],
  );
  const actionablePaths = useMemo(() => new Set(libraryItems.flatMap((item) => item.photos.map((photo) => photo.relativePath))), [libraryItems]);
  const selectedItems = useMemo(
    () => libraryItems.filter((item) => item.photos.some((photo) => selectedPaths.has(photo.relativePath))),
    [libraryItems, selectedPaths],
  );
  const selectedPhotos = useMemo(() => {
    const selected = selection
      .map((relativePath) => photoByPath.get(relativePath))
      .filter((photo): photo is Photo => photo !== undefined && actionablePaths.has(photo.relativePath));
    return selected.sort((left, right) => (photoIndexByPath.get(left.relativePath) ?? 0) - (photoIndexByPath.get(right.relativePath) ?? 0));
  }, [selection, photoByPath, photoIndexByPath, actionablePaths]);
  const burstByPhoto = useMemo(() => {
    const next = new Map<string, BurstInfo>();
    burstGroups.forEach((group) => group.photos.forEach((photo, position) => next.set(photo.relativePath, { position, total: group.photos.length, group })));
    return next;
  }, [burstGroups]);
  const currentItem = libraryItems[active] ?? libraryItems[0];
  const current = currentItem?.primary;
  const comparisonPhotos = useMemo(
    () => comparison.map((relativePath) => photoByPath.get(relativePath)).filter((photo): photo is Photo => Boolean(photo)),
    [comparison, photoByPath],
  );
  const currentBurst = current ? burstByPhoto.get(current.relativePath) : undefined;
  const aiBestPhotos = useMemo(
    () => photos
      .filter((photo) => assistanceByPath.get(photo.relativePath)?.recommendedBest)
      .sort((left, right) => (assistanceByPath.get(right.relativePath)?.qualityScore ?? 0) - (assistanceByPath.get(left.relativePath)?.qualityScore ?? 0)),
    [photos, assistanceByPath],
  );
  const reviewed = stats.all - stats.unreviewed;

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
  const activeGalleryRow = useMemo(() => galleryRows.findIndex((row) => row.items.some((item) => item.index === active)), [active, galleryRows]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    if (reviewed < stats.all && reviewCompleteDismissed) setReviewCompleteDismissed(false);
  }, [reviewed, stats.all, reviewCompleteDismissed]);

  function notify(message: string, undo = false) {
    setToast({ message, undo });
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), undo ? 8000 : 1500);
  }

  function closeSettings() {
    setEditingShortcut(null);
    setSettings(false);
  }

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
    if (scanInProgressRef.current) {
      setStatus("圖庫正在更新；完成後即可重新整理。");
      return;
    }
    const changedLibrary = root !== folder;
    const previousActivePath = current?.relativePath ?? null;
    const previousView = view;
    const generation = scanGenerationRef.current + 1;
    if (changedLibrary) {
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
      setPhotos([]);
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
      setCollapseBursts(false);
      setExpandedBursts(new Set());
    }
    setRoot(folder);
    setStatus("正在建立圖庫索引…");
    try {
      const data = await tauriApi.scanLibrary(folder, previewProfile);
      if (!isCurrentScan()) return;
      const availablePaths = new Set(data.map((photo) => photo.relativePath));
      const reviewedCount = data.filter((photo) => photo.decision !== "unreviewed").length;
      setPhotos(data);
      rememberRecentLibrary(folder, data.length, reviewedCount);
      if (changedLibrary) {
        setActive(0);
        setView("grid");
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
      let watching = true;
      try {
        await tauriApi.watchLibrary(folder);
      } catch {
        watching = false;
      }
      if (!isCurrentScan()) return;
      const tools = await refreshLibraryTools(folder, libGen);
      if (!isCurrentScan()) return;
      if (changedLibrary && tools?.session?.activePath && data.length) {
        const savedPhoto = data.find((photo) => photo.relativePath === tools.session?.activePath);
        const savedFilter = tools.session.activeFilter;
        if (savedPhoto && (data[0]?.relativePath !== savedPhoto.relativePath || (savedFilter && savedFilter !== "all"))) {
          setResumeOffer({
            photoName: savedPhoto.name,
            relativePath: savedPhoto.relativePath,
            activeFilter: savedFilter,
            reviewedCount,
            totalCount: data.length,
          });
        }
      }
      if (!tools?.session && data.length) {
        try {
          const session = await tauriApi.updateReviewSession({
            root: folder,
            id: null,
            activePath: previousActivePath ?? data[0]?.relativePath ?? null,
            activeFilter: filter,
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
    } catch {
      if (isCurrentScan()) {
        setScanProgress(null);
        setStatus("無法開啟圖庫。請確認資料夾仍可讀取，然後再試一次。");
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
    const paths = aiBestPhotos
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

  async function markBurstBest() {
    if (!root || !currentBurst || !current) return;
    const libGen = libraryGenerationRef.current;
    const burstId = currentBurst.group.id;
    const relativePath = current.relativePath;
    try {
      await tauriApi.saveBurstBestFrame(root, burstId, relativePath);
      if (libraryGenerationRef.current !== libGen) return;
      setBurstBestFrames((frames) => new Map(frames).set(burstId, relativePath));
      notify("已指定為連拍最佳照片");
    } catch {
      setStatus("無法設定這張連拍最佳照片。");
    }
  }

  async function restoreHistory(entry: Pick<DecisionHistoryEntry, "id" | "previousDecision" | "nextDecision" | "previousRating" | "nextRating">) {
    if (!root || !current || saving) return;
    const libGen = libraryGenerationRef.current;
    const targetPaths = currentItem?.kind === "pair"
      ? currentItem.photos.map((photo) => photo.relativePath)
      : [current.relativePath];
    const targetSet = new Set(targetPaths);
    setSaving(true);
    try {
      await tauriApi.restoreHistoryEntry(root, entry.id);
      if (targetPaths.length > 1) {
        const siblingPaths = targetPaths.filter((path) => path !== current.relativePath);
        await tauriApi.saveDecisionsBatch(root, siblingPaths, entry.previousDecision);
        await tauriApi.saveRatingsBatch(root, siblingPaths, entry.previousRating);
      }
      if (libraryGenerationRef.current !== libGen) return;
      setPhotos((all) =>
        all.map((photo) => (targetSet.has(photo.relativePath) ? { ...photo, decision: entry.previousDecision, rating: entry.previousRating } : photo)),
      );
      setDecisionHistory((entries) => entries.filter((item) => item.id !== entry.id));
      setUndoStack((stack) => stack.filter((action) => !action.photos.some((photo) => targetSet.has(photo.relativePath))));
      setStatus("已從決策歷程還原此照片。");
    } catch {
      if (libraryGenerationRef.current === libGen) setStatus("無法從決策歷程還原此照片。");
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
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

  const updateSession = useCallback(async (mode: SessionUpdateMode = "save", silent = false) => {
    if (!root || !photos.length) return;
    const libGen = libraryGenerationRef.current;
    const seq = ++sessionSeqRef.current;
    const paused = mode === "pause" ? true : mode === "resume" ? false : Boolean(reviewSession?.pausedAt);
    try {
      const session = await tauriApi.updateReviewSession({
        root,
        id: reviewSession?.id ?? null,
        activePath: current?.relativePath ?? null,
        activeFilter: filter,
        reviewedCount: reviewed,
        totalCount: stats.all,
        paused,
      });
      if (libraryGenerationRef.current !== libGen || sessionSeqRef.current !== seq) return;
      setReviewSession(session);
      if (!silent) {
        setStatus(mode === "pause" ? "工作階段已暫停，可從相同圖庫繼續。" : mode === "resume" ? "工作階段已繼續。" : "工作階段已儲存，目前位置可繼續。");
      }
    } catch {
      if (!silent && libraryGenerationRef.current === libGen) {
        setStatus("無法儲存工作階段。");
      }
    }
  }, [current?.relativePath, filter, photos.length, reviewSession?.id, reviewSession?.pausedAt, reviewed, root, stats.all]);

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

  async function exportLibrary(format: "csv" | "json" | "xmp") {
    if (!root) return;
    let destination: string | string[] | null = null;
    try {
      destination = format === "xmp"
        ? await open({ directory: true, multiple: false, title: "選擇新的 XMP 輸出資料夾" })
        : await save({
            title: "選擇匯出檔案位置",
            defaultPath: `cadris-decisions.${format}`,
            filters: [{ name: format.toUpperCase(), extensions: [format] }],
          });
    } catch {
      setStatus("無法開啟匯出位置對話框。");
      return;
    }
    if (typeof destination !== "string") return;
    try {
      await tauriApi.exportDecisions(root, format, destination);
      setStatus(format === "xmp" ? "已輸出 Lightroom 可讀的 XMP sidecar；原始照片未變更。" : "已輸出非破壞式決定清單。");
    } catch {
      setStatus("無法匯出決定清單。XMP 需要選擇一個尚不存在的新資料夾。");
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
    if (!root || !query) {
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
  }, [root, search]);

  useEffect(() => {
    if (!root) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<LibraryChange>("cadris://library-changed", (event) => {
      if (!disposed && event.payload.root === root) {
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
  }, [root]);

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

  useEffect(() => {
    if (!root) {
      setCopyPicksProgress(null);
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<CopyPicksProgress>("cadris://copy-picks-progress", (event) => {
      if (disposed || event.payload.root !== root) return;
      setCopyPicksProgress(event.payload);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [root]);

  const maybeAutoSyncXmp = useCallback((relativePaths: string[]) => {
    if (!autoSyncXmp || !root || !relativePaths.length) return;
    void tauriApi.syncXmpSidecars(root, relativePaths).catch(() => undefined);
  }, [autoSyncXmp, root]);

  async function decision(value: Decision, fromShortcut = false) {
    const targets = selectedPhotos.length ? selectedPhotos : currentItem?.kind === "pair" ? currentItem.photos : current ? [current] : [];
    if (!root || !targets.length || saving || targets.every((photo) => photo.decision === value)) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      const result = await tauriApi.saveDecisionsBatch(root, targetPathList, value);
      if (libraryGenerationRef.current !== libGen) return;
      const targetPaths = new Set(targetPathList);
      setPhotos((all) => all.map((item) => (targetPaths.has(item.relativePath) ? { ...item, decision: value } : item)));
      const action: LastAction = {
        photos: targets.map((photo) => ({ relativePath: photo.relativePath, name: photo.name, before: photo.decision })),
        field: "decision",
        after: value,
      };
      setUndoStack((stack) => [...stack.slice(-(MAX_UNDO_HISTORY - 1)), action]);
      maybeAutoSyncXmp(targetPathList);
      const subject = targets.length > 1 ? `${targets.length} 張照片` : targets[0].name;
      setStatus(
        result.pendingNativeSync
          ? `${subject} 已設為${labels[value]}，${nativeTagSystem}會自動重試同步。`
          : result.nativeSynced
            ? `${subject} 已設為${labels[value]}，${nativeTagSystem}已同步。`
            : `${subject} 已設為${labels[value]}。`,
      );
      notify(`已${labels[value]} ${targets.length} 張`, true);
      if (showReviewHint) dismissReviewHint();
      if (fromShortcut && autoAdvance && (filter === "all" || filter === value)) move(1);
    } catch {
      if (libraryGenerationRef.current === libGen) {
        setStatus("旗標尚未保存。請確認圖庫與照片可寫入，然後再試一次。");
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

  async function rating(value: number, fromShortcut = false) {
    const targets = selectedPhotos.length ? selectedPhotos : currentItem?.kind === "pair" ? currentItem.photos : current ? [current] : [];
    if (!root || !targets.length || saving || targets.every((photo) => photo.rating === value)) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      await tauriApi.saveRatingsBatch(root, targetPathList, value);
      if (libraryGenerationRef.current !== libGen) return;
      const targetPaths = new Set(targetPathList);
      setPhotos((all) => all.map((item) => (targetPaths.has(item.relativePath) ? { ...item, rating: value } : item)));
      const action: LastAction = {
        photos: targets.map((photo) => ({ relativePath: photo.relativePath, name: photo.name, before: photo.rating })),
        field: "rating",
        after: value,
      };
      setUndoStack((stack) => [...stack.slice(-(MAX_UNDO_HISTORY - 1)), action]);
      maybeAutoSyncXmp(targetPathList);
      const subject = targets.length > 1 ? `${targets.length} 張照片` : targets[0].name;
      setStatus(`${subject} 已設為 ${ratingLabel(value)}。`);
      if (fromShortcut) notify(`${value}　${ratingLabel(value)}`);
    } catch {
      if (libraryGenerationRef.current === libGen) {
        setStatus("星等尚未保存。請確認圖庫與照片可寫入，然後再試一次。");
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

  async function applyColorLabel(color: ColorLabel, fromShortcut = false) {
    const targets = selectedPhotos.length ? selectedPhotos : currentItem?.kind === "pair" ? currentItem.photos : current ? [current] : [];
    if (!root || !targets.length || saving) return;
    const nextColor: ColorLabel = targets.every((photo) => (photo.colorLabel ?? "none") === color) ? "none" : color;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      await tauriApi.saveColorLabelsBatch(root, targetPathList, nextColor);
      if (libraryGenerationRef.current !== libGen) return;
      const targetPaths = new Set(targetPathList);
      setPhotos((all) => all.map((item) => (targetPaths.has(item.relativePath) ? { ...item, colorLabel: nextColor } : item)));
      const action: LastAction = {
        photos: targets.map((photo) => ({
          relativePath: photo.relativePath,
          name: photo.name,
          before: photo.colorLabel ?? "none",
        })),
        field: "colorLabel",
        after: nextColor,
      };
      setUndoStack((stack) => [...stack.slice(-(MAX_UNDO_HISTORY - 1)), action]);
      maybeAutoSyncXmp(targetPathList);
      const subject = targets.length > 1 ? `${targets.length} 張照片` : targets[0].name;
      setStatus(`${subject} 色彩標籤已設為${colorLabels[nextColor]}。`);
      if (fromShortcut || targets.length > 0) notify(`色標：${colorLabels[nextColor]}`, true);
    } catch {
      if (libraryGenerationRef.current === libGen) {
        setStatus("色彩標籤尚未保存，請確認圖庫可寫入。");
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

  async function savePhotoNote(relativePath: string, note: string) {
    if (!root) return;
    const trimmed = note.trim();
    const libGen = libraryGenerationRef.current;
    const pairPaths = currentItem?.kind === "pair" && currentItem.photos.some((photo) => photo.relativePath === relativePath)
      ? currentItem.photos.map((photo) => photo.relativePath)
      : [relativePath];
    try {
      await Promise.all(pairPaths.map((path) => tauriApi.savePhotoNote(root, path, trimmed)));
      if (libraryGenerationRef.current !== libGen) return;
      const pathSet = new Set(pairPaths);
      setPhotos((all) => all.map((photo) => (pathSet.has(photo.relativePath) ? { ...photo, note: trimmed } : photo)));
      maybeAutoSyncXmp(pairPaths);
      setStatus("已儲存單張備註。");
    } catch {
      if (libraryGenerationRef.current === libGen) setStatus("無法儲存單張備註。");
    }
  }

  async function startCopyPicks(params: { destination: string; relativePaths: string[]; preserveStructure: boolean }) {
    if (!root || copyingPicks) return;
    const libGen = libraryGenerationRef.current;
    setCopyingPicks(true);
    setCopyPicksResult(null);
    setCopyPicksProgress(null);
    try {
      const result = await tauriApi.copyPicksToFolder(root, params);
      if (libraryGenerationRef.current !== libGen) return;
      setCopyPicksResult(result);
      const summary = `已複製 ${result.copied} 個檔案${result.skipped ? `、略過 ${result.skipped} 個相同檔` : ""}${result.renamed ? `、自動改名 ${result.renamed} 個` : ""}`;
      setStatus(summary);
      notify(summary);
    } catch (error) {
      if (libraryGenerationRef.current === libGen) {
        const message = typeof error === "string" ? error : "無法複製精選照片至指定資料夾。";
        setStatus(message);
        notify(message);
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setCopyingPicks(false);
    }
  }

  async function syncInplaceXmp() {
    if (!root) return;
    try {
      const result = await tauriApi.syncXmpSidecars(root);
      const summary = `已安全寫入／合併 ${result.written} 個同目錄 .xmp（略過 ${result.skipped} 張未修改）`;
      setStatus(summary);
      notify(summary);
    } catch {
      setStatus("無法寫入同目錄 .xmp，請確認圖庫資料夾具寫入權限。");
    }
  }

  async function importExternalDecisions(source: "xmp" | "finder" | "json") {
    if (!root) return;
    let jsonPath: string | null = null;
    if (source === "json") {
      try {
        const picked = await open({
          directory: false,
          multiple: false,
          title: "選擇 Cadris JSON 決定清單",
          filters: [{ name: "JSON", extensions: ["json"] }],
        });
        if (typeof picked !== "string") return;
        jsonPath = picked;
      } catch {
        setStatus("無法開啟檔案選取對話框。");
        return;
      }
    }
    try {
      const result = await tauriApi.importExternalDecisions({ root, source, jsonPath, onlyUnreviewed: true });
      await scan(root);
      const summary = `已匯入 ${result.imported} 筆既有決定（略過 ${result.skipped} 張已審照片）`;
      setStatus(summary);
      notify(summary);
    } catch (error) {
      const message = typeof error === "string" ? error : "匯入既有決定失敗。";
      setStatus(message);
      notify(message);
    }
  }

  async function chooseExternalEditor() {
    try {
      const picked = await open({ directory: false, multiple: false, title: "選擇外部修圖應用程式" });
      if (typeof picked === "string") {
        setExternalEditorPath(picked);
        notify("已設定外部編輯器");
      }
    } catch {
      setStatus("無法開啟應用程式選取對話框。");
    }
  }

  const revealCurrentPhoto = useCallback(() => {
    if (!root || !current) return;
    void tauriApi.revealInFileManager(root, current.relativePath).catch(() => {
      setStatus("無法在檔案管理員顯示此照片。");
    });
  }, [current, root]);

  const openCurrentInExternalEditor = useCallback(() => {
    if (!root || !current) return;
    void tauriApi.openInExternalEditor(root, current.relativePath, externalEditorPath || null).catch((error) => {
      const message = typeof error === "string" ? error : "無法以外部編輯器開啟此照片。";
      setStatus(message);
      notify(message);
    });
  }, [current, externalEditorPath, root]);

  async function undo() {
    if (!root || !lastAction || saving) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const subject = lastAction.photos.length > 1 ? `${lastAction.photos.length} 張照片` : lastAction.photos[0].name;
      if (lastAction.field === "decision") {
        const groups = new Map<Decision, string[]>();
        for (const photo of lastAction.photos) {
          const prev = photo.before as Decision;
          const list = groups.get(prev);
          if (list) list.push(photo.relativePath);
          else groups.set(prev, [photo.relativePath]);
        }
        const results = await Promise.all([...groups].map(([prev, relativePaths]) => tauriApi.saveDecisionsBatch(root, relativePaths, prev)));
        if (libraryGenerationRef.current !== libGen) return;
        const before = new Map(lastAction.photos.map((photo) => [photo.relativePath, photo.before as Decision]));
        setPhotos((all) => all.map((item) => (before.has(item.relativePath) ? { ...item, decision: before.get(item.relativePath)! } : item)));
        setStatus(results.some((result) => result.pendingNativeSync) ? `已復原 ${subject} 的旗標；${nativeTagSystem}會自動重試同步。` : `已復原 ${subject} 的旗標。`);
      } else if (lastAction.field === "colorLabel") {
        const groups = new Map<ColorLabel, string[]>();
        for (const photo of lastAction.photos) {
          const prev = (photo.before as ColorLabel) ?? "none";
          const list = groups.get(prev);
          if (list) list.push(photo.relativePath);
          else groups.set(prev, [photo.relativePath]);
        }
        await Promise.all([...groups].map(([prev, relativePaths]) => tauriApi.saveColorLabelsBatch(root, relativePaths, prev)));
        if (libraryGenerationRef.current !== libGen) return;
        const before = new Map(lastAction.photos.map((photo) => [photo.relativePath, (photo.before as ColorLabel) ?? "none"]));
        setPhotos((all) => all.map((item) => (before.has(item.relativePath) ? { ...item, colorLabel: before.get(item.relativePath)! } : item)));
        setStatus(`已復原 ${subject} 的色彩標籤。`);
      } else {
        const groups = new Map<number, string[]>();
        for (const photo of lastAction.photos) {
          const prev = photo.before as number;
          const list = groups.get(prev);
          if (list) list.push(photo.relativePath);
          else groups.set(prev, [photo.relativePath]);
        }
        await Promise.all([...groups].map(([prev, relativePaths]) => tauriApi.saveRatingsBatch(root, relativePaths, prev)));
        if (libraryGenerationRef.current !== libGen) return;
        const before = new Map(lastAction.photos.map((photo) => [photo.relativePath, photo.before as number]));
        setPhotos((all) => all.map((item) => (before.has(item.relativePath) ? { ...item, rating: before.get(item.relativePath)! } : item)));
        setStatus(`已復原 ${subject} 的星等。`);
      }
      maybeAutoSyncXmp(lastAction.photos.map((photo) => photo.relativePath));
      setUndoStack((stack) => stack.slice(0, -1));
      notify("已復原上一個動作");
    } catch {
      if (libraryGenerationRef.current === libGen) {
        setStatus("無法復原上一個動作。請確認圖庫與照片可寫入後再試一次。");
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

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

  async function pickComparisonWinner(winner: Photo) {
    if (!root || saving || comparisonPhotos.length < 2) return;
    const libGen = libraryGenerationRef.current;
    const allItems = buildLibraryItems(photos);
    const itemByPath = new Map<string, Photo[]>();
    for (const item of allItems) {
      for (const photo of item.photos) itemByPath.set(photo.relativePath, item.photos);
    }
    const winnerTargets = itemByPath.get(winner.relativePath) ?? [winner];
    const winnerPathSet = new Set(winnerTargets.map((photo) => photo.relativePath));
    const loserMap = new Map<string, Photo>();
    for (const photo of comparisonPhotos) {
      for (const member of itemByPath.get(photo.relativePath) ?? [photo]) {
        if (!winnerPathSet.has(member.relativePath)) {
          loserMap.set(member.relativePath, member);
        }
      }
    }
    const loserTargets = [...loserMap.values()];
    const winnerChanges = winnerTargets.filter((photo) => photo.decision !== "keep");
    const loserChanges = loserTargets.filter((photo) => photo.decision !== "reject");
    if (!winnerChanges.length && !loserChanges.length) {
      notify("這組比較已套用相同結果");
      return;
    }
    setSaving(true);
    try {
      const updates: Promise<unknown>[] = [];
      if (winnerChanges.length) {
        updates.push(tauriApi.saveDecisionsBatch(root, winnerChanges.map((photo) => photo.relativePath), "keep"));
      }
      if (loserChanges.length) {
        updates.push(tauriApi.saveDecisionsBatch(root, loserChanges.map((photo) => photo.relativePath), "reject"));
      }
      await Promise.all(updates);
      if (libraryGenerationRef.current !== libGen) return;
      const keepPaths = new Set(winnerChanges.map((photo) => photo.relativePath));
      const rejectPaths = new Set(loserChanges.map((photo) => photo.relativePath));
      setPhotos((all) =>
        all.map((photo) => {
          if (keepPaths.has(photo.relativePath)) return { ...photo, decision: "keep" };
          if (rejectPaths.has(photo.relativePath)) return { ...photo, decision: "reject" };
          return photo;
        }),
      );
      const action: LastAction = {
        photos: [
          ...winnerChanges.map((photo) => ({ relativePath: photo.relativePath, name: photo.name, before: photo.decision })),
          ...loserChanges.map((photo) => ({ relativePath: photo.relativePath, name: photo.name, before: photo.decision })),
        ],
        field: "decision",
        after: "keep",
      };
      setUndoStack((stack) => [...stack.slice(-(MAX_UNDO_HISTORY - 1)), action]);
      setStatus(`已保留 ${winner.name}，並將其餘 ${loserTargets.length} 張比較照片設為淘汰。`);
      notify(`已保留 ${winner.name}，其餘 ${loserTargets.length} 張淘汰`, true);
    } catch {
      if (libraryGenerationRef.current === libGen) {
        setStatus("無法套用比較結果，請確認圖庫可寫入後再試一次。");
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

  function handleResumeLastPosition() {
    if (!resumeOffer) return;
    const targetPath = resumeOffer.relativePath;
    const targetFilter = resumeOffer.activeFilter;
    const targetName = resumeOffer.photoName;
    setResumeOffer(null);
    setAdvancedFilter(emptyAdvancedFilter);
    setSearch("");
    setCollapseBursts(false);
    setExpandedBursts(new Set());
    if (targetFilter && targetFilter !== filter) {
      setFilter(targetFilter);
    }
    preferredActivePathRef.current = targetPath;
    followActiveRef.current = true;
    const directIndex = libraryItems.findIndex((item) => item.photos.some((photo) => photo.relativePath === targetPath));
    if ((!targetFilter || targetFilter === filter) && directIndex >= 0) {
      setActive(directIndex);
      preferredActivePathRef.current = null;
    }
    notify(`已跳回 ${targetName}`);
  }

  const expandBurst = useCallback((groupId: string) => {
    setExpandedBursts((currentExpanded) => {
      if (currentExpanded.has(groupId)) return currentExpanded;
      const next = new Set(currentExpanded);
      next.add(groupId);
      return next;
    });
    notify("已展開這組連拍");
  }, []);

  const expandActiveBurst = useCallback(() => {
    if (!currentItem?.stackGroupId) return false;
    expandBurst(currentItem.stackGroupId);
    return true;
  }, [currentItem?.stackGroupId, expandBurst]);

  const toggleCollapseBursts = useCallback(() => {
    setCollapseBursts((collapsed) => {
      const next = !collapsed;
      setExpandedBursts(new Set());
      notify(next ? "已收合連拍堆疊" : "已展開全部連拍");
      return next;
    });
  }, []);

  const focusFace = useCallback((index: number, face: FaceFocusMetric) => {
    setActiveFaceIndex(index);
    focusLoupePoint((face.x1 + face.x2) / 2, (face.y1 + face.y2) / 2);
    notify(`人臉 #${index + 1} · 清晰度 ${face.sharpnessScore}${face.eyesClosed ? " · 疑似閉眼" : ""}`);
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
  }, [activeFaceIndex, assistanceByPath, current, focusFace, resetLoupe]);

  async function applyAiBatchPlan(plan: AiBatchPlan) {
    if (!root || saving) return;
    const total = plan.keepTargets.length + plan.rejectTargets.length;
    if (!total) {
      setAiBatchDialogOpen(false);
      return;
    }
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const tasks: Promise<unknown>[] = [];
      if (plan.keepTargets.length) {
        tasks.push(tauriApi.saveDecisionsBatch(root, plan.keepTargets.map((photo) => photo.relativePath), "keep"));
      }
      if (plan.rejectTargets.length) {
        tasks.push(tauriApi.saveDecisionsBatch(root, plan.rejectTargets.map((photo) => photo.relativePath), "reject"));
      }
      await Promise.all(tasks);
      if (libraryGenerationRef.current !== libGen) return;
      const keepPaths = new Set(plan.keepTargets.map((photo) => photo.relativePath));
      const rejectPaths = new Set(plan.rejectTargets.map((photo) => photo.relativePath));
      setPhotos((all) =>
        all.map((photo) => {
          if (keepPaths.has(photo.relativePath)) return { ...photo, decision: "keep" };
          if (rejectPaths.has(photo.relativePath)) return { ...photo, decision: "reject" };
          return photo;
        }),
      );
      const action: LastAction = {
        photos: [
          ...plan.keepTargets.map((photo) => ({ relativePath: photo.relativePath, name: photo.name, before: photo.decision })),
          ...plan.rejectTargets.map((photo) => ({ relativePath: photo.relativePath, name: photo.name, before: photo.decision })),
        ],
        field: "decision",
        after: "keep",
      };
      setUndoStack((stack) => [...stack.slice(-(MAX_UNDO_HISTORY - 1)), action]);
      setAiBatchDialogOpen(false);
      setStatus(`已依 AI 建議保留 ${plan.keepTargets.length} 張、淘汰 ${plan.rejectTargets.length} 張。`);
      notify(`已套用 AI 建議（保留 ${plan.keepTargets.length} · 淘汰 ${plan.rejectTargets.length}）`, true);
    } catch {
      if (libraryGenerationRef.current === libGen) {
        setStatus("無法套用 AI 建議，請確認圖庫可寫入後再試一次。");
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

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
    settingsScrollTopRef.current = gridViewportRef.current?.scrollTop ?? gridScrollTop;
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

  const moveToIndex = (nextIndex: number) => {
    const bounded = Math.max(0, Math.min(libraryItems.length - 1, nextIndex));
    const nextItem = libraryItems[bounded];
    followActiveRef.current = true;
    setActive(bounded);
    if (nextItem) {
      setSelection(nextItem.photos.map((photo) => photo.relativePath));
      setSelectionAnchor(bounded);
    }
    resetLoupe();
  };

  const move = (by: number) => moveToIndex(active + by);

  const moveVertical = (rowsDelta: number) => {
    const nextIndex = verticalGridTarget(active, rowsDelta, libraryItems.length, gridMode, columnCount, galleryRows);
    moveToIndex(nextIndex);
  };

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
    if (!root || !photos.length || !reviewSession || reviewSession.pausedAt) return;
    const timer = window.setTimeout(() => void updateSession("save", true), 1200);
    return () => window.clearTimeout(timer);
  }, [root, photos.length, current?.relativePath, filter, reviewed, reviewSession?.id, reviewSession?.pausedAt, updateSession]);

  useEffect(() => {
    if (!root || !preloadCount || !libraryItems.length) return;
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
  }, [root, libraryItems, active, preloadCount, previewProfile, rawCacheOnly]);

  useEffect(() => {
    if (!root || view !== "loupe" || !libraryItems.length) return;
    const neighborIndexes = [active + 1, active + 2, active - 1].filter(
      (index) => index >= 0 && index < libraryItems.length,
    );
    const targets = neighborIndexes.map((index) => libraryItems[index].primary);
    if (!targets.length) return;
    const cancels: (() => void)[] = [];
    const timer = window.setTimeout(() => {
      for (const photo of targets) {
        const { profile, cacheOnly, cacheKey, requestKey } = thumbnailCacheKeys(root, photo, "original", previewProfile, rawCacheOnly);
        cancels.push(
          preloadThumbnail(
            requestKey,
            "original",
            cacheKey,
            () => tauriApi.thumbnailFor({ root, relativePath: photo.relativePath, variant: "original", profile, cacheOnly }).then((source) => source ?? ""),
          ),
        );
      }
    }, 120);
    return () => {
      window.clearTimeout(timer);
      cancels.forEach((cancel) => cancel());
    };
  }, [root, view, libraryItems, active, previewProfile, rawCacheOnly]);

  useEffect(() => { setActive(0); setSelection([]); setSelectionAnchor(null); }, [filter, search, sortBy, advancedFilter]);
  useEffect(() => {
    setSelection((items) => {
      const visibleSelection = items.filter((path) => actionablePaths.has(path));
      return visibleSelection.length === items.length ? items : visibleSelection;
    });
  }, [actionablePaths]);
  useEffect(() => {
    const preferredPath = preferredActivePathRef.current;
    if (!preferredPath) return;
    const nextIndex = libraryItems.findIndex((item) => item.photos.some((photo) => photo.relativePath === preferredPath));
    if (nextIndex >= 0) setActive(nextIndex);
    preferredActivePathRef.current = null;
  }, [libraryItems]);
  useEffect(() => { setActive((index) => Math.max(0, Math.min(index, Math.max(libraryItems.length - 1, 0)))); }, [libraryItems.length]);
  useEffect(() => { resetLoupe(); setActiveFaceIndex(-1); }, [current?.relativePath, resetLoupe]);
  useEffect(() => {
    if (view !== "loupe") return;
    const frame = window.requestAnimationFrame(() => loupeStageRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [view, current?.relativePath, loupeStageRef]);
  useEffect(() => {
    setComparison((items) => {
      const next = items.filter((relativePath) => photoByPath.has(relativePath));
      return next.length === items.length ? items : next;
    });
  }, [photoByPath]);
  useEffect(() => {
    const viewport = gridViewportRef.current;
    if (!viewport) return;
    viewport.scrollTop = 0;
    setGridScrollTop(0);
  }, [filter, search, sortBy, advancedFilter, gridSize, gridMode]);
  useEffect(() => {
    const viewport = gridViewportRef.current;
    if (!viewport || view !== "grid") return;
    const updateBounds = () => setGridBounds({ width: viewport.clientWidth, height: viewport.clientHeight });
    updateBounds();
    const observer = new ResizeObserver(updateBounds);
    observer.observe(viewport);
    return () => observer.disconnect();
  }, [settings, view, photos.length]);
  useEffect(() => {
    if (settings || view !== "grid" || settingsScrollTopRef.current === null) return;
    const frame = window.requestAnimationFrame(() => {
      const viewport = gridViewportRef.current;
      const savedScrollTop = settingsScrollTopRef.current;
      if (!viewport || savedScrollTop === null) return;
      const scrollTop = Math.max(0, Math.min(savedScrollTop, viewport.scrollHeight - viewport.clientHeight));
      viewport.scrollTop = scrollTop;
      setGridScrollTop(scrollTop);
      settingsScrollTopRef.current = null;
    });
    return () => window.cancelAnimationFrame(frame);
  }, [settings, view, gridBounds.height, galleryHeight, rowCount, rowStride]);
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

  const commandPaletteItems = useMemo<CommandItem[]>(() => {
    const hasPhotos = photos.length > 0;
    const actions: CommandItem[] = [
      {
        id: "action:open-folder",
        group: "操作",
        label: root ? "更換照片資料夾" : "開啟照片資料夾",
        keywords: "open folder library 資料夾 圖庫",
        onSelect: () => { setSettings(false); void choose(); },
      },
      {
        id: "action:refresh",
        group: "操作",
        label: "重新整理目前圖庫",
        keywords: "refresh reload rescan 重新整理",
        disabled: !root || scanning,
        onSelect: () => { setSettings(false); void scan(root); },
      },
      {
        id: "action:view-grid",
        group: "操作",
        label: "切換至圖庫格狀檢視",
        shortcut: shortcutLabel(shortcuts.grid),
        keywords: "grid gallery 格狀 圖庫",
        disabled: !hasPhotos,
        onSelect: () => { setSettings(false); setView("grid"); },
      },
      {
        id: "action:view-loupe",
        group: "操作",
        label: "切換至單張細節檢視",
        shortcut: shortcutLabel(shortcuts["toggle-view"]),
        keywords: "loupe single detail 單張",
        disabled: !current,
        onSelect: () => { setSettings(false); setView("loupe"); },
      },
      {
        id: "action:view-compare",
        group: "操作",
        label: `開啟並排比較（${comparisonPhotos.length} 張）`,
        keywords: "compare side by side 並排 比較",
        disabled: comparisonPhotos.length < 2,
        onSelect: () => { setSettings(false); openComparison(); },
      },
      {
        id: "action:toggle-burst-collapse",
        group: "操作",
        label: collapseBursts ? "展開所有連拍堆疊" : `收合連拍堆疊（${burstGroups.length} 組）`,
        keywords: "burst stack collapse expand 連拍 堆疊",
        disabled: !burstGroups.length,
        onSelect: () => { setSettings(false); toggleCollapseBursts(); },
      },
      {
        id: "action:toggle-filmstrip",
        group: "操作",
        label: filmstripOpen ? "隱藏單張底部底片帶" : "顯示單張底部底片帶",
        shortcut: shortcutLabel(shortcuts["toggle-filmstrip"]),
        keywords: "filmstrip strip loupe 底片帶",
        disabled: !hasPhotos,
        onSelect: () => { setSettings(false); toggleFilmstrip(); },
      },
      {
        id: "action:run-ai",
        group: "操作",
        label: "執行本機 AI 評分分析",
        keywords: "ai analyze quality score 評分",
        disabled: !root || !hasPhotos || analyzingAi,
        onSelect: () => { void runAssistance(); },
      },
      {
        id: "action:ai-batch-apply",
        group: "操作",
        label: "依 AI 建議套用旗標（預覽）",
        keywords: "ai batch apply keep reject 批次 套用",
        disabled: !root || assistanceByPath.size === 0,
        onSelect: () => { setSettings(false); setAiBatchDialogOpen(true); },
      },
      {
        id: "action:toggle-clipping",
        group: "操作",
        label: showClipping ? "關閉過曝／死黑警示" : "開啟過曝／死黑警示",
        shortcut: shortcutLabel(shortcuts["toggle-clipping"]),
        keywords: "clipping highlight shadow exposure 過曝 死黑 溢位",
        disabled: !current,
        onSelect: () => { setSettings(false); setView("loupe"); setShowClipping((v) => !v); },
      },
      {
        id: "action:toggle-focus-peaking",
        group: "操作",
        label: showFocusPeaking ? "關閉對焦峰值" : "開啟對焦峰值",
        shortcut: shortcutLabel(shortcuts["toggle-focus-peaking"]),
        keywords: "focus peaking sharpness 對焦 峰值",
        disabled: !current,
        onSelect: () => { setSettings(false); setView("loupe"); setShowFocusPeaking((v) => !v); },
      },
      {
        id: "action:snapshot",
        group: "操作",
        label: "建立可攜決定快照",
        keywords: "snapshot backup 快照",
        disabled: !root || !hasPhotos,
        onSelect: () => { void saveSnapshot(); },
      },
      {
        id: "action:copy-picks",
        group: "操作",
        label: "複製精選照片至資料夾…",
        keywords: "copy picks export deliver 複製 精選 交片",
        disabled: !root || !hasPhotos,
        onSelect: () => { setSettings(false); setCopyPicksResult(null); setCopyPicksOpen(true); },
      },
      {
        id: "action:sync-xmp-inplace",
        group: "操作",
        label: "寫入同目錄 .xmp Sidecar（安全合併）",
        keywords: "xmp sidecar lightroom capture one 同步 合併",
        disabled: !root || !hasPhotos,
        onSelect: () => { void syncInplaceXmp(); },
      },
      {
        id: "action:reveal-current",
        group: "操作",
        label: isMacPlatform() ? "在 Finder 中顯示目前照片" : "在檔案總管中顯示目前照片",
        shortcut: isMacPlatform() ? "⌘R" : "Ctrl+R",
        keywords: "reveal finder explorer show file 顯示 檔案",
        disabled: !root || !current,
        onSelect: revealCurrentPhoto,
      },
      {
        id: "action:open-external-editor",
        group: "操作",
        label: "以外部修圖軟體開啟目前照片",
        shortcut: isMacPlatform() ? "⌘E" : "Ctrl+E",
        keywords: "edit external lightroom photoshop capture one 編輯器",
        disabled: !root || !current,
        onSelect: openCurrentInExternalEditor,
      },
      {
        id: "action:export-csv",
        group: "操作",
        label: "匯出決定清單（CSV）",
        keywords: "export csv 匯出",
        disabled: !root || !hasPhotos,
        onSelect: () => { void exportLibrary("csv"); },
      },
      {
        id: "action:export-json",
        group: "操作",
        label: "匯出決定清單（JSON）",
        keywords: "export json 匯出",
        disabled: !root || !hasPhotos,
        onSelect: () => { void exportLibrary("json"); },
      },
      {
        id: "action:export-xmp",
        group: "操作",
        label: "匯出 Lightroom XMP Sidecar",
        keywords: "export xmp lightroom sidecar 匯出",
        disabled: !root || !hasPhotos,
        onSelect: () => { void exportLibrary("xmp"); },
      },
      {
        id: "action:settings",
        group: "操作",
        label: settings ? "關閉設定" : "開啟設定與快捷鍵",
        keywords: "settings preferences shortcuts theme 設定 快捷鍵",
        onSelect: () => { if (settings) closeSettings(); else openSettings(); },
      },
    ];

    const filters: CommandItem[] = [
      { id: "filter:all", group: "篩選", label: `全部照片（${stats.all}）`, keywords: "all filter 全部", disabled: !hasPhotos, onSelect: () => { setSettings(false); setFilter("all"); setAdvancedFilter(emptyAdvancedFilter); } },
      { id: "filter:unreviewed", group: "篩選", label: `僅顯示未審（${stats.unreviewed}）`, keywords: "unreviewed pending 未審", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("unreviewed"); } },
      { id: "filter:keep", group: "篩選", label: `僅顯示保留（${stats.keep}）`, keywords: "keep picks 保留", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("keep"); } },
      { id: "filter:reject", group: "篩選", label: `僅顯示淘汰（${stats.reject}）`, keywords: "reject 淘汰", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("reject"); } },
      { id: "smart:burst", group: "智慧集合", label: "智慧集合：僅顯示連拍照片", keywords: "burst smart 連拍", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("burst"); } },
      { id: "smart:pair", group: "智慧集合", label: "智慧集合：僅顯示 RAW + JPEG 配對", keywords: "raw jpeg pair 配對", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("pair"); } },
      { id: "smart:rated", group: "智慧集合", label: "智慧集合：已評等照片（1–5 星）", keywords: "rated stars 星等", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("rated"); } },
      { id: "smart:ai-best", group: "智慧集合", label: "智慧集合：AI 推薦最佳照片", keywords: "ai best recommended 推薦", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("ai-best"); } },
    ];

    const themeCommands: CommandItem[] = (Object.entries(themeLabels) as [Theme, string][]).map(([nextTheme, label]) => ({
      id: `theme:${nextTheme}`,
      group: "主題",
      label: `切換主題：${label}`,
      subtitle: theme === nextTheme ? "目前使用" : undefined,
      keywords: `theme appearance ${nextTheme} ${label} 主題 外觀`,
      onSelect: () => { setTheme(nextTheme); notify(`已切換至「${label}」主題`); },
    }));

    const recentCommands: CommandItem[] = recentLibraries.map((entry) => ({
      id: `recent:${entry.path}`,
      group: "最近開啟的圖庫",
      label: entry.name,
      subtitle: `${entry.reviewedCount} / ${entry.totalCount} · ${entry.path}`,
      keywords: `recent library folder ${entry.name} ${entry.path} 最近`,
      onSelect: () => { setSettings(false); void scan(entry.path); },
    }));

    return [...actions, ...filters, ...themeCommands, ...recentCommands];
  }, [
    analyzingAi,
    assistanceByPath.size,
    burstGroups.length,
    collapseBursts,
    comparisonPhotos.length,
    current,
    filmstripOpen,
    photos.length,
    recentLibraries,
    root,
    scanning,
    settings,
    shortcuts,
    showClipping,
    showFocusPeaking,
    stats.all,
    stats.keep,
    stats.reject,
    stats.unreviewed,
    theme,
    toggleCollapseBursts,
    toggleFilmstrip,
  ]);

  usePhotoKeyboard({
    editingShortcut,
    setEditingShortcut,
    shortcuts,
    setShortcuts,
    setShortcutStatus,
    settings,
    onCloseSettings: closeSettings,
    commandPaletteOpen: commandPaletteOpen || aiBatchDialogOpen || copyPicksOpen,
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
    <main className="app" data-theme={theme} data-view={view} data-advanced-filters-open={showAdvancedFilters || undefined} aria-busy={scanning || undefined}>
      <div className="ambient-backdrop" aria-hidden="true" />
      <AppHeader
        root={root}
        scanning={scanning}
        externalChanges={externalChanges}
        onChooseFolder={() => void choose()}
        onRefreshLibrary={() => void scan(root)}
        onOpenCommandPalette={() => setCommandPaletteOpen(true)}
        onOpenSettings={openSettings}
      />

      {scanProgress && <ScanProgressDialog progress={scanProgress} />}

      {photos.length > 0 && (
        <>
          <LibraryToolbar
            filter={filter}
            stats={stats}
            reviewed={reviewed}
            showAdvancedFilters={showAdvancedFilters}
            burstGroupCount={burstGroups.length}
            collapseBursts={collapseBursts}
            search={search}
            sortBy={sortBy}
            onFilterChange={setFilter}
            onToggleAdvancedFilters={() => setShowAdvancedFilters((shown) => !shown)}
            onToggleCollapseBursts={toggleCollapseBursts}
            onSearchChange={setSearch}
            onSortChange={setSortBy}
          />

          {showAdvancedFilters && (
            <AdvancedFilters
              value={advancedFilter}
              photos={photos}
              analyzingAi={analyzingAi}
              aiAnalyzedCount={assistanceByPath.size}
              aiBestCount={aiBestPhotos.length}
              onChange={setAdvancedFilter}
              onReset={() => setAdvancedFilter(emptyAdvancedFilter)}
              onSmartCollection={applySmartCollection}
              onRunAiAnalysis={() => void runAssistance()}
              onOpenAiBatchApply={() => setAiBatchDialogOpen(true)}
              onAddAiBestToComparison={addAiBestToComparison}
            />
          )}

          {resumeOffer && !settings && (
            <ResumeSessionBanner
              photoName={resumeOffer.photoName}
              activeFilter={resumeOffer.activeFilter}
              reviewedCount={resumeOffer.reviewedCount}
              totalCount={resumeOffer.totalCount}
              onResume={handleResumeLastPosition}
              onDismiss={() => setResumeOffer(null)}
            />
          )}

          {thumbnailProgress && !thumbnailProgress.done && !settings && (
            <ThumbnailWarmupBar progress={thumbnailProgress} />
          )}

          {aiAnalysisProgress && !aiAnalysisProgress.done && !settings && (
            <AiAnalysisBar progress={aiAnalysisProgress} />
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
              onOpenCopyPicks={() => { setCopyPicksResult(null); setCopyPicksOpen(true); }}
              onOpenExportSettings={openSettings}
              onDismiss={() => setReviewCompleteDismissed(true)}
            />
          )}
        </>
      )}

      {settings ? (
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
          onOpenCopyPicks={() => { setCopyPicksResult(null); setCopyPicksOpen(true); }}
          onSyncInplaceXmp={() => void syncInplaceXmp()}
          onImportDecisions={(source) => void importExternalDecisions(source)}
          onExport={(format) => void exportLibrary(format)}
        />
      ) : !photos.length ? (
        <EmptyLibraryState
          root={root}
          scanning={scanning}
          shortcuts={shortcuts}
          recentLibraries={recentLibraries}
          onChooseFolder={() => void choose()}
          onOpenRecent={(path) => void scan(path)}
          onRemoveRecent={removeRecentLibrary}
        />
      ) : (
        <>
          {view === "grid" ? (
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
                interacting={loupeInteracting}
                filmstripOpen={filmstripOpen}
                showClipping={showClipping}
                showFocusPeaking={showFocusPeaking}
                activeFaceIndex={activeFaceIndex}
                stageRef={loupeStageRef}
                onStartPan={startLoupePan}
                onMovePan={moveLoupePan}
                onEndPan={endLoupePan}
                onNudgePan={nudgeLoupePan}
                onScale={updateLoupeScale}
                onSetNativeScale={setLoupeNativeScale}
                onReset={() => { resetLoupe(); setActiveFaceIndex(-1); }}
                onToggleFilmstrip={toggleFilmstrip}
                onToggleClipping={() => setShowClipping((on) => !on)}
                onToggleFocusPeaking={() => setShowFocusPeaking((on) => !on)}
                onFocusFace={focusFace}
                onRememberRatio={rememberRatio}
                onAddBurstToComparison={addBurstToComparison}
                onMarkBurstBest={() => void markBurstBest()}
                onRestoreHistory={restoreHistory}
                onColorLabel={(color) => void applyColorLabel(color)}
                onSaveNote={(relativePath, note) => void savePhotoNote(relativePath, note)}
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
            <section className="empty">
              <h1>{view === "compare" ? "至少加入兩張照片才能比較" : "沒有符合篩選的照片"}</h1>
              <p>{view === "compare" ? `回到圖庫，以 ${shortcutLabel(shortcuts["compare-toggle"])} 將照片放入比較清單。` : "調整篩選條件或搜尋文字，繼續檢視圖庫。"}</p>
            </section>
          )}

          {showReviewHint && (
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
            selectionLength={selectedItems.length}
            comparison={comparison}
            saving={saving}
            shortcuts={shortcuts}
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

      <CommandPalette
        open={commandPaletteOpen}
        commands={commandPaletteItems}
        onClose={() => setCommandPaletteOpen(false)}
      />

      <AiBatchApplyDialog
        open={aiBatchDialogOpen}
        photos={photos}
        assistanceByPath={assistanceByPath}
        saving={saving}
        onApply={(plan) => void applyAiBatchPlan(plan)}
        onClose={() => setAiBatchDialogOpen(false)}
      />

      <CopyPicksDialog
        open={copyPicksOpen}
        photos={photos}
        visiblePhotos={visible}
        copying={copyingPicks}
        progress={copyPicksProgress}
        lastResult={copyPicksResult}
        onStartCopy={(params) => void startCopyPicks(params)}
        onClose={() => setCopyPicksOpen(false)}
      />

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
          <span role="status">{toast.message}</span>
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
