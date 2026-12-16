import { useDialogFocus } from "../../hooks/useDialogFocus";
import { useMemo, useState } from "react";
import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import { buildLibraryItems } from "../../lib/library";
import type { AssistanceResult, BurstGroup, LibraryItem, Photo } from "../../types/photo";
import { GlassLayer } from "../liquid-glass/glass-layer";

export type AiBatchPlanOptions = {
  keepBest: boolean;
  keepBestPerGroup?: boolean;
  targetKeepEnabled?: boolean;
  targetKeepCount?: number;
  rejectBlurOrBlink: boolean;
  onlyUnreviewed: boolean;
  minSharpness: number;
};

export type AiBatchPlan = {
  keepTargets: Photo[];
  rejectTargets: Photo[];
  skippedReviewed: number;
};

function itemAssistance(
  item: LibraryItem,
  assistanceByPath: Map<string, AssistanceResult>,
): AssistanceResult | undefined {
  return (
    assistanceByPath.get(item.primary.relativePath)
    ?? item.photos.map((photo) => assistanceByPath.get(photo.relativePath)).find(Boolean)
  );
}

export function computeAiBatchPlan(
  photos: Photo[],
  assistanceByPath: Map<string, AssistanceResult>,
  options: AiBatchPlanOptions,
  groups: BurstGroup[] = [],
): AiBatchPlan {
  const items = buildLibraryItems(photos);
  const keepMap = new Map<string, Photo>();
  const rejectMap = new Map<string, Photo>();
  let skippedReviewed = 0;

  const itemByPath = new Map<string, LibraryItem>();
  for (const item of items) {
    for (const photo of item.photos) {
      itemByPath.set(photo.relativePath, item);
    }
  }

  // Pick the highest-scoring non-poor winner inside each similarity/burst group when requested.
  const groupWinnerKeys = new Set<string>();
  if (options.keepBestPerGroup && groups.length > 0) {
    for (const group of groups) {
      let bestItem: LibraryItem | null = null;
      let bestRank = -1;
      const seenKeys = new Set<string>();
      for (const member of group.photos) {
        const item = itemByPath.get(member.relativePath);
        if (!item || seenKeys.has(item.key)) continue;
        seenKeys.add(item.key);
        const assist = itemAssistance(item, assistanceByPath);
        if (!assist) continue;
        const isPoor = assist.blurHint || Boolean(assist.blinkHint) || assist.sharpnessScore < options.minSharpness;
        if (isPoor) continue;
        const vipBonus = assist.faces?.some((face) => face.isVip && !face.eyesClosed) ? 600 : 0;
        const rank = (assist.recommendedBest ? 1000 : 0) + vipBonus + assist.qualityScore * 10 + assist.sharpnessScore * 0.1;
        if (rank > bestRank) {
          bestRank = rank;
          bestItem = item;
        }
      }
      if (bestItem) groupWinnerKeys.add(bestItem.key);
    }
  }

  // Magic Number mode: rank eligible non-poor items (prioritizing group winners & AI best) and pick top N.
  let magicKeepKeys: Set<string> | null = null;
  if (options.targetKeepEnabled && (options.targetKeepCount ?? 0) > 0) {
    const candidates: { item: LibraryItem; score: number }[] = [];
    for (const item of items) {
      const assist = itemAssistance(item, assistanceByPath);
      if (!assist) continue;
      const isPoor = assist.blurHint || Boolean(assist.blinkHint) || assist.sharpnessScore < options.minSharpness;
      if (isPoor) continue;
      const alreadyReviewed = item.photos.some((photo) => photo.decision !== "unreviewed");
      if (options.onlyUnreviewed && alreadyReviewed) continue;
      const groupBonus = groupWinnerKeys.has(item.key) ? 2000 : 0;
      const bestBonus = assist.recommendedBest ? 1000 : 0;
      const vipBonus = assist.faces?.some((face) => face.isVip && !face.eyesClosed) ? 600 : 0;
      const score = groupBonus + bestBonus + vipBonus + assist.qualityScore * 10 + assist.sharpnessScore * 0.1;
      candidates.push({ item, score });
    }
    candidates.sort((a, b) => b.score - a.score || a.item.primary.relativePath.localeCompare(b.item.primary.relativePath));
    const limit = Math.max(1, Math.round(options.targetKeepCount ?? 1));
    magicKeepKeys = new Set(candidates.slice(0, limit).map((entry) => entry.item.key));
  }

  for (const item of items) {
    const assist = itemAssistance(item, assistanceByPath);
    if (!assist) continue;

    const isPoor = assist.blurHint || Boolean(assist.blinkHint) || assist.sharpnessScore < options.minSharpness;
    const shouldKeep = magicKeepKeys
      ? magicKeepKeys.has(item.key)
      : !isPoor && ((options.keepBest && assist.recommendedBest) || (Boolean(options.keepBestPerGroup) && groupWinnerKeys.has(item.key)));
    const shouldReject = options.rejectBlurOrBlink && isPoor && !shouldKeep;
    if (!shouldKeep && !shouldReject) continue;

    const alreadyReviewed = item.photos.some((photo) => photo.decision !== "unreviewed");
    if (options.onlyUnreviewed && alreadyReviewed) {
      skippedReviewed += item.photos.length;
      continue;
    }

    if (shouldKeep) {
      for (const photo of item.photos) {
        if (photo.decision !== "keep") keepMap.set(photo.relativePath, photo);
      }
    } else if (shouldReject) {
      for (const photo of item.photos) {
        if (photo.decision !== "reject") rejectMap.set(photo.relativePath, photo);
      }
    }
  }

  return {
    keepTargets: [...keepMap.values()],
    rejectTargets: [...rejectMap.values()],
    skippedReviewed,
  };
}

type AiBatchApplyDialogProps = {
  open: boolean;
  photos: Photo[];
  assistanceByPath: Map<string, AssistanceResult>;
  similarityGroups?: BurstGroup[];
  saving: boolean;
  onApply: (plan: AiBatchPlan) => void;
  onClose: () => void;
};

export function AiBatchApplyDialog({
  open,
  photos,
  assistanceByPath,
  similarityGroups = [],
  saving,
  onApply,
  onClose,
}: AiBatchApplyDialogProps) {
  const [keepBest, setKeepBest] = useState(true);
  const [keepBestPerGroup, setKeepBestPerGroup] = useState(false);
  const [targetKeepEnabled, setTargetKeepEnabled] = useState(false);
  const [targetKeepCount, setTargetKeepCount] = useState(() => Math.max(1, Math.round(photos.length * 0.2)));
  const [rejectBlurOrBlink, setRejectBlurOrBlink] = useState(true);
  const [onlyUnreviewed, setOnlyUnreviewed] = useState(true);
  const [minSharpness, setMinSharpness] = useState(32);

  const dialogRef = useDialogFocus(open, onClose);
  const maxTargetCount = Math.max(1, buildLibraryItems(photos).length);
  const effectiveTargetCount = Math.min(maxTargetCount, Math.max(1, targetKeepCount));

  const plan = useMemo(
    () =>
      computeAiBatchPlan(
        photos,
        assistanceByPath,
        {
          keepBest,
          keepBestPerGroup,
          targetKeepEnabled,
          targetKeepCount: effectiveTargetCount,
          rejectBlurOrBlink,
          onlyUnreviewed,
          minSharpness,
        },
        similarityGroups,
      ),
    [
      photos,
      assistanceByPath,
      keepBest,
      keepBestPerGroup,
      targetKeepEnabled,
      effectiveTargetCount,
      rejectBlurOrBlink,
      onlyUnreviewed,
      minSharpness,
      similarityGroups,
    ],
  );

  if (!open) return null;

  const totalAffected = plan.keepTargets.length + plan.rejectTargets.length;
  const targetPercent = Math.round((effectiveTargetCount / maxTargetCount) * 100);

  return (
    <div
      className="modal-dialog-backdrop"
      role="presentation"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="modal-dialog-card"
        data-glass-host=""
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="ai-batch-dialog-title"
      >
        <GlassLayer material="clear" blur={5} tint={0.76} swell={false} pull={false} optics={GLASS_DIALOG_OPTICS} />
        <div className="modal-dialog-header">
          <h2 id="ai-batch-dialog-title">依 AI 建議套用旗標（可單步復原）</h2>
          <p>先預覽影響張數再決定是否套用；原始照片檔案絕不會被移動或修改。</p>
        </div>

        <div className="modal-dialog-body">
          <label className="toggle">
            <input
              type="checkbox"
              checked={keepBest}
              disabled={targetKeepEnabled}
              onChange={(event) => setKeepBest(event.target.checked)}
            />
            <span />
            將「AI 推薦最佳」標記為保留
          </label>
          {similarityGroups.length > 0 && (
            <label className="toggle">
              <input
                type="checkbox"
                checked={keepBestPerGroup}
                onChange={(event) => setKeepBestPerGroup(event.target.checked)}
              />
              <span />
              每組相似場景優先保留最佳 1 張（目前 {similarityGroups.length} 組）
            </label>
          )}
          <label className="toggle">
            <input
              type="checkbox"
              checked={targetKeepEnabled}
              onChange={(event) => {
                const enabled = event.target.checked;
                setTargetKeepEnabled(enabled);
                if (enabled) {
                  setTargetKeepCount((prev) => Math.min(maxTargetCount, Math.max(1, prev || Math.round(maxTargetCount * 0.2))));
                }
              }}
            />
            <span />
            依目標保留張數精選（Magic Number）
          </label>
          {targetKeepEnabled && (
            <label className="modal-range-field">
              <span>
                目標保留張數：<output>{effectiveTargetCount} 張（約 {targetPercent}%）</output>
              </span>
              <input
                type="range"
                min={1}
                max={maxTargetCount}
                step={1}
                value={effectiveTargetCount}
                onChange={(event) => setTargetKeepCount(Number(event.target.value))}
              />
            </label>
          )}
          <label className="toggle">
            <input type="checkbox" checked={rejectBlurOrBlink} onChange={(event) => setRejectBlurOrBlink(event.target.checked)} />
            <span />
            將「疑似模糊或閉眼」標記為淘汰
          </label>
          {rejectBlurOrBlink && (
            <label className="modal-range-field">
              <span>清晰度淘汰門檻：<output>{minSharpness}</output></span>
              <input
                type="range"
                min={15}
                max={55}
                step={1}
                value={minSharpness}
                onChange={(event) => setMinSharpness(Number(event.target.value))}
              />
            </label>
          )}
          <label className="toggle">
            <input type="checkbox" checked={onlyUnreviewed} onChange={(event) => setOnlyUnreviewed(event.target.checked)} />
            <span />
            僅作用於未審照片（不覆蓋已手動決定的照片）
          </label>

          <div className="ai-batch-preview" role="status" aria-live="polite">
            <div>
              <strong>將保留</strong>
              <span>{plan.keepTargets.length} 張</span>
            </div>
            <div>
              <strong>將淘汰</strong>
              <span>{plan.rejectTargets.length} 張</span>
            </div>
            <div>
              <strong>已略過（已審）</strong>
              <span>{plan.skippedReviewed} 張</span>
            </div>
          </div>

          {totalAffected > 0 && (
            <p className="modal-sample-list">
              預覽受影響檔案：{[...plan.keepTargets, ...plan.rejectTargets].slice(0, 5).map((photo) => photo.name).join("、")}
              {totalAffected > 5 ? ` 等共 ${totalAffected} 張` : ""}
            </p>
          )}
        </div>

        <div className="modal-dialog-footer">
          <button type="button" onClick={onClose}>取消</button>
          <button
            type="button"
            className="primary"
            disabled={saving || totalAffected === 0}
            onClick={() => onApply(plan)}
          >
            套用至 {totalAffected} 張照片
          </button>
        </div>
      </div>
    </div>
  );
}
