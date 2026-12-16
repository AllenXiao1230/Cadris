import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { tauriApi } from "../lib/tauriApi";
import type {
  AiDownloadProgress,
  Photo,
  SemanticIndexProgress,
  SemanticModelStatus,
  SemanticSearchMatch,
  StackMode,
  VisualSimilarityCluster,
} from "../types/photo";

type UseSemanticSearchOptions = {
  root: string;
  photos: Photo[];
  search: string;
  stackMode: StackMode;
  visualSimilarityThreshold: number;
  notify: (message: string) => void;
};

export function useSemanticSearch({
  root,
  photos,
  search,
  stackMode,
  visualSimilarityThreshold,
  notify,
}: UseSemanticSearchOptions) {
  const [semanticModelStatus, setSemanticModelStatus] = useState<SemanticModelStatus | null>(null);
  const [semanticDownloadProgress, setSemanticDownloadProgress] = useState<AiDownloadProgress | null>(null);
  const [downloadingSemantic, setDownloadingSemantic] = useState(false);
  const [semanticError, setSemanticError] = useState<string | null>(null);
  const [semanticIndexProgress, setSemanticIndexProgress] = useState<SemanticIndexProgress | null>(null);
  const [indexingSemantic, setIndexingSemantic] = useState(false);
  const [semanticIndexedCount, setSemanticIndexedCount] = useState(0);
  const [semanticLegacyCount, setSemanticLegacyCount] = useState(0);
  const [semanticMode, setSemanticMode] = useState(false);
  const [semanticMatches, setSemanticMatches] = useState<SemanticSearchMatch[] | null>(null);
  const [searchingSemantic, setSearchingSemantic] = useState(false);
  const [visualClusters, setVisualClusters] = useState<VisualSimilarityCluster[]>([]);
  const [clusteringVisual, setClusteringVisual] = useState(false);
  const [similarSource, setSimilarSource] = useState<{ relativePath: string; name: string } | null>(null);
  const [similarMatches, setSimilarMatches] = useState<SemanticSearchMatch[] | null>(null);
  const [findingSimilar, setFindingSimilar] = useState(false);
  const searchRunIdRef = useRef(0);
  const indexRunIdRef = useRef(0);
  const clusterRunIdRef = useRef(0);
  const similarRunIdRef = useRef(0);

  const refreshSemanticModelStatus = useCallback(async () => {
    try {
      const status = await tauriApi.semanticModelStatus();
      setSemanticModelStatus(status);
    } catch {
      // Browser/mock fallback
    }
  }, []);

  const refreshSemanticIndexCount = useCallback(async (targetRoot = root) => {
    if (!targetRoot) return;
    const id = indexRunIdRef.current;
    try {
      const [count, legacyCount] = await Promise.all([
        tauriApi.semanticIndexCount(targetRoot).catch(() => 0),
        tauriApi.semanticLegacyIndexCount(targetRoot).catch(() => 0),
      ]);
      if (indexRunIdRef.current === id) {
        setSemanticIndexedCount(count);
        setSemanticLegacyCount(legacyCount);
      }
    } catch {
      // Ignore in mock environments
    }
  }, [root]);

  useEffect(() => {
    void refreshSemanticModelStatus();
  }, [refreshSemanticModelStatus]);

  useEffect(() => {
    const id = ++indexRunIdRef.current;
    clusterRunIdRef.current += 1;
    similarRunIdRef.current += 1;
    setIndexingSemantic(false);
    setSemanticIndexProgress(null);
    setSemanticIndexedCount(0);
    setSemanticLegacyCount(0);
    setSemanticMatches(null);
    setVisualClusters([]);
    setClusteringVisual(false);
    setSimilarSource(null);
    setSimilarMatches(null);
    setFindingSimilar(false);
    if (!root) {
      setSemanticMode(false);
      return;
    }
    void Promise.all([
      tauriApi.semanticIndexCount(root).catch(() => 0),
      tauriApi.semanticLegacyIndexCount(root).catch(() => 0),
    ]).then(([count, legacyCount]) => {
      if (indexRunIdRef.current === id) {
        setSemanticIndexedCount(count);
        setSemanticLegacyCount(legacyCount);
      }
    });
  }, [root]);

  useEffect(() => {
    let active = true;
    const cleanups: (() => void)[] = [];
    listen<AiDownloadProgress>("cadris://semantic-download-progress", (event) => {
      if (!active) return;
      setSemanticDownloadProgress(event.payload.done ? null : event.payload);
    })
      .then((fn) => { if (active) cleanups.push(fn); else fn(); })
      .catch(() => {});

    listen<SemanticIndexProgress>("cadris://semantic-index-progress", (event) => {
      if (!active || event.payload.root !== root) return;
      if (event.payload.done) {
        setSemanticIndexProgress(null);
        setSemanticIndexedCount(event.payload.indexed);
      } else {
        setSemanticIndexProgress(event.payload);
      }
    })
      .then((fn) => { if (active) cleanups.push(fn); else fn(); })
      .catch(() => {});

    return () => {
      active = false;
      cleanups.forEach((fn) => fn());
    };
  }, [root]);

  useEffect(() => {
    if (!semanticMode || !root || !search.trim()) {
      setSemanticMatches(null);
      setSearchingSemantic(false);
      return;
    }
    const runId = ++searchRunIdRef.current;
    setSearchingSemantic(true);
    const timer = window.setTimeout(async () => {
      try {
        const matches = await tauriApi.semanticSearchLibrary(root, search.trim(), 250);
        if (searchRunIdRef.current === runId) {
          setSemanticMatches(matches);
        }
      } catch (error) {
        if (searchRunIdRef.current === runId) {
          setSemanticMatches([]);
          notify(String(error));
        }
      } finally {
        if (searchRunIdRef.current === runId) {
          setSearchingSemantic(false);
        }
      }
    }, 220);
    return () => {
      window.clearTimeout(timer);
      searchRunIdRef.current += 1;
    };
  }, [semanticMode, root, search, notify]);

  // Compute visual similarity clusters whenever semantic vectors exist and visual stacking (or batch dialog) needs them.
  useEffect(() => {
    if (!root || semanticIndexedCount < 2) {
      setVisualClusters([]);
      setClusteringVisual(false);
      return;
    }
    const runId = ++clusterRunIdRef.current;
    const delayMs = stackMode === "visual" ? 60 : 120;
    setClusteringVisual(true);
    const timer = window.setTimeout(async () => {
      try {
        const clusters = await tauriApi.clusterVisualSimilarity(root, visualSimilarityThreshold);
        if (clusterRunIdRef.current === runId) {
          setVisualClusters(Array.isArray(clusters) ? clusters : []);
        }
      } catch {
        if (clusterRunIdRef.current === runId) {
          setVisualClusters([]);
        }
      } finally {
        if (clusterRunIdRef.current === runId) {
          setClusteringVisual(false);
        }
      }
    }, delayMs);
    return () => {
      window.clearTimeout(timer);
      clusterRunIdRef.current += 1;
    };
  }, [root, semanticIndexedCount, stackMode, visualSimilarityThreshold]);

  const downloadSemanticModels = useCallback(async () => {
    if (downloadingSemantic) return;
    setDownloadingSemantic(true);
    setSemanticError(null);
    try {
      const status = await tauriApi.downloadSemanticModels();
      setSemanticModelStatus(status);
      notify("已完成離線語意搜尋模型（SigLIP 2）下載與驗證");
    } catch (error) {
      const message = String(error);
      setSemanticError(message);
      notify(`下載語意模型失敗：${message}`);
    } finally {
      setDownloadingSemantic(false);
      setSemanticDownloadProgress(null);
    }
  }, [downloadingSemantic, notify]);

  const deleteSemanticModels = useCallback(async () => {
    try {
      const status = await tauriApi.deleteSemanticModels();
      setSemanticModelStatus(status);
      setSemanticMode(false);
      setSemanticMatches(null);
      setVisualClusters([]);
      setSimilarSource(null);
      setSimilarMatches(null);
      notify("已移除離線語意搜尋模型");
    } catch (error) {
      notify(String(error));
    }
  }, [notify]);

  const indexSemanticLibrary = useCallback(async () => {
    if (!root || !photos.length || indexingSemantic) return;
    const id = ++indexRunIdRef.current;
    setIndexingSemantic(true);
    setSemanticError(null);
    try {
      const result = await tauriApi.indexSemanticLibrary(
        root,
        photos.map((photo) => photo.relativePath),
      );
      if (indexRunIdRef.current !== id) return;
      setSemanticIndexedCount(result.indexedCount);
      setSemanticLegacyCount(0);
      notify(
        result.newlyComputed > 0
          ? `SigLIP 2 語意索引完成：共 ${result.indexedCount} 張（本次新編碼 ${result.newlyComputed} 張）`
          : `SigLIP 2 語意索引已是最新（共 ${result.indexedCount} 張）`,
      );
    } catch (error) {
      const message = String(error);
      if (indexRunIdRef.current !== id) return;
      setSemanticError(message);
      notify(`建立語意索引失敗：${message}`);
    } finally {
      if (indexRunIdRef.current === id) {
        setIndexingSemantic(false);
        setSemanticIndexProgress(null);
      }
    }
  }, [root, photos, indexingSemantic, notify]);

  const findSimilarToPhoto = useCallback(async (photo: Photo) => {
    if (!root) return;
    if (semanticIndexedCount < 1) {
      notify("尚未建立 SigLIP 2 語意向量索引，請先執行「AI 分析」或至設定建立語意索引。");
      return;
    }
    const runId = ++similarRunIdRef.current;
    setFindingSimilar(true);
    try {
      const matches = await tauriApi.findSimilarPhotos(root, photo.relativePath, 120, 0.55);
      if (similarRunIdRef.current !== runId) return;
      const list = Array.isArray(matches) ? matches : [];
      setSimilarSource({ relativePath: photo.relativePath, name: photo.name });
      setSimilarMatches([{ relativePath: photo.relativePath, score: 1 }, ...list]);
      notify(
        list.length > 0
          ? `已找出 ${list.length} 張與 ${photo.name} 視覺相似的照片（按 Esc 返回）`
          : `沒有找到與 ${photo.name} 高度相似的其他照片`,
      );
    } catch (error) {
      if (similarRunIdRef.current === runId) {
        notify(String(error));
      }
    } finally {
      if (similarRunIdRef.current === runId) {
        setFindingSimilar(false);
      }
    }
  }, [root, semanticIndexedCount, notify]);

  const clearSimilarSearch = useCallback(() => {
    similarRunIdRef.current += 1;
    setSimilarSource(null);
    setSimilarMatches(null);
    setFindingSimilar(false);
  }, []);

  return {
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
    findingSimilar,
    downloadSemanticModels,
    deleteSemanticModels,
    indexSemanticLibrary,
    refreshSemanticIndexCount,
    findSimilarToPhoto,
    clearSimilarSearch,
  };
}
