import { useEffect, useMemo, useState } from "react";
import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import { buildLibraryItems } from "../../lib/library";
import type { AssistanceResult, Photo } from "../../types/photo";
import { GlassLayer } from "../liquid-glass/glass-layer";

export type AiBatchPlanOptions = {
  keepBest: boolean;
  rejectBlurOrBlink: boolean;
  onlyUnreviewed: boolean;
  minSharpness: number;
};

export type AiBatchPlan = {
  keepTargets: Photo[];
  rejectTargets: Photo[];
  skippedReviewed: number;
};

export function computeAiBatchPlan(
  photos: Photo[],
  assistanceByPath: Map<string, AssistanceResult>,
  options: AiBatchPlanOptions,
): AiBatchPlan {
  const items = buildLibraryItems(photos);
  const keepMap = new Map<string, Photo>();
  const rejectMap = new Map<string, Photo>();
  let skippedReviewed = 0;

  for (const item of items) {
    const assist =
      assistanceByPath.get(item.primary.relativePath)
      ?? item.photos.map((photo) => assistanceByPath.get(photo.relativePath)).find(Boolean);
    if (!assist) continue;

    const isPoor = assist.blurHint || Boolean(assist.blinkHint) || assist.sharpnessScore < options.minSharpness;
    const shouldKeep = options.keepBest && assist.recommendedBest && !isPoor;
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
  saving: boolean;
  onApply: (plan: AiBatchPlan) => void;
  onClose: () => void;
};

export function AiBatchApplyDialog({
  open,
  photos,
  assistanceByPath,
  saving,
  onApply,
  onClose,
}: AiBatchApplyDialogProps) {
  const [keepBest, setKeepBest] = useState(true);
  const [rejectBlurOrBlink, setRejectBlurOrBlink] = useState(true);
  const [onlyUnreviewed, setOnlyUnreviewed] = useState(true);
  const [minSharpness, setMinSharpness] = useState(32);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const plan = useMemo(
    () => computeAiBatchPlan(photos, assistanceByPath, { keepBest, rejectBlurOrBlink, onlyUnreviewed, minSharpness }),
    [photos, assistanceByPath, keepBest, rejectBlurOrBlink, onlyUnreviewed, minSharpness],
  );

  if (!open) return null;

  const totalAffected = plan.keepTargets.length + plan.rejectTargets.length;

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
            <input type="checkbox" checked={keepBest} onChange={(event) => setKeepBest(event.target.checked)} />
            <span />
            將「AI 推薦最佳」標記為保留
          </label>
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
