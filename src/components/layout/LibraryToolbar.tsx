import { useEffect, useRef, type ReactNode } from "react";
import { moveRadioFocus } from "../../lib/radioKeys";
import { labels } from "../../lib/constants";
import { GLASS_CONTROL_GROUP_OPTICS } from "../../lib/glassOptics";
import type { Decision, SortOption, StackMode } from "../../types/photo";
import { Icon } from "../common/Icon";
import { GlassLayer } from "../liquid-glass/glass-layer";
import { GlassLens } from "../liquid-glass/glass-lens";

type LibraryToolbarProps = {
  filterCount: number;
  filter: "all" | Decision;
  stats: Record<"all" | Decision, number>;
  showAdvancedFilters: boolean;
  advancedFilters?: ReactNode;
  burstGroupCount: number;
  visualGroupCount: number;
  stackMode: StackMode;
  visualSimilarityThreshold: number;
  visualClustering?: boolean;
  visualUsedFallback?: boolean;
  search: string;
  semanticMode?: boolean;
  semanticReady?: boolean;
  searchingSemantic?: boolean;
  liveIngest?: boolean;
  liveIngestPaused?: boolean;
  liveIngestNewCount?: number;
  sortBy: SortOption;
  onFilterChange: (filter: "all" | Decision) => void;
  onToggleAdvancedFilters: () => void;
  onCloseAdvancedFilters: () => void;
  onStackModeChange: (mode: StackMode) => void;
  onVisualSimilarityThresholdChange: (threshold: number) => void;
  onSearchChange: (search: string) => void;
  onToggleSemanticMode?: () => void;
  onToggleLiveIngest?: () => void;
  onResumeLiveIngest?: () => void;
  onSortChange: (sortBy: SortOption) => void;
};

export function LibraryToolbar({
  filter,
  filterCount,
  stats,
  showAdvancedFilters,
  advancedFilters,
  burstGroupCount,
  visualGroupCount,
  stackMode,
  visualSimilarityThreshold,
  visualClustering = false,
  visualUsedFallback = false,
  search,
  semanticMode = false,
  semanticReady = false,
  searchingSemantic = false,
  liveIngest = false,
  liveIngestPaused = false,
  liveIngestNewCount = 0,
  sortBy,
  onFilterChange,
  onToggleAdvancedFilters,
  onCloseAdvancedFilters,
  onStackModeChange,
  onVisualSimilarityThresholdChange,
  onSearchChange,
  onToggleSemanticMode,
  onToggleLiveIngest,
  onResumeLiveIngest,
  onSortChange,
}: LibraryToolbarProps) {
  const filterAnchorRef = useRef<HTMLDivElement>(null);
  const filterTriggerRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!showAdvancedFilters) return;
    const onPointerDown = (event: PointerEvent) => {
      if (event.target instanceof Node && !filterAnchorRef.current?.contains(event.target)) {
        onCloseAdvancedFilters();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onCloseAdvancedFilters();
        filterTriggerRef.current?.focus();
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [showAdvancedFilters, onCloseAdvancedFilters]);

  const showStackControl = burstGroupCount > 0 || visualGroupCount > 0 || semanticReady || stackMode !== "none";
  const similarityPercent = Math.round(visualSimilarityThreshold * 100);

  return (
    <nav id="library-toolbar" aria-label="圖庫工具列">
      <div className="library-tools-start">
        <div className="filter-group" role="radiogroup" onKeyDown={moveRadioFocus} aria-label="篩選照片" data-glass-host="">
          <GlassLens value={filter} />
          {(["all", "unreviewed", "keep", "reject"] as const).map((nextFilter) => {
            const selected = filter === nextFilter;
            return (
              <button
                key={nextFilter}
                type="button"
                role="radio"
                aria-checked={selected}
                tabIndex={selected ? 0 : -1}
                className={selected ? "active" : ""}
                onClick={() => onFilterChange(nextFilter)}
              >
                {selected && <span aria-hidden="true" data-glass-highlight="" className="filter-lens-highlight" />}
                <span className="filter-lens-label">
                  {nextFilter === "all" ? `全部 ${stats.all}` : `${labels[nextFilter]} ${stats[nextFilter]}`}
                </span>
              </button>
            );
          })}
        </div>
        <div className="advanced-filter-anchor" ref={filterAnchorRef}>
          <button
            ref={filterTriggerRef}
            type="button"
            data-glass-host=""
            className={showAdvancedFilters ? "active icon-button filter-toggle-button" : "icon-button filter-toggle-button"}
            aria-expanded={showAdvancedFilters}
            aria-controls={showAdvancedFilters ? "advanced-filters" : undefined}
            aria-pressed={showAdvancedFilters}
            onClick={onToggleAdvancedFilters}
            aria-label="進階篩選"
            title={filterCount ? `已套用 ${filterCount} 項進階條件` : "進階篩選"}
            aria-description={filterCount ? `已套用 ${filterCount} 項進階條件` : undefined}
          >
            <GlassLayer
              material="clear"
              blur={2}
              tint={0.5}
              pull
              optics={GLASS_CONTROL_GROUP_OPTICS}
            />
            <Icon name="filter" />
            {filterCount > 0 && <span className="filter-count" aria-hidden="true">{filterCount}</span>}
          </button>
          {showAdvancedFilters && advancedFilters}
        </div>
        {showStackControl && (
          <div className="stack-mode-controls">
            <label className="stack-mode-select">
              <span className="sr-only">堆疊分群模式</span>
              <select
                aria-label="堆疊分群模式"
                value={stackMode}
                onChange={(event) => onStackModeChange(event.target.value as StackMode)}
              >
                <option value="none">不折疊</option>
                <option value="burst" disabled={burstGroupCount === 0 && stackMode !== "burst"}>
                  時間連拍{burstGroupCount > 0 ? ` (${burstGroupCount})` : ""}
                </option>
                <option value="visual">
                  視覺場景{visualGroupCount > 0 ? ` (${visualGroupCount})` : ""}
                </option>
              </select>
            </label>
            {stackMode === "visual" && (
              <label
                className="visual-similarity-slider"
                title={
                  visualUsedFallback
                    ? "目前無 SigLIP 2 向量，已自動退回本機 pHash 相似分群；建立語意索引後可用滑桿微調"
                    : "調整視覺場景聚類的餘弦相似度門檻（75%–95%）"
                }
              >
                <span>{visualClustering ? "分群中…" : `相似度 ${similarityPercent}%`}</span>
                <input
                  type="range"
                  aria-label="視覺相似度門檻"
                  min={0.75}
                  max={0.95}
                  step={0.01}
                  value={visualSimilarityThreshold}
                  disabled={visualUsedFallback}
                  onChange={(event) => onVisualSimilarityThresholdChange(Number(event.target.value))}
                />
              </label>
            )}
          </div>
        )}
      </div>
      <div className="library-tools-end">
        {onToggleLiveIngest && (
          <button
            type="button"
            className={liveIngest ? "live-ingest-toggle active" : "live-ingest-toggle"}
            aria-pressed={liveIngest}
            onClick={onToggleLiveIngest}
            title="棚拍即時追隨（Live Ingest）：偵測到新照片寫入完成時自動背景匯入、跳至最新畫面並同步第二螢幕"
          >
            <span className="live-ingest-dot" aria-hidden="true" />
            <span>{liveIngest ? "即時追隨中" : "即時追隨"}</span>
          </button>
        )}
        {liveIngest && liveIngestPaused && onResumeLiveIngest && (
          <button
            type="button"
            className="live-ingest-paused-pill"
            onClick={onResumeLiveIngest}
            title="恢復自動追隨並跳至最新拍入的照片"
          >
            {liveIngestNewCount > 0 ? `新進 ${liveIngestNewCount} 張 · 回到最新` : "暫停追隨 · 回到最新"}
          </button>
        )}
        {onToggleSemanticMode && (
          <button
            type="button"
            data-glass-host=""
            className={semanticMode ? "toolbar-action-button active" : "toolbar-action-button"}
            aria-pressed={semanticMode}
            onClick={onToggleSemanticMode}
            title={
              semanticReady
                ? "切換離線 SigLIP 2 多語語意搜尋模式（支援繁簡中文、日文與英文描述）"
                : "前往設定下載選配離線語意搜尋模型（SigLIP 2）"
            }
          >
            <GlassLayer material="clear" blur={2} tint={0.5} pull optics={GLASS_CONTROL_GROUP_OPTICS} />
            <span>{searchingSemantic ? "語意中…" : "語意"}</span>
          </button>
        )}
        <label className="sr-only" htmlFor="photo-search">
          {semanticMode ? "語意搜尋" : "搜尋"}
        </label>
        <input
          id="photo-search"
          value={search}
          onChange={(event) => onSearchChange(event.target.value)}
          placeholder={semanticMode ? "多語語意搜尋，如海邊夕陽" : "搜尋檔名、相機、鏡頭、地點"}
        />
        <label className="sort-control">
          <span className="sr-only">排序</span>
          <select value={sortBy} onChange={(event) => onSortChange(event.target.value as SortOption)}>
            <option value="name-asc">檔名 A → Z</option>
            <option value="name-desc">檔名 Z → A</option>
            <option value="captured-newest">時間 ↓</option>
            <option value="captured-oldest">時間 ↑</option>
            <option value="rating-desc">星等 ↓</option>
            <option value="quality-desc">AI 品質 ↓</option>
          </select>
        </label>
      </div>
    </nav>
  );
}
