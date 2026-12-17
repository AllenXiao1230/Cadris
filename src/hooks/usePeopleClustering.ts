import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { tauriApi } from "../lib/tauriApi";
import type {
  AiDownloadProgress,
  AiTier,
  FaceIdModelStatus,
  PersonClusterSummary,
} from "../types/photo";

type UsePeopleClusteringParams = {
  root: string | null;
  aiTier: AiTier;
  onAssistanceChanged?: () => void;
  showToast: (message: string) => void;
};

export function usePeopleClustering({
  root,
  aiTier,
  onAssistanceChanged,
  showToast,
}: UsePeopleClusteringParams) {
  const [faceIdModelStatus, setFaceIdModelStatus] = useState<FaceIdModelStatus | null>(null);
  const [downloadingFaceId, setDownloadingFaceId] = useState(false);
  const [faceIdDownloadProgress, setFaceIdDownloadProgress] = useState<AiDownloadProgress | null>(null);
  const [people, setPeople] = useState<PersonClusterSummary[]>([]);
  const [clusteringPeople, setClusteringPeople] = useState(false);
  const [activePersonId, setActivePersonId] = useState<number | null>(null);
  const rootRef = useRef(root);
  rootRef.current = root;

  const refreshFaceIdModelStatus = useCallback(async () => {
    try {
      const status = await tauriApi.faceIdModelStatus();
      if (status && typeof status === "object" && "installed" in status) {
        setFaceIdModelStatus(status);
        return status;
      }
      return null;
    } catch {
      return null;
    }
  }, []);

  const refreshPeople = useCallback(async (targetRoot?: string | null) => {
    const libraryRoot = targetRoot ?? rootRef.current;
    if (!libraryRoot) {
      setPeople([]);
      setActivePersonId(null);
      return [];
    }
    try {
      const list = await tauriApi.listLibraryPeople(libraryRoot);
      const safeList = Array.isArray(list) ? list : [];
      if (rootRef.current === libraryRoot) {
        setPeople(safeList);
      }
      return safeList;
    } catch {
      return [];
    }
  }, []);

  useEffect(() => {
    void refreshFaceIdModelStatus();
  }, [refreshFaceIdModelStatus]);

  useEffect(() => {
    setActivePersonId(null);
    void refreshPeople(root);
  }, [root, refreshPeople]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    listen<AiDownloadProgress>("cadris://face-id-download-progress", (event) => {
      if (!active) return;
      setFaceIdDownloadProgress(event.payload.done ? null : event.payload);
    })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const downloadFaceIdModel = useCallback(async () => {
    if (downloadingFaceId) return;
    setDownloadingFaceId(true);
    try {
      const status = await tauriApi.downloadFaceIdModel();
      setFaceIdModelStatus(status);
      showToast("已完成人物辨識模型（ArcFace MobileFaceNet）下載與校驗");
    } catch (error) {
      showToast(`人物辨識模型下載失敗：${String(error)}`);
    } finally {
      setDownloadingFaceId(false);
      setFaceIdDownloadProgress(null);
    }
  }, [downloadingFaceId, showToast]);

  const deleteFaceIdModel = useCallback(async () => {
    try {
      const status = await tauriApi.deleteFaceIdModel();
      setFaceIdModelStatus(status);
      showToast("已移除本機人物辨識模型");
    } catch (error) {
      showToast(`無法刪除人物辨識模型：${String(error)}`);
    }
  }, [showToast]);

  const runClusterPeople = useCallback(
    async (threshold?: number) => {
      if (!root || clusteringPeople) return;
      setClusteringPeople(true);
      try {
        const result = await tauriApi.clusterLibraryPeople(root, aiTier, threshold);
        if (rootRef.current !== root) return;
        const safePeople = Array.isArray(result?.people) ? result.people : [];
        setPeople(safePeople);
        onAssistanceChanged?.();
        if (!result || result.totalFaces === 0) {
          showToast("目前尚未偵測到人臉，請先執行一次 AI 品質分析");
        } else {
          showToast(
            `人物聚類完成：共 ${safePeople.length} 位人物（${result.totalFaces} 張人臉）`,
          );
        }
      } catch (error) {
        showToast(`人物聚類失敗：${String(error)}`);
      } finally {
        setClusteringPeople(false);
      }
    },
    [aiTier, clusteringPeople, onAssistanceChanged, root, showToast],
  );

  const renamePerson = useCallback(
    async (personId: number, name: string) => {
      if (!root) return;
      try {
        const list = await tauriApi.updatePersonCluster({ root, personId, name });
        if (Array.isArray(list)) setPeople(list);
        onAssistanceChanged?.();
      } catch (error) {
        showToast(`更新人物名稱失敗：${String(error)}`);
      }
    },
    [onAssistanceChanged, root, showToast],
  );

  const togglePersonVip = useCallback(
    async (personId: number, isVip: boolean) => {
      if (!root) return;
      try {
        const list = await tauriApi.updatePersonCluster({ root, personId, isVip });
        if (Array.isArray(list)) setPeople(list);
        onAssistanceChanged?.();
        showToast(isVip ? "已設為 VIP 主角（優先對焦與跳臉，自動忽略路人閉眼）" : "已取消 VIP 標記");
      } catch (error) {
        showToast(`更新 VIP 狀態失敗：${String(error)}`);
      }
    },
    [onAssistanceChanged, root, showToast],
  );

  const mergePeople = useCallback(
    async (targetId: number, sourceIds: number[]) => {
      if (!root || sourceIds.length === 0) return;
      try {
        const list = await tauriApi.mergePersonClusters(root, targetId, sourceIds);
        if (Array.isArray(list)) setPeople(list);
        if (activePersonId !== null && sourceIds.includes(activePersonId)) {
          setActivePersonId(targetId);
        }
        onAssistanceChanged?.();
        showToast("已合併選取的人物群組");
      } catch (error) {
        showToast(`合併人物群組失敗：${String(error)}`);
      }
    },
    [activePersonId, onAssistanceChanged, root, showToast],
  );

  return {
    faceIdModelStatus,
    downloadingFaceId,
    faceIdDownloadProgress,
    people,
    clusteringPeople,
    activePersonId,
    setActivePersonId,
    refreshFaceIdModelStatus,
    refreshPeople,
    downloadFaceIdModel,
    deleteFaceIdModel,
    runClusterPeople,
    renamePerson,
    togglePersonVip,
    mergePeople,
  };
}
