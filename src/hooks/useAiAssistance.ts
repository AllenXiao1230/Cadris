import { useCallback, useEffect, useState, type MutableRefObject } from "react";
import { listen } from "@tauri-apps/api/event";
import { tauriApi } from "../lib/tauriApi";
import type {
  AiAnalysisProgress,
  AiDownloadProgress,
  AiModelStatus,
  AiTier,
  AssistanceResult,
  Photo,
} from "../types/photo";

type UseAiAssistanceOptions = {
  root: string | null;
  aiTier: AiTier;
  photos: Photo[];
  libraryGenerationRef: MutableRefObject<number>;
  setStatus: (message: string) => void;
  onSemanticSynced?: () => void;
};

function indexAssistance(items: AssistanceResult[]) {
  const byPath = new Map<string, AssistanceResult>();
  for (const item of items) byPath.set(item.relativePath, item);
  return byPath;
}

export function useAiAssistance({
  root,
  aiTier,
  photos,
  libraryGenerationRef,
  setStatus,
  onSemanticSynced,
}: UseAiAssistanceOptions) {
  const [assistanceByPath, setAssistance] = useState(() => new Map<string, AssistanceResult>());
  const [aiModelStatus, setAiModelStatus] = useState<AiModelStatus | null>(null);
  const [aiDownloadProgress, setAiDownloadProgress] = useState<AiDownloadProgress | null>(null);
  const [aiAnalysisProgress, setAiAnalysisProgress] = useState<AiAnalysisProgress | null>(null);
  const [downloadingAiModels, setDownloadingAiModels] = useState(false);
  const [aiDownloadError, setAiDownloadError] = useState<string | null>(null);
  const [analyzingAi, setAnalyzingAi] = useState(false);

  const refreshAiModelStatus = useCallback(async () => {
    try {
      const next = await tauriApi.aiModelStatus(aiTier);
      setAiModelStatus(next);
    } catch {
      // Running outside Tauri or AI status unavailable.
    }
  }, [aiTier]);

  useEffect(() => {
    void refreshAiModelStatus();
  }, [refreshAiModelStatus]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<AiDownloadProgress>("cadris://ai-download-progress", (event) => {
      if (!active) return;
      setAiDownloadProgress(event.payload.done ? null : event.payload);
    })
      .then((dispose) => {
        if (active) unlisten = dispose;
        else dispose();
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!root) return;
    const generation = libraryGenerationRef.current;
    let cancelled = false;
    // Results from another tier use different models, so never mix them with the selected tier.
    setAssistance(new Map());
    void tauriApi.cachedAssistance(root, aiTier)
      .then((items) => {
        if (cancelled || libraryGenerationRef.current !== generation || !Array.isArray(items) || !items.length) {
          return;
        }
        setAssistance((prev) => prev.size ? prev : indexAssistance(items));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [root, aiTier, libraryGenerationRef]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<AiAnalysisProgress>("cadris://ai-analysis-progress", (event) => {
      if (!active) return;
      if (root && event.payload.root === root) {
        setAiAnalysisProgress(event.payload.done ? null : event.payload);
      }
    })
      .then((dispose) => {
        if (active) unlisten = dispose;
        else dispose();
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, [root]);

  const downloadAiModels = useCallback(async () => {
    if (downloadingAiModels) return;
    setDownloadingAiModels(true);
    setAiDownloadError(null);
    setStatus(
      aiTier === "pro"
        ? "正在下載專業高階 AI 模型（CLIP-IQA+ 畫質 + SCRFD-10G 人臉眼部 + OCEC-L 閉眼偵測，約 176 MB）…"
        : "正在下載離線 AI 模型（NIMA 美學 + UltraFace 人像對焦 + OCEC 閉眼偵測）…",
    );
    try {
      const next = await tauriApi.downloadAiModels(aiTier);
      setAiModelStatus(next);
      setAiDownloadProgress(null);
      setAiDownloadError(null);
      setStatus(`已完成下載離線 AI 模型，將使用 ${next.accelerator} 本機推論。`);
    } catch (error) {
      setAiDownloadProgress(null);
      const message = typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
      setAiDownloadError(message);
      setStatus(`無法下載離線 AI 模型：${message}`);
    } finally {
      setDownloadingAiModels(false);
    }
  }, [aiTier, downloadingAiModels, setStatus]);

  const deleteAiModels = useCallback(async () => {
    if (downloadingAiModels || analyzingAi) return;
    setAiDownloadError(null);
    try {
      const next = await tauriApi.deleteAiModels(aiTier);
      setAiModelStatus(next);
      setStatus("已移除離線 AI 模型，後續分析將改用內建本機視覺引擎。");
    } catch (error) {
      const message = typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
      setAiDownloadError(message);
      setStatus(`無法移除離線 AI 模型：${message}`);
    }
  }, [aiTier, analyzingAi, downloadingAiModels, setStatus]);

  const runAssistance = useCallback(async () => {
    if (!root || !photos.length || analyzingAi) return;
    const generation = libraryGenerationRef.current;
    setAnalyzingAi(true);
    setStatus("正在以本機 AI 引擎分析模糊照片與最佳照片推薦…");
    try {
      const items = await tauriApi.analyzeAssistance(
        root,
        photos.map((photo) => photo.relativePath),
        aiTier,
        true,
      );
      if (libraryGenerationRef.current !== generation) return;
      setAssistance(indexAssistance(items));
      onSemanticSynced?.();
      let blurry = 0;
      let best = 0;
      for (const item of items) {
        if (item.blurHint) blurry++;
        if (item.recommendedBest) best++;
      }
      const engine = items[0]?.engine ?? "local-vision";
      const engineName = engine.startsWith("onnx-") ? `本機 ONNX (${engine.replace("onnx-", "")})` : "本機視覺引擎";
      if (items[0]?.failedCacheWrites) {
        setStatus(`分析結果可用，但有 ${items[0].failedCacheWrites} 筆快取寫入失敗。請檢查磁碟後重新分析。`);
        return;
      }
      setStatus(`AI 分析完成（${engineName}）：推薦最佳 ${best} 張、疑似模糊 ${blurry} 張，僅供參考且不會自動修改旗標。`);
    } catch (error) {
      if (libraryGenerationRef.current === generation) {
        setStatus(`無法完成 AI 分析：${String(error)}`);
      }
    } finally {
      if (libraryGenerationRef.current === generation) {
        setAnalyzingAi(false);
        setAiAnalysisProgress(null);
      }
    }
  }, [aiTier, analyzingAi, libraryGenerationRef, onSemanticSynced, photos, root, setStatus]);

  const clearAssistance = useCallback(() => {
    setAssistance(new Map());
    setAiAnalysisProgress(null);
    setAnalyzingAi(false);
  }, []);

  const reloadCachedAssistance = useCallback(async () => {
    if (!root) return;
    const generation = libraryGenerationRef.current;
    try {
      const items = await tauriApi.cachedAssistance(root, aiTier);
      if (libraryGenerationRef.current !== generation || !Array.isArray(items)) return;
      if (items.length > 0) {
        setAssistance(indexAssistance(items));
      }
    } catch {
      // Ignore reload failure outside Tauri.
    }
  }, [aiTier, libraryGenerationRef, root]);

  return {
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
  };
}
