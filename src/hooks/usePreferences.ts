import { useCallback, useEffect, useState } from "react";
import { defaultShortcuts } from "../lib/constants";
import {
  loadAiTier,
  loadAutoAdvance,
  loadAutoAnalyzeOnOpen,
  loadAutoSyncXmp,
  loadBurstGapMs,
  loadExternalEditorPath,
  loadGridMode,
  loadGridSize,
  loadPreloadCount,
  loadPreviewProfile,
  loadRawCacheOnly,
  loadRecentLibraries,
  loadShortcuts,
  loadTheme,
  loadVisualSimilarityThreshold,
} from "../lib/preferences";
import { clearThumbnailCache } from "../lib/thumbnailCache";
import type { AiTier, GridMode, PreviewProfile, RecentLibrary, ShortcutMap, Theme } from "../types/photo";

function writeStorage(key: string, value: string) {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Ignore storage quota/privacy mode failures; in-memory preferences remain active.
  }
}

export function usePreferences() {
  const [theme, setTheme] = useState<Theme>(loadTheme);
  const [shortcuts, setShortcuts] = useState<ShortcutMap>(loadShortcuts);
  const [gridSize, setGridSize] = useState(loadGridSize);
  const [gridMode, setGridMode] = useState<GridMode>(loadGridMode);
  const [autoAdvance, setAutoAdvance] = useState(loadAutoAdvance);
  const [burstGapMs, setBurstGapMs] = useState(loadBurstGapMs);
  const [previewProfile, setPreviewProfile] = useState<PreviewProfile>(loadPreviewProfile);
  const [preloadCount, setPreloadCount] = useState(loadPreloadCount);
  const [aiTier, setAiTier] = useState<AiTier>(loadAiTier);
  const [autoAnalyzeOnOpen, setAutoAnalyzeOnOpen] = useState(loadAutoAnalyzeOnOpen);
  const [visualSimilarityThreshold, setVisualSimilarityThreshold] = useState(loadVisualSimilarityThreshold);
  const [rawCacheOnly, setRawCacheOnly] = useState(loadRawCacheOnly);
  const [autoSyncXmp, setAutoSyncXmp] = useState(loadAutoSyncXmp);
  const [externalEditorPath, setExternalEditorPath] = useState(loadExternalEditorPath);
  const [recentLibraries, setRecentLibraries] = useState<RecentLibrary[]>(loadRecentLibraries);
  const [filmstripOpen, setFilmstripOpen] = useState<boolean>(() =>
    typeof window !== "undefined" ? window.innerWidth > 760 : true,
  );
  const [showReviewHint, setShowReviewHint] = useState(() => {
    try {
      return window.localStorage.getItem("cadris.review-hint-dismissed") !== "1";
    } catch {
      return true;
    }
  });

  useEffect(() => { writeStorage("cadris.shortcuts", JSON.stringify(shortcuts)); }, [shortcuts]);
  useEffect(() => { writeStorage("cadris.theme", theme); }, [theme]);
  useEffect(() => { writeStorage("cadris.burst-gap-ms", String(burstGapMs)); }, [burstGapMs]);
  useEffect(() => { writeStorage("cadris.preview-profile", previewProfile); clearThumbnailCache(); }, [previewProfile]);
  useEffect(() => { writeStorage("cadris.preload-count", String(preloadCount)); }, [preloadCount]);
  useEffect(() => { writeStorage("cadris.ai-tier", aiTier); }, [aiTier]);
  useEffect(() => { writeStorage("cadris.auto-analyze-on-open", String(autoAnalyzeOnOpen)); }, [autoAnalyzeOnOpen]);
  useEffect(() => { writeStorage("cadris.visual-similarity-threshold", String(visualSimilarityThreshold)); }, [visualSimilarityThreshold]);
  useEffect(() => { writeStorage("cadris.raw-cache-only", String(rawCacheOnly)); clearThumbnailCache(); }, [rawCacheOnly]);
  useEffect(() => { writeStorage("cadris.auto-sync-xmp", String(autoSyncXmp)); }, [autoSyncXmp]);
  useEffect(() => { writeStorage("cadris.external-editor", externalEditorPath); }, [externalEditorPath]);
  useEffect(() => { writeStorage("cadris.auto-advance", String(autoAdvance)); }, [autoAdvance]);
  useEffect(() => { writeStorage("cadris.grid-size", String(gridSize)); }, [gridSize]);
  useEffect(() => { writeStorage("cadris.grid-mode", gridMode); }, [gridMode]);

  useEffect(() => { writeStorage("cadris.recent-libraries", JSON.stringify(recentLibraries)); }, [recentLibraries]);

  const rememberRecentLibrary = useCallback((path: string, totalCount: number, reviewedCount: number) => {
    if (!path) return;
    const name = path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path;
    setRecentLibraries((current) => {
      const next: RecentLibrary = { path, name, totalCount, reviewedCount, lastOpenedAt: Date.now() };
      return [next, ...current.filter((entry) => entry.path !== path)].slice(0, 10);
    });
  }, []);

  const removeRecentLibrary = useCallback((path: string) => {
    setRecentLibraries((current) => current.filter((entry) => entry.path !== path));
  }, []);

  const toggleFilmstrip = useCallback(() => {
    setFilmstripOpen((open) => !open);
  }, []);

  const dismissReviewHint = useCallback(() => {
    setShowReviewHint(false);
    writeStorage("cadris.review-hint-dismissed", "1");
  }, []);

  const resetDefaultShortcuts = useCallback(() => {
    setShortcuts(defaultShortcuts);
  }, []);

  return {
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
    setFilmstripOpen,
    toggleFilmstrip,
    showReviewHint,
    dismissReviewHint,
  };
}
