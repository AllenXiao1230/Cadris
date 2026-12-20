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
import { excludedFileKeys, localDate, selection, sourceScope, togglePairs } from "../lib/ingestTree";
import { tauriApi } from "../lib/tauriApi";
import type {
  ClockSyncCompareResult,
  IngestBrowseFile,
  DestinationRole,
  IngestConfig,
  IngestJobResult,
  IngestPlanRequest,
  PendingIngest,
  RecoveryPreview,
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

function clockOffset(value: number) {
  // Keep invalid or overflowing numeric input out of calendar and IPC calculations.
  return Number.isFinite(value) ? Math.max(-3155760000, Math.min(3155760000, Math.trunc(value))) : 0;
}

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
  const [scan, setScan] = useState<{ key: string; result: IngestScanResult } | null>(null);
  const [planRevision, setPlanRevision] = useState(0);
  const [planning, setPlanning] = useState(false);
  const [preview, setPreview] = useState<{ request: IngestPlanRequest; summary: IngestPlanSummary } | null>(null);
  const [planError, setPlanError] = useState<string | null>(null);

  const [viewMode, setViewMode] = useState<"setup" | "activity">("setup");
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<IngestProgressEvent | null>(null);
  const [lastResult, setLastResult] = useState<IngestJobResult | null>(null);
  const [checkingEject, setCheckingEject] = useState(false);
  const [ejectedIds, setEjectedIds] = useState<string[]>([]);

  const showingActivity = running || (lastResult !== null && viewMode === "activity");
  const [dateMode, setDateMode] = useState<"all" | "today" | "date">("all");
  const [specificDate, setSpecificDate] = useState(() => localDate());
  const [today, setToday] = useState(() => localDate());
  useEffect(() => {
    if (dateMode !== "today" || showingActivity) return;
    const refresh = () => setToday(localDate());
    refresh();
    const timer = window.setInterval(refresh, 30000);
    window.addEventListener("focus", refresh);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", refresh);
    };
  }, [dateMode, showingActivity]);
  const date = dateMode === "all" ? "" : dateMode === "today" ? today : specificDate;
  const [activeSourceView, setActiveSourceView] = useState("");
  const [sourceCwd, setSourceCwd] = useState("");
  const [activeDestRole, setActiveDestRole] = useState<DestinationRole>("primary");
  const [destCwd, setDestCwd] = useState("");
  const [viewStyle, setViewStyle] = useState<"list" | "grid">("list");
  const [panel, setPanel] = useState<"rules" | "results" | "recovery" | "history" | null>(null);
  const [pending, setPending] = useState<PendingIngest[]>([]);
  const [pendingError, setPendingError] = useState("");
  const [recovering, setRecovering] = useState<PendingIngest | null>(null);
  const [checkingRecovery, setCheckingRecovery] = useState(false);
  const [recoveryError, setRecoveryError] = useState("");
  const [recovery, setRecovery] = useState<RecoveryPreview | null>(null);
  const [resumedJob, setResumedJob] = useState<PendingIngest | null>(null);
  const pendingGen = useRef(0);
  const refreshPending = useCallback(async () => {
    const gen = ++pendingGen.current;
    try {
      const list = await tauriApi.listPendingIngests();
      if (gen !== pendingGen.current) return;
      setPending(Array.isArray(list) ? list : []);
      setPendingError("");
    } catch (e) {
      if (gen === pendingGen.current) setPendingError(String(e));
    }
  }, []);
  useEffect(() => {
    if (!running) void refreshPending();
  }, [active, running, refreshPending]);
  const [showAllDestFolders, setShowAllDestFolders] = useState(false);
  const resumed = showingActivity ? resumedJob : null;
  const destination = resumed && lastResult ? lastResult : config;
  const destRoot = ((activeDestRole === "primary" ? destination.primaryDestination : destination.secondaryDestination) ?? "").trim();
  useEffect(() => {
    setDestCwd("");
    setShowAllDestFolders(false);
  }, [activeDestRole, destRoot, date]);
  const volumeGen = useRef(0);
  const jobActive = useRef(false);
  const activeSession = useRef(active);
  useEffect(() => { activeSession.current = active; }, [active]);
  const [creatingFolder, setCreatingFolder] = useState(false);

  // Persist last used config automatically.
  useEffect(() => {
    saveLastIngestConfig(config);
  }, [config]);

  // Keep progress across workspaces. Only the final IPC response unlocks the next job.
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<IngestProgressEvent>("cadris://ingest-progress", (event) => {
      if (!active || !jobActive.current) return;
      setProgress(event.payload);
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
    const generation = ++volumeGen.current;
    setLoadingVolumes(true);
    try {
      const raw = await tauriApi.listIngestVolumes();
      if (volumeGen.current !== generation) return;
      const detected = Array.isArray(raw) ? raw : [];
      setVolumes(detected);
      setSources((prev) => {
        const existingById = new Map(prev.map((item) => [item.id, item]));
        const manualSources = prev.filter((item) => item.id.startsWith("manual:"));
        const detectedSources: IngestSourceInput[] = detected.map((vol) => {
          const prevMatch = existingById.get(vol.id);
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
      if (!("__TAURI_INTERNALS__" in window)) return;
      notify(`偵測記憶卡失敗：${String(error)}`);
    } finally {
      if (volumeGen.current === generation) setLoadingVolumes(false);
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
      const added = Array.from(new Set(paths)).filter(path => path && !sources.some(s => s.path === path)).map(path => ({
        id: 'manual:' + path,
        label: path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path,
        path, removable: false, offsetSeconds: 0,
      }));
      setSources(prev => [...prev, ...added.filter(item => !prev.some(s => s.path === item.path))]);
      setSelectedSourceIds(prev => Array.from(new Set([...prev, ...added.map(s => s.id)])));
    } catch (error) {
      notify('加入來源失敗：' + String(error));
    }
  }, [sources, notify]);

  const removeManualSource = useCallback((id: string) => {
    setSources((prev) => prev.filter((item) => item.id !== id));
    setSelectedSourceIds((prev) => prev.filter((item) => item !== id));
  }, []);

  const setSourceOffset = useCallback((sourceId: string, offsetSeconds: number) => {
    setSources((prev) =>
      prev.map((src) =>
        src.id === sourceId ? { ...src, offsetSeconds: clockOffset(offsetSeconds) } : src,
      ),
    );
  }, []);

  const setCameraOffset = useCallback((cameraKey: string, offsetSeconds: number) => {
    setCameraOffsets((prev) => {
      const value = clockOffset(offsetSeconds);
      const next = { ...prev };
      if (value === 0) delete next[cameraKey];
      else next[cameraKey] = value;
      return next;
    });
  }, []);

  // Clock offsets affect the plan only, so they must not trigger another full card scan.
  const sourceKey = JSON.stringify(activeSources.map(({ id, path, label, removable }) =>
    ({ id, path, label, removable, offsetSeconds: 0 })));
  const scanResult = scan?.key === sourceKey ? scan.result : null;
  useEffect(() => {
    if (!active || showingActivity || loadingVolumes) return;
    let current = true;
    setScan(null);
    setPreview(null);
    setPlanError(null);
    setScanningSources(sourceKey !== "[]");
    if (sourceKey === "[]") return;
    void tauriApi.scanIngestSources(JSON.parse(sourceKey)).then(result => {
      if (current) setScan({ key: sourceKey, result });
    }).catch(error => {
      if (current) setPlanError(String(error));
    }).finally(() => {
      if (current) setScanningSources(false);
    });
    return () => { current = false; };
  }, [active, showingActivity, loadingVolumes, sourceKey]);

  const scope = useMemo(() => sourceScope(scanResult?.files ?? [], activeSources, cameraOffsets, config, date),
    [scanResult, activeSources, cameraOffsets, config.includeVideos, config.includeSidecars, date]);
  const [excludedPairs, setExcludedPairs] = useState(() => new Set<string>());
  const excludedKeys = useMemo(() => excludedFileKeys(scope.visible, excludedPairs), [scope, excludedPairs]);
  useEffect(() => {
    setExcludedPairs(new Set());
  }, [date, sourceKey]);
  const selected = useMemo(() => selection(scope.visible, excludedKeys), [scope, excludedKeys]);
  const partial = Boolean(scope.mediaExcluded || scope.otherDates || selected.count < scope.visible.length);
  const toggleSelection = useCallback((files: IngestBrowseFile[]) => {
    setExcludedPairs(prev => togglePairs(files, prev));
  }, []);

  const request = useMemo<IngestPlanRequest | null>(() => {
    if (!active || showingActivity || loadingVolumes || scanningSources || !scanResult || !config.primaryDestination.trim()) return null;
    return {
      scanId: scanResult.scanId,
      dateFilter: date ? { mode: "specificDate", date } : { mode: "all" },
      excludedKeys: [...excludedKeys],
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
      autoEject: !partial && config.verifyMode === "readBack" && config.autoEject,
    };
  }, [active, showingActivity, loadingVolumes, scanningSources, scanResult, activeSources, cameraOffsets, config, partial, date, excludedKeys, planRevision]);

  // A preview is valid only for the exact inputs that produced it, including during debounce.
  const planSummary = preview?.request === request ? preview.summary : null;
  useEffect(() => {
    setPlanning(Boolean(request));
    if (!request) return;
    let current = true;
    setPlanError(null);
    const timer = window.setTimeout(() => {
      void tauriApi.previewIngestPlan(request).then(summary => {
        if (current) setPreview({ request, summary });
      }).catch(error => {
        if (current) setPlanError(String(error));
      }).finally(() => {
        if (current) setPlanning(false);
      });
    }, 180);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [request]);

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
    if (jobActive.current || creatingFolder) return;
    if (!planSummary || planSummary.totalConsidered !== selected.count) {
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
    jobActive.current = true;
    setRunning(true);
    setViewMode("activity");
    setPanel(null);
    setResumedJob(null);
    setLastResult(null);
    setEjectedIds([]);
    setProgress(null);
    try {
      const result = await tauriApi.startIngestJob(planSummary.planId);
      setLastResult(result);
      setEjectedIds(result.autoEjectedSources);
      if (result.autoEjectedSources.length) void refreshVolumes();
      if (result.cancelled) {
        notify("已取消備份，可從「未完成批次」檢查並續傳");
      } else if (result.warnings.length) {
        notify(result.warnings.join("、"));
      } else if (result.failedEntries.length > 0) {
        notify(
          `備份完成，但有 ${result.failedEntries.length} 筆目的地寫入失敗，請檢查或補傳`,
        );
      } else {
        notify(
          `多卡備份完成：已回讀校驗 ${result.verifiedFiles} 檔` +
            (result.autoEjectedSources.length > 0
              ? `，並已安全退出 ${result.autoEjectedSources.length} 張卡`
              : ""),
        );
      }
    } catch (error) {
      setPlanRevision(n => n + 1);
      notify(`多卡備份失敗：${String(error)}`);
    } finally {
      jobActive.current = false;
      setRunning(false);
    }
  }, [creatingFolder, notify, planSummary, refreshVolumes, selected.count]);

  const retryFailed = useCallback(async () => {
    if (jobActive.current || creatingFolder || running || !lastResult || lastResult.cancelled || lastResult.failedEntries.length === 0) return;
    jobActive.current = true;
    setRunning(true);
    setViewMode("activity");
    setPanel(null);
    setProgress(null);
    try {
      const updated = await tauriApi.retryFailedIngest(lastResult.jobId);
      setLastResult(updated);
      if (updated.failedEntries.length === 0) {
        notify(updated.warnings.join("、") || "已補傳，請查看各目的地的校驗結果");
      } else {
        notify(`補傳完成，仍有 ${updated.failedEntries.length} 筆失敗項目`);
      }
    } catch (error) {
      notify(`補傳失敗：${String(error)}`);
    } finally {
      jobActive.current = false;
      setRunning(false);
    }
  }, [creatingFolder, lastResult, notify, running]);

  const inspectJob = useCallback(async (job: PendingIngest) => {
    if (jobActive.current) return;
    jobActive.current = true;
    setRecovering(job);
    setCheckingRecovery(true);
    setRecovery(null);
    setRecoveryError("");
    try {
      const result = await tauriApi.previewIngestRecovery(job.jobId);
      if (result.jobId !== job.jobId) throw Error("批次已變動，請重新檢查");
      setRecovery(result);
    } catch (e) {
      setRecoveryError(String(e));
    } finally {
      jobActive.current = false;
      setCheckingRecovery(false);
    }
  }, []);

  const forgetJob = useCallback(async (jobId: string) => {
    if (jobActive.current) return;
    jobActive.current = true;
    setCheckingRecovery(true);
    setRecoveryError("");
    try {
      await tauriApi.forgetPendingIngest(jobId);
      setRecovering(null);
      setRecovery(null);
      if (lastResult?.jobId === jobId) {
        setLastResult(null);
        setResumedJob(null);
        setViewMode("setup");
      }
      await refreshPending();
    } catch (e) {
      setRecoveryError(String(e));
    } finally {
      jobActive.current = false;
      setCheckingRecovery(false);
    }
  }, [lastResult, refreshPending]);

  const resumeJob = useCallback(async () => {
    if (jobActive.current || !recovering || !recovery?.canResume || recovering.jobId !== recovery.jobId) return;
    jobActive.current = true;
    setResumedJob(recovering);
    setLastResult(null);
    setProgress(null);
    setEjectedIds([]);
    setRunning(true);
    setPanel(null);
    setViewMode("activity");
    try {
      const result = await tauriApi.resumeIngestJob(recovery.jobId, recovery.token);
      setLastResult(result);
      setActiveDestRole("primary");
      setDestCwd("");
      setRecovery(null);
      setRecovering(null);
      if (activeSession.current) setPanel("results");
      notify(result.cancelled ? "續傳已取消，未完成批次已保留" :
        result.failedEntries.length || result.warnings.length ? "續傳仍有未解決項目，請檢查結果" : "已核實備份並完成續傳");
    } catch (e) {
      setViewMode("setup");
      setResumedJob(null);
      setRecoveryError(String(e));
      setRecovery(null);
      if (activeSession.current) setPanel("recovery");
      else notify(String(e));
    } finally {
      jobActive.current = false;
      setRunning(false);
    }
  }, [recovery, recovering, notify]);

  const cancelIngest = useCallback(async () => {
    try {
      await tauriApi.cancelIngestJob();
      notify("正在安全取消備份並清理暫存檔…");
    } catch {
      /* Ignore */
    }
  }, [notify]);

  const ejectCard = useCallback(
    async (sourceId: string, confirmPartial = false) => {
      const target = sources.find((s) => s.id === sourceId);
      if (!target || !lastResult || running || jobActive.current || ejectedIds.includes(sourceId) || (!lastResult.safeToEjectSources.includes(sourceId)
        && !(confirmPartial && lastResult.partialVerifiedSources[sourceId] > 0))) return;
      jobActive.current = true;
      setCheckingEject(true);
      try {
        notify("正在重新核對來源與備份副本，完成後才會退卡。");
        const message = await tauriApi.ejectIngestVolume(lastResult.jobId, sourceId, confirmPartial);
        setEjectedIds((prev) => Array.from(new Set([...prev, sourceId])));
        notify(message);
        void refreshVolumes();
      } catch (error) {
        notify(String(error));
      } finally {
        setCheckingEject(false);
        jobActive.current = false;
      }
    },
    [lastResult, notify, refreshVolumes, sources, running, ejectedIds],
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
    planning,
    planSummary: running && !lastResult && !resumed ? preview?.summary ?? null : planSummary,
    pending, pendingError, refreshPending, recovering, checkingRecovery, setCheckingRecovery, recovery, recoveryError,
    inspectJob, resumeJob, forgetJob, resumed,
    backToPending: () => { setRecovery(null); setRecovering(null); setRecoveryError(""); },
    creatingFolder, setCreatingFolder, refreshPlan: () => setPlanRevision(n => n + 1),
    date, dateMode, setDateMode, specificDate, setSpecificDate, scope, selected, partial, excludedKeys, toggleSelection,
    activeSourceView, setActiveSourceView, sourceCwd, setSourceCwd,
    activeDestRole, setActiveDestRole, destCwd, setDestCwd, destRoot,
    showAllDestFolders, setShowAllDestFolders, viewStyle, setViewStyle, panel, setPanel,
    planError,
    running,
    showingActivity,
    setViewMode,
    progress,
    lastResult,
    checkingEject,
    ejectedIds,
    startIngest,
    retryFailed,
    cancelIngest,
    ejectCard,
    exportReport,
    openPrimaryAndStartCulling,
  };
}

export type IngestModel = ReturnType<typeof useIngest>;
