import { useCallback, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import type { AiBatchPlan } from "../components/dialogs/AiBatchApplyDialog";
import { colorLabels, labels } from "../lib/constants";
import { ratingLabel } from "../lib/format";
import { buildLibraryItems, type PhotoChange } from "../lib/library";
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
  updatePhotos: (...changes: PhotoChange[]) => void;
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
  updatePhotos,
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

  const targets = selectedPhotos.length ? selectedPhotos : currentItem?.photos ?? [];

  function rememberAction(changed: Photo[], field: LastAction["field"], after: LastAction["after"]) {
    const action: LastAction = {
      photos: changed.map((photo) => ({
        relativePath: photo.relativePath,
        name: photo.name,
        before: photo[field] ?? "none",
      })),
      field,
      after,
    };
    setUndoStack((stack) => [...stack.slice(-(MAX_UNDO_HISTORY - 1)), action]);
  }

  async function decision(value: Decision, fromShortcut = false) {
    if (!root || !targets.length || saving || targets.every((photo) => photo.decision === value)) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      const result = await tauriApi.saveDecisionsBatch(root, targetPathList, value);
      if (libraryGenerationRef.current !== libGen) return;
      updatePhotos({ paths: targetPathList, patch: { decision: value } });
      rememberAction(targets, "decision", value);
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
    if (!root || !targets.length || saving || targets.every((photo) => photo.rating === value)) return;
    const libGen = libraryGenerationRef.current;
    setSaving(true);
    try {
      const targetPathList = targets.map((photo) => photo.relativePath);
      await tauriApi.saveRatingsBatch(root, targetPathList, value);
      if (libraryGenerationRef.current !== libGen) return;
      updatePhotos({ paths: targetPathList, patch: { rating: value } });
      rememberAction(targets, "rating", value);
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

  async function applyColorLabel(color: ColorLabel) {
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
      updatePhotos({ paths: targetPathList, patch: { colorLabel: nextColor } });
      rememberAction(targets, "colorLabel", nextColor);
      maybeAutoSyncXmp(targetPathList);
      const subject = targets.length > 1 ? `${targets.length} 張照片` : targets[0].name;
      setStatus(`${subject} 色彩標籤已設為${colorLabels[nextColor]}。`);
      notify(`色標：${colorLabels[nextColor]}`, true);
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
      updatePhotos({ paths: pairPaths, patch: { note: trimmed } });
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
        await Promise.all([
          tauriApi.saveDecisionsBatch(root, siblingPaths, entry.previousDecision),
          tauriApi.saveRatingsBatch(root, siblingPaths, entry.previousRating),
        ]);
      }
      if (libraryGenerationRef.current !== libGen) return;
      updatePhotos({ paths: targetPaths, patch: { decision: entry.previousDecision, rating: entry.previousRating } });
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
        updatePhotos(...Array.from(groups, ([decision, paths]) => ({ paths, patch: { decision } })));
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
        updatePhotos(...Array.from(groups, ([colorLabel, paths]) => ({ paths, patch: { colorLabel } })));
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
        updatePhotos(...Array.from(groups, ([rating, paths]) => ({ paths, patch: { rating } })));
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

  async function saveMixedDecisions(keep: Photo[], reject: Photo[]) {
    const generation = libraryGenerationRef.current;
    const keepPaths = keep.map((photo) => photo.relativePath);
    const rejectPaths = reject.map((photo) => photo.relativePath);
    await Promise.all([
      keepPaths.length && tauriApi.saveDecisionsBatch(root, keepPaths, "keep"),
      rejectPaths.length && tauriApi.saveDecisionsBatch(root, rejectPaths, "reject"),
    ]);
    if (libraryGenerationRef.current !== generation) return false;
    updatePhotos(
      { paths: keepPaths, patch: { decision: "keep" } },
      { paths: rejectPaths, patch: { decision: "reject" } },
    );
    rememberAction([...keep, ...reject], "decision", "keep");
    return true;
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
      if (!await saveMixedDecisions(winnerChanges, loserChanges)) return;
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
      if (!await saveMixedDecisions(plan.keepTargets, plan.rejectTargets)) return;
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
