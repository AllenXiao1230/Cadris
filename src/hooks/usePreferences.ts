import { useCallback, useEffect, useState } from "react";
import { defaultShortcuts } from "../lib/constants";
import {
  loadAutoAdvance,
  loadBurstGapMs,
  loadGridMode,
  loadGridSize,
  loadPreloadCount,
  loadPreviewProfile,
  loadRawCacheOnly,
  loadShortcuts,
  loadTheme,
} from "../lib/preferences";
import { clearThumbnailCache } from "../lib/thumbnailCache";
import type { GridMode, PreviewProfile, ShortcutMap, Theme } from "../types/photo";

export function usePreferences() {
  const [theme, setTheme] = useState<Theme>(loadTheme);
  const [shortcuts, setShortcuts] = useState<ShortcutMap>(loadShortcuts);
  const [gridSize, setGridSize] = useState(loadGridSize);
  const [gridMode, setGridMode] = useState<GridMode>(loadGridMode);
  const [autoAdvance, setAutoAdvance] = useState(loadAutoAdvance);
  const [burstGapMs, setBurstGapMs] = useState(loadBurstGapMs);
  const [previewProfile, setPreviewProfile] = useState<PreviewProfile>(loadPreviewProfile);
  const [preloadCount, setPreloadCount] = useState(loadPreloadCount);
  const [rawCacheOnly, setRawCacheOnly] = useState(loadRawCacheOnly);
  const [showReviewHint, setShowReviewHint] = useState(() => {
    try {
      return window.localStorage.getItem("cadris.review-hint-dismissed") !== "1";
    } catch {
      return true;
    }
  });

  useEffect(() => { window.localStorage.setItem("cadris.shortcuts", JSON.stringify(shortcuts)); }, [shortcuts]);
  useEffect(() => { window.localStorage.setItem("cadris.theme", theme); }, [theme]);
  useEffect(() => { window.localStorage.setItem("cadris.burst-gap-ms", String(burstGapMs)); }, [burstGapMs]);
  useEffect(() => { window.localStorage.setItem("cadris.preview-profile", previewProfile); clearThumbnailCache(); }, [previewProfile]);
  useEffect(() => { window.localStorage.setItem("cadris.preload-count", String(preloadCount)); }, [preloadCount]);
  useEffect(() => { window.localStorage.setItem("cadris.raw-cache-only", String(rawCacheOnly)); clearThumbnailCache(); }, [rawCacheOnly]);
  useEffect(() => { window.localStorage.setItem("cadris.auto-advance", String(autoAdvance)); }, [autoAdvance]);
  useEffect(() => { window.localStorage.setItem("cadris.grid-size", String(gridSize)); }, [gridSize]);
  useEffect(() => { window.localStorage.setItem("cadris.grid-mode", gridMode); }, [gridMode]);

  const dismissReviewHint = useCallback(() => {
    setShowReviewHint(false);
    window.localStorage.setItem("cadris.review-hint-dismissed", "1");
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
    rawCacheOnly,
    setRawCacheOnly,
    showReviewHint,
    dismissReviewHint,
  };
}
