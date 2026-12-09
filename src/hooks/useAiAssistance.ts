import { useCallback, useEffect, useState, type MutableRefObject } from "react";
import { listen } from "@tauri-apps/api/event";
import { tauriApi } from "../lib/tauriApi";
import type {
  AiAnalysisProgress,
  AiDownloadProgress,
  AiModelStatus,
  AssistanceResult,
  Photo,
} from "../types/photo";

type UseAiAssistanceOptions = {
  root: string | null;
  photos: Photo[];
  libraryGenerationRef: MutableRefObject<number>;
  setStatus: (message: string) => void;
};

export function useAiAssistance({
  root,
  photos,
  libraryGenerationRef,
  setStatus,
}: UseAiAssistanceOptions) {
  const [assistance, setAssistance] = useState<Record<string, AssistanceResult>>({});
  const [aiModelStatus, setAiModelStatus] = useState<AiModelStatus | null>(null);
  const [aiDownloadProgress, setAiDownloadProgress] = useState<AiDownloadProgress | null>(null);
  const [aiAnalysisProgress, setAiAnalysisProgress] = useState<AiAnalysisProgress | null>(null);
  const [downloadingAiModels, setDownloadingAiModels] = useState(false);
  const [aiDownloadError, setAiDownloadError] = useState<string | null>(null);
  const [analyzingAi, setAnalyzingAi] = useState(false);

  const refreshAiModelStatus = useCallback(async () => {
    try {
      const next = await tauriApi.aiModelStatus();
      setAiModelStatus(next);
    } catch {
      // Running outside Tauri or AI status unavailable.
    }
  }, []);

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
    void tauriApi.cachedAssistance(root)
      .then((items) => {
        if (cancelled || libraryGenerationRef.current !== generation || !Array.isArray(items) || !items.length) {
          return;
        }
        setAssistance((prev) => (Object.keys(prev).length > 0 ? prev : Object.fromEntries(items.map((item) => [item.relativePath, item]))));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [root, libraryGenerationRef]);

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
    setStatus("正在下載離線 AI 模型（NIMA 美學 + UltraFace 人像對焦 + OCEC 閉眼偵測）…");
    try {
      const next = await tauriApi.downloadAiModels();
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
  }, [downloadingAiModels, setStatus]);

  const deleteAiModels = useCallback(async () => {
    if (downloadingAiModels || analyzingAi) return;
    setAiDownloadError(null);
    try {
      const next = await tauriApi.deleteAiModels();
      setAiModelStatus(next);
      setStatus("已移除離線 AI 模型，後續分析將改用內建本機視覺引擎。");
    } catch (error) {
      const message = typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
      setAiDownloadError(message);
      setStatus(`無法移除離線 AI 模型：${message}`);
    }
  }, [analyzingAi, downloadingAiModels, setStatus]);

  const runAssistance = useCallback(async () => {
    if (!root || !photos.length || analyzingAi) return;
    const generation = libraryGenerationRef.current;
    setAnalyzingAi(true);
    setStatus("正在以本機 AI 引擎分析模糊照片與最佳照片推薦…");
    try {
      const items = await tauriApi.analyzeAssistance(
        root,
        photos.map((photo) => photo.relativePath),
      );
      if (libraryGenerationRef.current !== generation) return;
      setAssistance(Object.fromEntries(items.map((item) => [item.relativePath, item])));
      const blurry = items.filter((item) => item.blurHint).length;
      const best = items.filter((item) => item.recommendedBest).length;
      const engine = items[0]?.engine ?? "local-vision";
      const engineName = engine.startsWith("onnx-") ? `本機 ONNX (${engine.replace("onnx-", "")})` : "本機視覺引擎";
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
  }, [analyzingAi, libraryGenerationRef, photos, root, setStatus]);

  const clearAssistance = useCallback(() => {
    setAssistance({});
    setAiAnalysisProgress(null);
    setAnalyzingAi(false);
  }, []);

  return {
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
  };
}
