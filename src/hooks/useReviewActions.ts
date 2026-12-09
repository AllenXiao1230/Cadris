import { useCallback, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type { AiBatchPlan } from "../components/gallery/AiBatchApplyDialog";
import { colorLabels, labels } from "../lib/constants";
import { ratingLabel } from "../lib/format";
import { buildLibraryItems } from "../lib/library";
import { tauriApi } from "../lib/tauriApi";
import type {
  BurstInfo,
  ColorLabel,
  Decision,
  DecisionHistoryEntry,
  LastAction,
  LibraryItem,
  Photo,
} from "../types/photo";

const MAX_UNDO_HISTORY = 50;

type UseReviewActionsOptions = {
  root: string;
  photos: Photo[];
  setPhotos: Dispatch<SetStateAction<Photo[]>>;
  selectedPhotos: Photo[];
  currentItem: LibraryItem | undefined;
  current: Photo | undefined;
  currentBurst: BurstInfo | undefined;
  comparisonPhotos: Photo[];
  filter: "all" | Decision;
  autoAdvance: boolean;
  autoSyncXmp: boolean;
  showReviewHint: boolean;
  dismissReviewHint: () => void;
  nativeTagSystem: string;
  saving: boolean;
  setSaving: Dispatch<SetStateAction<boolean>>;
  lastAction: LastAction | null;
  setUndoStack: Dispatch<SetStateAction<LastAction[]>>;
  setBurstBestFrames: Dispatch<SetStateAction<Map<string, string>>>;
  setDecisionHistory: Dispatch<SetStateAction<DecisionHistoryEntry[]>>;
  setAiBatchDialogOpen: Dispatch<SetStateAction<boolean>>;
  libraryGenerationRef: MutableRefObject<number>;
  setStatus: (message: string) => void;
  notify: (message: string, undo?: boolean) => void;
  move: (by: number) => void;
};

export function useReviewActions({
  root,
  photos,
  setPhotos,
  selectedPhotos,
  currentItem,
  current,
  currentBurst,
  comparisonPhotos,
  filter,
  autoAdvance,
  autoSyncXmp,
  showReviewHint,
  dismissReviewHint,
  nativeTagSystem,
  saving,
  setSaving,
  lastAction,
  setUndoStack,
  setBurstBestFrames,
  setDecisionHistory,
  setAiBatchDialogOpen,
  libraryGenerationRef,
  setStatus,
  notify,
  move,
}: UseReviewActionsOptions) {
  const maybeAutoSyncXmp = useCallback(
    (relativePaths: string[]) => {
      if (!autoSyncXmp || !root || !relativePaths.length) return;
      void tauriApi.syncXmpSidecars(root, relativePaths).catch(() => undefined);
    },
    [autoSyncXmp, root],
  );

  async function decision(value: Decision, fromShortcut = false) {
    const targets = selectedPhotos.length
      ? selectedPhotos
      : currentItem?.kind === "pair"
        ? currentItem.photos
        : current
          ? [current]
          : [];
    if (!root || !targets.length || saving || targets.every((photo) => photo.decision === value)) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      const result = await tauriApi.saveDecisionsBatch(root, targetPathList, value);
      if (libraryGenerationRef.current !== libGen) return;
      const targetPaths = new Set(targetPathList);
      setPhotos((all) =>
        all.map((item) => (targetPaths.has(item.relativePath) ? { ...item, decision: value } : item)),
      );
      const action: LastAction = {
        photos: targets.map((photo) => ({
          relativePath: photo.relativePath,
          name: photo.name,
          before: photo.decision,
        })),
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
    const targets = selectedPhotos.length
      ? selectedPhotos
      : currentItem?.kind === "pair"
        ? currentItem.photos
        : current
          ? [current]
          : [];
    if (!root || !targets.length || saving || targets.every((photo) => photo.rating === value)) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      await tauriApi.saveRatingsBatch(root, targetPathList, value);
      if (libraryGenerationRef.current !== libGen) return;
      const targetPaths = new Set(targetPathList);
      setPhotos((all) =>
        all.map((item) => (targetPaths.has(item.relativePath) ? { ...item, rating: value } : item)),
      );
      const action: LastAction = {
        photos: targets.map((photo) => ({
          relativePath: photo.relativePath,
          name: photo.name,
          before: photo.rating,
        })),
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
    const targets = selectedPhotos.length
      ? selectedPhotos
      : currentItem?.kind === "pair"
        ? currentItem.photos
        : current
          ? [current]
          : [];
    if (!root || !targets.length || saving) return;
    const nextColor: ColorLabel = targets.every((photo) => (photo.colorLabel ?? "none") === color)
      ? "none"
      : color;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      await tauriApi.saveColorLabelsBatch(root, targetPathList, nextColor);
      if (libraryGenerationRef.current !== libGen) return;
      const targetPaths = new Set(targetPathList);
      setPhotos((all) =>
        all.map((item) =>
          targetPaths.has(item.relativePath) ? { ...item, colorLabel: nextColor } : item,
        ),
      );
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
    const pairPaths =
      currentItem?.kind === "pair" &&
      currentItem.photos.some((photo) => photo.relativePath === relativePath)
        ? currentItem.photos.map((photo) => photo.relativePath)
        : [relativePath];
    try {
      await Promise.all(pairPaths.map((path) => tauriApi.savePhotoNote(root, path, trimmed)));
      if (libraryGenerationRef.current !== libGen) return;
      const pathSet = new Set(pairPaths);
      setPhotos((all) =>
        all.map((photo) => (pathSet.has(photo.relativePath) ? { ...photo, note: trimmed } : photo)),
      );
      maybeAutoSyncXmp(pairPaths);
      setStatus("已儲存單張備註。");
    } catch {
      if (libraryGenerationRef.current === libGen) setStatus("無法儲存單張備註。");
    }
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

  async function restoreHistory(
    entry: Pick<
      DecisionHistoryEntry,
      "id" | "previousDecision" | "nextDecision" | "previousRating" | "nextRating"
    >,
  ) {
    if (!root || !current || saving) return;
    const libGen = libraryGenerationRef.current;
    const targetPaths =
      currentItem?.kind === "pair"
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
        all.map((photo) =>
          targetSet.has(photo.relativePath)
            ? { ...photo, decision: entry.previousDecision, rating: entry.previousRating }
            : photo,
        ),
      );
      setDecisionHistory((entries) => entries.filter((item) => item.id !== entry.id));
      setUndoStack((stack) =>
        stack.filter((action) => !action.photos.some((photo) => targetSet.has(photo.relativePath))),
      );
      setStatus("已從決策歷程還原此照片。");
    } catch {
      if (libraryGenerationRef.current === libGen) setStatus("無法從決策歷程還原此照片。");
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

  async function undo() {
    if (!root || !lastAction || saving) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const subject =
        lastAction.photos.length > 1 ? `${lastAction.photos.length} 張照片` : lastAction.photos[0].name;
      if (lastAction.field === "decision") {
        const groups = new Map<Decision, string[]>();
        for (const photo of lastAction.photos) {
          const prev = photo.before as Decision;
          const list = groups.get(prev);
          if (list) list.push(photo.relativePath);
          else groups.set(prev, [photo.relativePath]);
        }
        const results = await Promise.all(
          [...groups].map(([prev, relativePaths]) =>
            tauriApi.saveDecisionsBatch(root, relativePaths, prev),
          ),
        );
        if (libraryGenerationRef.current !== libGen) return;
        const before = new Map(
          lastAction.photos.map((photo) => [photo.relativePath, photo.before as Decision]),
        );
        setPhotos((all) =>
          all.map((item) =>
            before.has(item.relativePath) ? { ...item, decision: before.get(item.relativePath)! } : item,
          ),
        );
        setStatus(
          results.some((result) => result.pendingNativeSync)
            ? `已復原 ${subject} 的旗標；${nativeTagSystem}會自動重試同步。`
            : `已復原 ${subject} 的旗標。`,
        );
      } else if (lastAction.field === "colorLabel") {
        const groups = new Map<ColorLabel, string[]>();
        for (const photo of lastAction.photos) {
          const prev = (photo.before as ColorLabel) ?? "none";
          const list = groups.get(prev);
          if (list) list.push(photo.relativePath);
          else groups.set(prev, [photo.relativePath]);
        }
        await Promise.all(
          [...groups].map(([prev, relativePaths]) =>
            tauriApi.saveColorLabelsBatch(root, relativePaths, prev),
          ),
        );
        if (libraryGenerationRef.current !== libGen) return;
        const before = new Map(
          lastAction.photos.map((photo) => [
            photo.relativePath,
            (photo.before as ColorLabel) ?? "none",
          ]),
        );
        setPhotos((all) =>
          all.map((item) =>
            before.has(item.relativePath)
              ? { ...item, colorLabel: before.get(item.relativePath)! }
              : item,
          ),
        );
        setStatus(`已復原 ${subject} 的色彩標籤。`);
      } else {
        const groups = new Map<number, string[]>();
        for (const photo of lastAction.photos) {
          const prev = photo.before as number;
          const list = groups.get(prev);
          if (list) list.push(photo.relativePath);
          else groups.set(prev, [photo.relativePath]);
        }
        await Promise.all(
          [...groups].map(([prev, relativePaths]) =>
            tauriApi.saveRatingsBatch(root, relativePaths, prev),
          ),
        );
        if (libraryGenerationRef.current !== libGen) return;
        const before = new Map(
          lastAction.photos.map((photo) => [photo.relativePath, photo.before as number]),
        );
        setPhotos((all) =>
          all.map((item) =>
            before.has(item.relativePath) ? { ...item, rating: before.get(item.relativePath)! } : item,
          ),
        );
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
        updates.push(
          tauriApi.saveDecisionsBatch(
            root,
            winnerChanges.map((photo) => photo.relativePath),
            "keep",
          ),
        );
      }
      if (loserChanges.length) {
        updates.push(
          tauriApi.saveDecisionsBatch(
            root,
            loserChanges.map((photo) => photo.relativePath),
            "reject",
          ),
        );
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
          ...winnerChanges.map((photo) => ({
            relativePath: photo.relativePath,
            name: photo.name,
            before: photo.decision,
          })),
          ...loserChanges.map((photo) => ({
            relativePath: photo.relativePath,
            name: photo.name,
            before: photo.decision,
          })),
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
        tasks.push(
          tauriApi.saveDecisionsBatch(
            root,
            plan.keepTargets.map((photo) => photo.relativePath),
            "keep",
          ),
        );
      }
      if (plan.rejectTargets.length) {
        tasks.push(
          tauriApi.saveDecisionsBatch(
            root,
            plan.rejectTargets.map((photo) => photo.relativePath),
            "reject",
          ),
        );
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
          ...plan.keepTargets.map((photo) => ({
            relativePath: photo.relativePath,
            name: photo.name,
            before: photo.decision,
          })),
          ...plan.rejectTargets.map((photo) => ({
            relativePath: photo.relativePath,
            name: photo.name,
            before: photo.decision,
          })),
        ],
        field: "decision",
        after: "keep",
      };
      setUndoStack((stack) => [...stack.slice(-(MAX_UNDO_HISTORY - 1)), action]);
      setAiBatchDialogOpen(false);
      setStatus(`已依 AI 建議保留 ${plan.keepTargets.length} 張、淘汰 ${plan.rejectTargets.length} 張。`);
      notify(
        `已套用 AI 建議（保留 ${plan.keepTargets.length} · 淘汰 ${plan.rejectTargets.length}）`,
        true,
      );
    } catch {
      if (libraryGenerationRef.current === libGen) {
        setStatus("無法套用 AI 建議，請確認圖庫可寫入後再試一次。");
      }
    } finally {
      if (libraryGenerationRef.current === libGen) setSaving(false);
    }
  }

  return {
    decision,
    rating,
    applyColorLabel,
    savePhotoNote,
    markBurstBest,
    restoreHistory,
    undo,
    pickComparisonWinner,
    applyAiBatchPlan,
  };
}
