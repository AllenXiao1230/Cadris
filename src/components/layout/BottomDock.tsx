import { useEffect, useRef, useState } from "react";
import { defaultShortcuts, LOUPE_MIN_SCALE } from "../../lib/constants";
import { shortcutLabel } from "../../lib/format";
import {
  GLASS_CONTROL_GROUP_OPTICS,
  GLASS_FOCAL_GROUP_OPTICS,
  GLASS_POPOVER_OPTICS,
} from "../../lib/glassOptics";
import type { Decision, GridMode, Photo, ShortcutMap, View } from "../../types/photo";
import { Icon } from "../common/Icon";
import { GlassLayer } from "../liquid-glass/glass-layer";

export type LoupeDockControls = {
  scale: number;
  fitScale: number;
  nativeScale: number;
  maxScale: number;
  filmstripOpen: boolean;
  showClipping: boolean;
  showFocusPeaking: boolean;
  showAfOverlay: boolean;
  hasAfPoints?: boolean;
  onScale: (scale: number) => void;
  onSetNativeScale: (scale: number) => void;
  onReset: () => void;
  onToggleClipping: () => void;
  onToggleFocusPeaking: () => void;
  onToggleAfOverlay: () => void;
  onToggleFilmstrip: () => void;
};

type BottomDockProps = {
  view: View;
  gridMode: GridMode;
  gridSize: number;
  current?: Photo;
  selectedCount: number;
  comparison: string[];
  saving: boolean;
  shortcuts?: ShortcutMap;
  loupe?: LoupeDockControls;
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
  comparison,
  saving,
  shortcuts = defaultShortcuts,
  loupe,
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

  const [loupeToolsOpen, setLoupeToolsOpen] = useState(false);
  const loupeToolsRef = useRef<HTMLDivElement>(null);
  const loupeToolsMenuRef = useRef<HTMLDivElement>(null);
  const loupeToolsTriggerRef = useRef<HTMLButtonElement>(null);
  const restoreToolsFocusRef = useRef(false);

  useEffect(() => {
    if (view !== "loupe") setLoupeToolsOpen(false);
  }, [view]);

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

  useEffect(() => {
    if (!loupeToolsOpen) return;
    loupeToolsMenuRef.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    const closeOnOutsidePointer = (event: PointerEvent) => {
      if (event.target instanceof Node && !loupeToolsRef.current?.contains(event.target)) {
        setLoupeToolsOpen(false);
      }
    };
    document.addEventListener("pointerdown", closeOnOutsidePointer);
    return () => document.removeEventListener("pointerdown", closeOnOutsidePointer);
  }, [loupeToolsOpen]);

  useEffect(() => {
    if (loupeToolsOpen || !restoreToolsFocusRef.current) return;
    restoreToolsFocusRef.current = false;
    loupeToolsTriggerRef.current?.focus();
  }, [loupeToolsOpen]);

  function closeRatingPicker(returnFocus = false) {
    restoreRatingFocusRef.current = returnFocus;
    setRatingPickerOpen(false);
  }

  function closeLoupeTools(returnFocus = false) {
    restoreToolsFocusRef.current = returnFocus;
    setLoupeToolsOpen(false);
  }

  const isCurrentInComparison = Boolean(current && comparison.includes(current.relativePath));

  const keepKey = shortcutLabel(shortcuts.keep);
  const clearKey = shortcutLabel(shortcuts.unreviewed);
  const rejectKey = shortcutLabel(shortcuts.reject);
  const compareKey = shortcutLabel(shortcuts["compare-toggle"]);
  const clipKey = shortcutLabel(shortcuts["toggle-clipping"]);
  const peakKey = shortcutLabel(shortcuts["toggle-focus-peaking"]);
  const afKey = shortcutLabel(shortcuts["toggle-af-overlay"]);
  const filmstripKey = shortcutLabel(shortcuts["toggle-filmstrip"]);

  const actualLoupeScale = loupe ? loupe.fitScale * loupe.scale : 1;
  const isAtNativeScale = loupe ? Math.abs(actualLoupeScale - 1) < 0.0001 : false;
  const isLoupeZoomed = loupe ? loupe.scale > LOUPE_MIN_SCALE + 0.001 : false;
  const activeLoupeToolCount = loupe
    ? Number(loupe.showClipping) + Number(loupe.showFocusPeaking) + Number(loupe.showAfOverlay) + Number(loupe.filmstripOpen)
    : 0;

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
          disabled={!current}
          onClick={() => current && onSetView("loupe")}
          aria-label="單張"
          title="單張"
        >
          <Icon name="single" />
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
            disabled={saving || !current}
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
            disabled={saving || !current}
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
            disabled={saving || !current}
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
            disabled={saving || !current}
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
                    disabled={saving || !current}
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

        {view === "loupe" && loupe && (
          <div className="loupe-controls" role="group" aria-label="照片縮放控制">
            <button
              type="button"
              className="loupe-zoom-step"
              disabled={loupe.scale <= LOUPE_MIN_SCALE + 0.001}
              onClick={() => loupe.onScale(loupe.scale - 0.2)}
              aria-label="縮小"
              title="縮小"
            >
              −
            </button>
            <label className="loupe-zoom-slider">
              <span className="sr-only">縮放</span>
              <input
                aria-label="單張照片縮放比例"
                type="range"
                min={LOUPE_MIN_SCALE}
                max={loupe.maxScale}
                step="0.01"
                value={Math.min(loupe.scale, loupe.maxScale)}
                onChange={(event) => loupe.onScale(Number(event.target.value))}
              />
            </label>
            <output aria-live="polite">{Math.round(actualLoupeScale * 100)}%</output>
            {isLoupeZoomed && !isAtNativeScale && (
              <button type="button" onClick={loupe.onReset} title="縮放至整張照片適合視窗">
                適合
              </button>
            )}
            <button
              type="button"
              onClick={() => (isAtNativeScale ? loupe.onReset() : loupe.onSetNativeScale(loupe.nativeScale))}
            >
              {isAtNativeScale ? "適合" : "1:1"}
            </button>
            <button
              type="button"
              className="loupe-zoom-step"
              disabled={loupe.scale >= loupe.maxScale - 0.001}
              onClick={() => loupe.onScale(loupe.scale + 0.2)}
              aria-label="放大"
              title="放大"
            >
              ＋
            </button>
          </div>
        )}
      </div>

      <div className="compare-controls" role="group" aria-label="比較清單" data-glass-host="">
        <GlassLayer material="clear" blur={3} tint={0.54} swell={false} pull={false} optics={GLASS_CONTROL_GROUP_OPTICS} />
        <button
          type="button"
          className={isCurrentInComparison ? "comparison-add selected" : "comparison-add"}
          aria-pressed={isCurrentInComparison}
          disabled={!current}
          onClick={onToggleComparison}
          aria-label="加入或移出比較"
          title={`加入或移出比較 (${compareKey})`}
        >
          <Icon name="compare" />
          <span>{isCurrentInComparison ? "移出比較" : "加入比較"}</span>
          <kbd>{compareKey}</kbd>
        </button>
        {selectedCount > 1 && (
          <button type="button" onClick={onAddSelectionToComparison} aria-label="將選取照片加入比較" title="加入已選照片">
            ＋選
          </button>
        )}
        <button
          type="button"
          className={view === "compare" ? "comparison-open-button active" : "comparison-open-button"}
          aria-pressed={view === "compare"}
          disabled={comparison.length < 2}
          onClick={onOpenComparison}
          aria-label={`比較 ${comparison.length} 張`}
          title={comparison.length < 2 ? "至少加入兩張照片才能比較" : "開啟比較"}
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

      {view === "loupe" && loupe && (
        <div className="loupe-tools-picker" ref={loupeToolsRef} data-glass-host="">
          <GlassLayer material="clear" blur={3} tint={0.54} swell={false} pull={false} optics={GLASS_CONTROL_GROUP_OPTICS} />
          <button
            ref={loupeToolsTriggerRef}
            type="button"
            className={loupeToolsOpen || activeLoupeToolCount > 0 ? "loupe-tools-trigger active" : "loupe-tools-trigger"}
            aria-expanded={loupeToolsOpen}
            aria-controls="loupe-tools-menu"
            aria-label="檢視輔助"
            title="溢位、峰值與底片帶"
            onClick={() => setLoupeToolsOpen((openState) => !openState)}
          >
            <Icon name="layers" />
            <span>輔助</span>
            {activeLoupeToolCount > 0 && <span className="loupe-tools-count" aria-hidden="true">{activeLoupeToolCount}</span>}
          </button>
          {loupeToolsOpen && (
            <div
              ref={loupeToolsMenuRef}
              data-glass-host=""
              className="loupe-tools-menu"
              id="loupe-tools-menu"
              role="group"
              aria-label="單張檢視輔助"
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  event.preventDefault();
                  event.stopPropagation();
                  closeLoupeTools(true);
                }
              }}
            >
              <GlassLayer material="clear" blur={4} tint={0.68} swell={false} optics={GLASS_POPOVER_OPTICS} />
              <button
                type="button"
                aria-pressed={loupe.showClipping}
                className={loupe.showClipping ? "active" : ""}
                onClick={loupe.onToggleClipping}
                title={`過曝／死黑警示 (${clipKey})`}
              >
                <span>溢位</span>
                <kbd>{clipKey}</kbd>
              </button>
              <button
                type="button"
                aria-pressed={loupe.showFocusPeaking}
                className={loupe.showFocusPeaking ? "active" : ""}
                onClick={loupe.onToggleFocusPeaking}
                title={`對焦峰值 (${peakKey})`}
              >
                <span>峰值</span>
                <kbd>{peakKey}</kbd>
              </button>
              <button
                type="button"
                aria-pressed={loupe.showAfOverlay}
                className={loupe.showAfOverlay ? "active" : ""}
                onClick={loupe.onToggleAfOverlay}
                title={`相機主動 AF 對焦點 (${afKey})${loupe.hasAfPoints === false ? " — 此照片未記錄 AF 資料" : ""}`}
              >
                <span>AF 對焦點</span>
                <kbd>{afKey}</kbd>
              </button>
              <button
                type="button"
                aria-pressed={loupe.filmstripOpen}
                className={loupe.filmstripOpen ? "active" : ""}
                onClick={loupe.onToggleFilmstrip}
                title={`切換底片帶 (${filmstripKey})`}
              >
                <span>底片帶</span>
                <kbd>{filmstripKey}</kbd>
              </button>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
