import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { tauriApi } from "../lib/tauriApi";
import type {
  AiDownloadProgress,
  Photo,
  SemanticIndexProgress,
  SemanticModelStatus,
  SemanticSearchMatch,
} from "../types/photo";

type UseSemanticSearchOptions = {
  root: string;
  photos: Photo[];
  search: string;
  notify: (message: string) => void;
};

export function useSemanticSearch({ root, photos, search, notify }: UseSemanticSearchOptions) {
  const [semanticModelStatus, setSemanticModelStatus] = useState<SemanticModelStatus | null>(null);
  const [semanticDownloadProgress, setSemanticDownloadProgress] = useState<AiDownloadProgress | null>(null);
  const [downloadingSemantic, setDownloadingSemantic] = useState(false);
  const [semanticError, setSemanticError] = useState<string | null>(null);
  const [semanticIndexProgress, setSemanticIndexProgress] = useState<SemanticIndexProgress | null>(null);
  const [indexingSemantic, setIndexingSemantic] = useState(false);
  const [semanticIndexedCount, setSemanticIndexedCount] = useState(0);
  const [semanticMode, setSemanticMode] = useState(false);
  const [semanticMatches, setSemanticMatches] = useState<SemanticSearchMatch[] | null>(null);
  const [searchingSemantic, setSearchingSemantic] = useState(false);
  const searchRunIdRef = useRef(0);

  const refreshSemanticModelStatus = useCallback(async () => {
    try {
      const status = await tauriApi.semanticModelStatus();
      setSemanticModelStatus(status);
    } catch {
      // Browser/mock fallback
    }
  }, []);

  const refreshSemanticIndexCount = useCallback(async (targetRoot: string) => {
    if (!targetRoot) {
      setSemanticIndexedCount(0);
      return;
    }
    try {
      const count = await tauriApi.semanticIndexCount(targetRoot);
      setSemanticIndexedCount(count);
    } catch {
      setSemanticIndexedCount(0);
    }
  }, []);

  useEffect(() => {
    void refreshSemanticModelStatus();
  }, [refreshSemanticModelStatus]);

  useEffect(() => {
    setSemanticMatches(null);
    if (!root) {
      setSemanticIndexedCount(0);
      setSemanticMode(false);
      return;
    }
    void refreshSemanticIndexCount(root);
  }, [root, refreshSemanticIndexCount]);

  useEffect(() => {
    let active = true;
    const cleanups: (() => void)[] = [];
    listen<AiDownloadProgress>("cadris://semantic-download-progress", (event) => {
      if (!active) return;
      setSemanticDownloadProgress(event.payload.done ? null : event.payload);
    })
      .then((fn) => cleanups.push(fn))
      .catch(() => {});

    listen<SemanticIndexProgress>("cadris://semantic-index-progress", (event) => {
      if (!active) return;
      if (event.payload.done) {
        setSemanticIndexProgress(null);
        setSemanticIndexedCount(event.payload.indexed);
      } else {
        setSemanticIndexProgress(event.payload);
      }
    })
      .then((fn) => cleanups.push(fn))
      .catch(() => {});

    return () => {
      active = false;
      cleanups.forEach((fn) => fn());
    };
  }, []);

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

  const downloadSemanticModels = useCallback(async () => {
    if (downloadingSemantic) return;
    setDownloadingSemantic(true);
    setSemanticError(null);
    try {
      const status = await tauriApi.downloadSemanticModels();
      setSemanticModelStatus(status);
      notify("已完成離線語意搜尋模型（CLIP）下載與驗證");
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
      notify("已移除離線語意搜尋模型");
    } catch (error) {
      notify(String(error));
    }
  }, [notify]);

  const indexSemanticLibrary = useCallback(async () => {
    if (!root || !photos.length || indexingSemantic) return;
    setIndexingSemantic(true);
    setSemanticError(null);
    try {
      const result = await tauriApi.indexSemanticLibrary(
        root,
        photos.map((photo) => photo.relativePath),
      );
      setSemanticIndexedCount(result.indexedCount);
      notify(
        result.newlyComputed > 0
          ? `語意索引完成：共 ${result.indexedCount} 張（本次新編碼 ${result.newlyComputed} 張）`
          : `語意索引已是最新（共 ${result.indexedCount} 張）`,
      );
    } catch (error) {
      const message = String(error);
      setSemanticError(message);
      notify(`建立語意索引失敗：${message}`);
    } finally {
      setIndexingSemantic(false);
      setSemanticIndexProgress(null);
    }
  }, [root, photos, indexingSemantic, notify]);

  return {
    semanticModelStatus,
    semanticDownloadProgress,
    downloadingSemantic,
    semanticError,
    semanticIndexProgress,
    indexingSemantic,
    semanticIndexedCount,
    semanticMode,
    setSemanticMode,
    semanticMatches,
    searchingSemantic,
    downloadSemanticModels,
    deleteSemanticModels,
    indexSemanticLibrary,
  };
}
