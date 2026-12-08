import { useEffect, useRef, useState } from "react";
import { defaultShortcuts } from "../../lib/constants";
import { shortcutLabel } from "../../lib/format";
import {
  GLASS_CONTROL_GROUP_OPTICS,
  GLASS_FOCAL_GROUP_OPTICS,
  GLASS_POPOVER_OPTICS,
} from "../../lib/glassOptics";
import type { Decision, GridMode, Photo, ShortcutMap, View } from "../../types/photo";
import { Icon } from "../common/Icon";
import { GlassLayer } from "../liquid-glass/glass-layer";

type BottomDockProps = {
  view: View;
  gridMode: GridMode;
  gridSize: number;
  current?: Photo;
  selectedCount: number;
  selectionLength: number;
  comparison: string[];
  saving: boolean;
  shortcuts?: ShortcutMap;
  onSetView: (view: View) => void;
  onSetGridMode: (mode: GridMode) => void;
  onSetGridSize: (size: number) => void;
  onOpenComparison: () => void;
  onDecision: (decision: Decision) => void;
  onRating: (rating: number) => void;
  onToggleComparison: () => void;
  onAddSelectionToComparison: () => void;
};

export function BottomDock({
  view,
  gridMode,
  gridSize,
  current,
  selectedCount,
  selectionLength,
  comparison,
  saving,
  shortcuts = defaultShortcuts,
  onSetView,
  onSetGridMode,
  onSetGridSize,
  onOpenComparison,
  onDecision,
  onRating,
  onToggleComparison,
  onAddSelectionToComparison,
}: BottomDockProps) {
  const [ratingPickerOpen, setRatingPickerOpen] = useState(false);
  const ratingPickerRef = useRef<HTMLDivElement>(null);
  const ratingMenuRef = useRef<HTMLDivElement>(null);
  const ratingTriggerRef = useRef<HTMLButtonElement>(null);
  const restoreRatingFocusRef = useRef(false);

  useEffect(() => {
    if (!ratingPickerOpen) return;
    ratingMenuRef.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    const closeOnOutsidePointer = (event: PointerEvent) => {
      if (event.target instanceof Node && !ratingPickerRef.current?.contains(event.target)) {
        setRatingPickerOpen(false);
      }
    };
    document.addEventListener("pointerdown", closeOnOutsidePointer);
    return () => document.removeEventListener("pointerdown", closeOnOutsidePointer);
  }, [ratingPickerOpen]);

  useEffect(() => {
    if (ratingPickerOpen || !restoreRatingFocusRef.current || saving) return;
    restoreRatingFocusRef.current = false;
    ratingTriggerRef.current?.focus();
  }, [ratingPickerOpen, saving]);

  function closeRatingPicker(returnFocus = false) {
    restoreRatingFocusRef.current = returnFocus;
    setRatingPickerOpen(false);
  }

  const isCurrentInComparison = Boolean(current && comparison.includes(current.relativePath));

  const keepKey = shortcutLabel(shortcuts.keep);
  const clearKey = shortcutLabel(shortcuts.unreviewed);
  const rejectKey = shortcutLabel(shortcuts.reject);
  const compareKey = shortcutLabel(shortcuts["compare-toggle"]);

  return (
    <section className="bottom-dock" aria-label="檢視與編輯控制">
      <div className="dock-view" role="group" aria-label="檢視方式" data-glass-host="">
        <GlassLayer material="clear" blur={3} tint={0.54} swell={false} pull={false} optics={GLASS_CONTROL_GROUP_OPTICS} />
        <button
          type="button"
          aria-pressed={view === "grid"}
          className={`${view === "grid" ? "active " : ""}icon-button`}
          onClick={() => onSetView("grid")}
          aria-label="圖庫"
          title="圖庫"
        >
          <Icon name="grid" />
        </button>
        <button
          type="button"
          aria-pressed={view === "loupe"}
          className={`${view === "loupe" ? "active " : ""}icon-button`}
          onClick={() => current && onSetView("loupe")}
          aria-label="單張"
          title="單張"
        >
          <Icon name="single" />
        </button>
        <button
          type="button"
          aria-pressed={view === "compare"}
          className={`${view === "compare" ? "active " : ""}icon-button has-count`}
          onClick={onOpenComparison}
          aria-label={`比較 ${comparison.length} 張`}
          title="比較"
        >
          <Icon name="compare" />
          <span>{comparison.length}</span>
        </button>
        {view === "grid" && (
          <>
            <button
              type="button"
              aria-pressed={gridMode === "square"}
              className={`${gridMode === "square" ? "active " : ""}icon-button`}
              onClick={() => onSetGridMode("square")}
              aria-label="正方形圖庫"
              title="正方形圖庫"
            >
              <Icon name="square" />
            </button>
            <button
              type="button"
              aria-pressed={gridMode === "photo"}
              className={`${gridMode === "photo" ? "active " : ""}icon-button`}
              onClick={() => onSetGridMode("photo")}
              aria-label="依相片比例"
              title="依相片比例"
            >
              <Icon name="flow" />
            </button>
          </>
        )}
      </div>

      <div className="review-controls" role="group" aria-label="目前選取照片的旗標與星等" data-glass-host="">
        <GlassLayer material="clear" blur={3} tint={0.62} swell={false} pull={false} optics={GLASS_FOCAL_GROUP_OPTICS} />
        <div className="decision-controls" role="group" aria-label="旗標">
          <button
            type="button"
            className={current?.decision === "keep" ? "decision-button keep selected" : "decision-button keep"}
            aria-pressed={current?.decision === "keep"}
            disabled={saving}
            onClick={() => onDecision("keep")}
            aria-label="保留"
            title={`保留 (${keepKey})`}
          >
            <Icon name="check" />
            <span>保留</span>
            <kbd>{keepKey}</kbd>
          </button>
          <button
            type="button"
            className={current?.decision === "unreviewed" ? "decision-button unreviewed selected" : "decision-button unreviewed"}
            aria-pressed={current?.decision === "unreviewed"}
            disabled={saving}
            onClick={() => onDecision("unreviewed")}
            aria-label="清除旗標"
            title={`清除旗標 (${clearKey})`}
          >
            <Icon name="circle" />
            <span>清除</span>
            <kbd>{clearKey}</kbd>
          </button>
          <button
            type="button"
            className={current?.decision === "reject" ? "decision-button reject selected" : "decision-button reject"}
            aria-pressed={current?.decision === "reject"}
            disabled={saving}
            onClick={() => onDecision("reject")}
            aria-label="淘汰"
            title={`淘汰 (${rejectKey})`}
          >
            <Icon name="close" />
            <span>淘汰</span>
            <kbd>{rejectKey}</kbd>
          </button>
        </div>

        <div className="rating-picker" ref={ratingPickerRef}>
          <button
            ref={ratingTriggerRef}
            type="button"
            className="rating-trigger"
            aria-expanded={ratingPickerOpen}
            aria-controls="rating-picker"
            disabled={saving}
            onClick={() => setRatingPickerOpen((openState) => !openState)}
          >
            <Icon name="star" />
            <span>星等</span>
            <output>{selectedCount > 1 ? `${selectedCount} 張` : current?.rating ? `${current.rating} 星` : "未評等"}</output>
          </button>
          {ratingPickerOpen && (
            <div
              ref={ratingMenuRef}
              data-glass-host=""
              className="rating-menu"
              id="rating-picker"
              role="group"
              aria-label="設定星等"
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  event.preventDefault();
                  event.stopPropagation();
                  closeRatingPicker(true);
                }
              }}
            >
              <GlassLayer material="clear" blur={4} tint={0.68} swell={false} optics={GLASS_POPOVER_OPTICS} />
              {[1, 2, 3, 4, 5].map((value) => {
                const applyingToBatch = selectedCount > 1;
                const clearRating = !applyingToBatch && current?.rating === value;
                return (
                  <button
                    key={value}
                    type="button"
                    className={(current?.rating ?? 0) >= value ? "rating-button rating-active" : "rating-button"}
                    aria-pressed={current?.rating === value}
                    disabled={saving}
                    onClick={() => {
                      onRating(clearRating ? 0 : value);
                      closeRatingPicker(true);
                    }}
                    aria-label={applyingToBatch ? `套用 ${value} 星到 ${selectedCount} 張選取照片` : `${value} 星，再次按下清除星等`}
                    title={applyingToBatch ? `套用 ${value} 星到選取照片` : `${value} 星（再次按下清除星等）`}
                  >
                    <Icon name="star" />
                  </button>
                );
              })}
              <button
                type="button"
                className="rating-clear"
                disabled={saving || (!selectedCount && !current?.rating)}
                onClick={() => {
                  onRating(0);
                  closeRatingPicker(true);
                }}
              >
                清除星等
              </button>
            </div>
          )}
        </div>
      </div>

      <div className="compare-controls" role="group" aria-label="比較清單" data-glass-host="">
        <GlassLayer material="clear" blur={3} tint={0.54} swell={false} pull={false} optics={GLASS_CONTROL_GROUP_OPTICS} />
        <button
          type="button"
          className={isCurrentInComparison ? "comparison-add selected" : "comparison-add"}
          aria-pressed={isCurrentInComparison}
          onClick={onToggleComparison}
          aria-label="加入或移出比較"
          title={`加入或移出比較 (${compareKey})`}
        >
          <Icon name="compare" />
          <span>{isCurrentInComparison ? "移出比較" : "加入比較"}</span>
          <kbd>{compareKey}</kbd>
        </button>
        {selectionLength > 1 && (
          <button type="button" onClick={onAddSelectionToComparison} aria-label="將選取照片加入比較" title="加入已選照片">
            ＋選
          </button>
        )}
        <button
          type="button"
          className="comparison-open-button"
          disabled={comparison.length < 2}
          onClick={onOpenComparison}
          aria-label={`比較 ${comparison.length} 張`}
          title="比較"
        >
          <Icon name="compare" />
          <span>{comparison.length}</span>
        </button>
      </div>

      {view === "grid" && (
        <label className="dock-zoom" data-glass-host="">
          <GlassLayer material="clear" blur={3} tint={0.54} swell={false} pull={false} optics={GLASS_CONTROL_GROUP_OPTICS} />
          縮放{" "}
          <input
            aria-label="圖庫縮圖尺寸"
            type="range"
            min="120"
            max="340"
            step="10"
            value={gridSize}
            onChange={(event) => onSetGridSize(Number(event.target.value))}
          />
        </label>
      )}
    </section>
  );
}
