import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  defaultIngestConfig,
  loadIngestPresets,
  loadLastIngestConfig,
  saveIngestPresets,
  saveLastIngestConfig,
} from "../lib/ingestPresets";
import { tauriApi } from "../lib/tauriApi";
import type {
  ClockSyncCompareResult,
  IngestConfig,
  IngestJobResult,
  IngestPlanRequest,
  IngestPlanSummary,
  IngestPreset,
  IngestProgressEvent,
  IngestScanResult,
  IngestSourceInput,
  IngestVolume,
} from "../types/ingest";

type UseIngestOptions = {
  active: boolean;
  notify: (message: string, undo?: boolean) => void;
  onEnterCullWorkspace: () => void;
  onOpenLibraryFolder: (folder: string) => Promise<void>;
};

export function useIngest({
  active,
  notify,
  onEnterCullWorkspace,
  onOpenLibraryFolder,
}: UseIngestOptions) {
  const [volumes, setVolumes] = useState<IngestVolume[]>([]);
  const [loadingVolumes, setLoadingVolumes] = useState(false);
  const [sources, setSources] = useState<IngestSourceInput[]>([]);
  const [selectedSourceIds, setSelectedSourceIds] = useState<string[]>([]);
  const [cameraOffsets, setCameraOffsets] = useState<Record<string, number>>({});
  const [config, setConfig] = useState<IngestConfig>(() => loadLastIngestConfig());
  const [presets, setPresets] = useState<IngestPreset[]>(() => loadIngestPresets());

  const [scanningSources, setScanningSources] = useState(false);
  const [scanResult, setScanResult] = useState<IngestScanResult | null>(null);
  const [planning, setPlanning] = useState(false);
  const [planSummary, setPlanSummary] = useState<IngestPlanSummary | null>(null);
  const [planError, setPlanError] = useState<string | null>(null);

  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<IngestProgressEvent | null>(null);
  const [lastResult, setLastResult] = useState<IngestJobResult | null>(null);
  const [ejectedIds, setEjectedIds] = useState<string[]>([]);

  const previewTimerRef = useRef<number | null>(null);
  const previewGenRef = useRef(0);

  // Persist last used config automatically.
  useEffect(() => {
    saveLastIngestConfig(config);
  }, [config]);

  // Listen to backend ingest progress events globally (works even when dialog is minimized to BackgroundActivity).
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<IngestProgressEvent>("cadris://ingest-progress", (event) => {
      if (!active) return;
      setProgress(event.payload);
      if (event.payload.done) {
        setRunning(false);
      }
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    }).catch(() => {
      /* Non-Tauri test environment */
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const refreshVolumes = useCallback(async () => {
    setLoadingVolumes(true);
    try {
      const raw = await tauriApi.listIngestVolumes();
      const detected = Array.isArray(raw) ? raw : [];
      setVolumes(detected);
      setSources((prev) => {
        const existingByPath = new Map(prev.map((item) => [item.path, item]));
        const manualSources = prev.filter((item) => item.id.startsWith("manual:"));
        const detectedSources: IngestSourceInput[] = detected.map((vol) => {
          const prevMatch = existingByPath.get(vol.path);
          return {
            id: vol.id,
            label: prevMatch?.label || vol.name,
            path: vol.path,
            removable: vol.removable,
            offsetSeconds: prevMatch?.offsetSeconds ?? 0,
          };
        });
        return [...detectedSources, ...manualSources];
      });
      setSelectedSourceIds((prev) => {
        if (prev.length > 0) {
          const validIds = new Set(detected.map((v) => v.id));
          const kept = prev.filter((id) => id.startsWith("manual:") || validIds.has(id));
          if (kept.length > 0) return kept;
        }
        // Auto-select detected cards that have DCIM (or all detected removable cards).
        const dcimCards = detected.filter((v) => v.hasDcim).map((v) => v.id);
        return dcimCards.length > 0 ? dcimCards : detected.map((v) => v.id);
      });
    } catch (error) {
      notify(`偵測記憶卡失敗：${String(error)}`);
    } finally {
      setLoadingVolumes(false);
    }
  }, [notify]);

  // Automatically detect removable media when entering the Backup workspace while idle.
  const wasActiveRef = useRef(false);
  useEffect(() => {
    if (active && !wasActiveRef.current && !running) {
      void refreshVolumes();
    }
    wasActiveRef.current = active;
  }, [active, refreshVolumes, running]);

  const activeSources = useMemo(
    () => sources.filter((src) => selectedSourceIds.includes(src.id)),
    [selectedSourceIds, sources],
  );

  const toggleSourceSelection = useCallback((id: string) => {
    setSelectedSourceIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  }, []);

  const addManualFolderSource = useCallback(async () => {
    try {
      const picked = await open({
        directory: true,
        multiple: true,
        title: "加入記憶卡或來源照片資料夾",
      });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      const addedIds: string[] = [];
      setSources((prev) => {
        const next = [...prev];
        for (const path of paths) {
          if (!path || next.some((item) => item.path === path)) continue;
          const baseName = path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path;
          const id = `manual:${path}`;
          addedIds.push(id);
          next.push({
            id,
            label: baseName,
            path,
            removable: false,
            offsetSeconds: 0,
          });
        }
        return next;
      });
      if (addedIds.length > 0) {
        setSelectedSourceIds((prev) => Array.from(new Set([...prev, ...addedIds])));
      }
    } catch {
      /* Dialog cancelled */
    }
  }, []);

  const removeManualSource = useCallback((id: string) => {
    setSources((prev) => prev.filter((item) => item.id !== id));
    setSelectedSourceIds((prev) => prev.filter((item) => item !== id));
  }, []);

  const setSourceOffset = useCallback((sourceId: string, offsetSeconds: number) => {
    setSources((prev) =>
      prev.map((src) =>
        src.id === sourceId ? { ...src, offsetSeconds: Math.trunc(offsetSeconds) || 0 } : src,
      ),
    );
  }, []);

  const setCameraOffset = useCallback((cameraKey: string, offsetSeconds: number) => {
    setCameraOffsets((prev) => {
      const value = Math.trunc(offsetSeconds) || 0;
      const next = { ...prev };
      if (value === 0) delete next[cameraKey];
      else next[cameraKey] = value;
      return next;
    });
  }, []);

  const scanActiveSources = useCallback(async () => {
    if (activeSources.length === 0) {
      setScanResult(null);
      setPlanSummary(null);
      setPlanError(null);
      return;
    }
    setScanningSources(true);
    setPlanError(null);
    try {
      const res = await tauriApi.scanIngestSources(activeSources);
      setScanResult(res);
    } catch (error) {
      setScanResult(null);
      setPlanSummary(null);
      setPlanError(String(error));
    } finally {
      setScanningSources(false);
    }
  }, [activeSources]);

  // Auto-rescan whenever active source paths change while Backup workspace is active & idle.
  const activeSourceSignature = useMemo(
    () => activeSources.map((s) => s.path).join("|"),
    [activeSources],
  );
  useEffect(() => {
    if (!active || running) return;
    if (!activeSourceSignature) {
      setScanResult(null);
      setPlanSummary(null);
      return;
    }
    void scanActiveSources();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeSourceSignature, active]);

  // Debounced live Dry-Run plan preview whenever config, offsets, or scan result changes.
  useEffect(() => {
    if (!active || running || !scanResult || !config.primaryDestination.trim()) {
      if (!config.primaryDestination.trim()) {
        setPlanSummary(null);
      }
      return;
    }
    if (previewTimerRef.current) {
      window.clearTimeout(previewTimerRef.current);
    }
    const gen = ++previewGenRef.current;
    previewTimerRef.current = window.setTimeout(() => {
      const req: IngestPlanRequest = {
        scanId: scanResult.scanId,
        sources: activeSources,
        cameraOffsets,
        primaryDestination: config.primaryDestination.trim(),
        secondaryDestination: config.secondaryDestination.trim() || null,
        includeVideos: config.includeVideos,
        includeSidecars: config.includeSidecars,
        renameMode: config.renameMode,
        customTemplate: config.customTemplate,
        prefix: config.prefix,
        jobName: config.jobName,
        seqDigits: config.seqDigits,
        startSeq: config.startSeq,
        continueSeqFromLedger: config.continueSeqFromLedger,
        extCase: config.extCase,
        folderMode: config.folderMode,
        customFolderTemplate: config.customFolderTemplate,
        skipDuplicates: config.skipDuplicates,
        verifyMode: config.verifyMode,
        hddSerialWrite: config.hddSerialWrite,
        autoEject: config.autoEject,
      };
      setPlanning(true);
      setPlanError(null);
      void tauriApi
        .previewIngestPlan(req)
        .then((summary) => {
          if (previewGenRef.current !== gen) return;
          setPlanSummary(summary);
        })
        .catch((error) => {
          if (previewGenRef.current !== gen) return;
          setPlanSummary(null);
          setPlanError(String(error));
        })
        .finally(() => {
          if (previewGenRef.current === gen) setPlanning(false);
        });
    }, 180);

    return () => {
      if (previewTimerRef.current) window.clearTimeout(previewTimerRef.current);
    };
  }, [active, activeSources, cameraOffsets, config, running, scanResult]);

  const chooseDestination = useCallback(async (role: "primary" | "secondary") => {
    try {
      const picked = await open({
        directory: true,
        multiple: false,
        title: role === "primary" ? "選擇主備份目的地資料夾" : "選擇副備份目的地資料夾（選配）",
      });
      if (typeof picked === "string") {
        setConfig((prev) =>
          role === "primary"
            ? { ...prev, primaryDestination: picked }
            : { ...prev, secondaryDestination: picked },
        );
      }
    } catch {
      /* Cancelled */
    }
  }, []);

  const compareReferenceShots = useCallback(async (): Promise<ClockSyncCompareResult | null> => {
    try {
      const fileA = await open({
        multiple: false,
        title: "步驟 1/2：選擇【基準相機 A】拍攝的對時參考照",
      });
      if (typeof fileA !== "string") return null;
      const fileB = await open({
        multiple: false,
        title: "步驟 2/2：選擇【待校正相機 B】同時間拍攝的對時參考照",
      });
      if (typeof fileB !== "string") return null;
      const result = await tauriApi.compareClockSyncShots(fileA, fileB);
      return result;
    } catch (error) {
      notify(`計算參考照時差失敗：${String(error)}`);
      return null;
    }
  }, [notify]);

  const startIngest = useCallback(async () => {
    if (!planSummary) {
      notify("請先選擇來源記憶卡與主目的地資料夾");
      return;
    }
    const invalidSpace = planSummary.spaces.find((s) => !s.sufficient);
    if (invalidSpace) {
      notify(invalidSpace.error || "目的地磁碟空間不足");
      return;
    }
    if (planSummary.toCopyCount === 0) {
      notify("所有檔案皆已備份或去重略過，無須重複拷貝");
      return;
    }
    setRunning(true);
    setLastResult(null);
    setEjectedIds([]);
    setProgress(null);
    try {
      const result = await tauriApi.startIngestJob(planSummary.planId);
      setLastResult(result);
      setEjectedIds(result.autoEjectedSources);
      if (result.cancelled) {
        notify("已取消多卡備份並清理未完成暫存檔");
      } else if (result.failedEntries.length > 0) {
        notify(
          `備份完成，但有 ${result.failedEntries.length} 筆目的地寫入失敗，請檢查或補傳`,
        );
      } else {
        notify(
          `多卡備份完成：已校驗 ${result.verifiedFiles} 檔` +
            (result.autoEjectedSources.length > 0
              ? `，並已安全退出 ${result.autoEjectedSources.length} 張卡`
              : ""),
        );
      }
    } catch (error) {
      notify(`多卡備份失敗：${String(error)}`);
    } finally {
      setRunning(false);
    }
  }, [notify, planSummary]);

  const retryFailed = useCallback(async () => {
    if (!lastResult || lastResult.failedEntries.length === 0) return;
    setRunning(true);
    try {
      const updated = await tauriApi.retryFailedIngest(lastResult.jobId);
      setLastResult(updated);
      if (updated.failedEntries.length === 0) {
        notify("失敗目的地已全數補傳並校驗通過！");
      } else {
        notify(`補傳完成，仍有 ${updated.failedEntries.length} 筆失敗項目`);
      }
    } catch (error) {
      notify(`補傳失敗：${String(error)}`);
    } finally {
      setRunning(false);
    }
  }, [lastResult, notify]);

  const cancelIngest = useCallback(async () => {
    try {
      await tauriApi.cancelIngestJob();
      notify("正在安全取消備份並清理暫存檔…");
    } catch {
      /* Ignore */
    }
  }, [notify]);

  const ejectCard = useCallback(
    async (sourceId: string) => {
      const target = sources.find((s) => s.id === sourceId);
      if (!target) return;
      try {
        const message = await tauriApi.ejectIngestVolume(target.path);
        setEjectedIds((prev) => Array.from(new Set([...prev, sourceId])));
        notify(message);
        void refreshVolumes();
      } catch (error) {
        notify(String(error));
      }
    },
    [notify, refreshVolumes, sources],
  );

  const exportReport = useCallback(
    async (format: "mhl" | "markdown") => {
      if (!lastResult) return;
      try {
        const ext = format === "mhl" ? "mhl" : "md";
        const defaultName = `cadris-ingest-${lastResult.jobId}.${ext}`;
        const outputPath = await save({
          title: format === "mhl" ? "匯出 ASC MHL 雜湊校驗清單" : "匯出 Markdown 備份交接報告",
          defaultPath: defaultName,
          filters: [
            {
              name: format === "mhl" ? "ASC MHL" : "Markdown",
              extensions: [ext],
            },
          ],
        });
        if (!outputPath) return;
        const res = await tauriApi.exportIngestReport(format, outputPath, lastResult.jobId);
        notify(
          `已匯出 ${format === "mhl" ? "ASC MHL" : "Markdown"} 備份報表（${res.entryCount} 筆）`,
        );
      } catch (error) {
        notify(`匯出備份報表失敗：${String(error)}`);
      }
    },
    [lastResult, notify],
  );

  const saveCurrentAsPreset = useCallback(
    (name: string) => {
      const trimmed = name.trim();
      if (!trimmed) return;
      const entry: IngestPreset = {
        id: `preset-${Date.now()}`,
        name: trimmed,
        config: { ...config },
      };
      setPresets((prev) => {
        const next = [entry, ...prev.filter((p) => p.name !== trimmed)].slice(0, 20);
        saveIngestPresets(next);
        return next;
      });
      notify(`已儲存備份預設集「${trimmed}」`);
    },
    [config, notify],
  );

  const applyPreset = useCallback(
    (presetId: string) => {
      const found = presets.find((p) => p.id === presetId);
      if (!found) return;
      setConfig({ ...defaultIngestConfig, ...found.config });
      notify(`已套用預設集「${found.name}」`);
    },
    [notify, presets],
  );

  const deletePreset = useCallback((presetId: string) => {
    setPresets((prev) => {
      const next = prev.filter((p) => p.id !== presetId);
      saveIngestPresets(next);
      return next;
    });
  }, []);

  const openPrimaryAndStartCulling = useCallback(async () => {
    const target = lastResult?.primaryDestination || config.primaryDestination.trim();
    if (!target) return;
    onEnterCullWorkspace();
    await onOpenLibraryFolder(target);
  }, [config.primaryDestination, lastResult, onEnterCullWorkspace, onOpenLibraryFolder]);

  return {
    volumes,
    loadingVolumes,
    refreshVolumes,
    sources,
    selectedSourceIds,
    activeSources,
    toggleSourceSelection,
    addManualFolderSource,
    removeManualSource,
    setSourceOffset,
    cameraOffsets,
    setCameraOffset,
    compareReferenceShots,
    config,
    setConfig,
    chooseDestination,
    presets,
    saveCurrentAsPreset,
    applyPreset,
    deletePreset,
    scanningSources,
    scanResult,
    scanActiveSources,
    planning,
    planSummary,
    planError,
    running,
    progress,
    lastResult,
    ejectedIds,
    startIngest,
    retryFailed,
    cancelIngest,
    ejectCard,
    exportReport,
    openPrimaryAndStartCulling,
  };
}
