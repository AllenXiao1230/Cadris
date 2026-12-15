import { useEffect, useRef, type ReactNode } from "react";
import { moveRadioFocus } from "../../lib/radioKeys";
import { labels } from "../../lib/constants";
import { GLASS_CONTROL_GROUP_OPTICS } from "../../lib/glassOptics";
import type { Decision, SortOption } from "../../types/photo";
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
  collapseBursts: boolean;
  search: string;
  semanticMode?: boolean;
  semanticReady?: boolean;
  searchingSemantic?: boolean;
  sortBy: SortOption;
  onFilterChange: (filter: "all" | Decision) => void;
  onToggleAdvancedFilters: () => void;
  onCloseAdvancedFilters: () => void;
  onToggleCollapseBursts: () => void;
  onSearchChange: (search: string) => void;
  onToggleSemanticMode?: () => void;
  onSortChange: (sortBy: SortOption) => void;
};

export function LibraryToolbar({
  filter,
  filterCount,
  stats,
  showAdvancedFilters,
  advancedFilters,
  burstGroupCount,
  collapseBursts,
  search,
  semanticMode = false,
  semanticReady = false,
  searchingSemantic = false,
  sortBy,
  onFilterChange,
  onToggleAdvancedFilters,
  onCloseAdvancedFilters,
  onToggleCollapseBursts,
  onSearchChange,
  onToggleSemanticMode,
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
        {burstGroupCount > 0 && (
          <button
            type="button"
            data-glass-host=""
            className={collapseBursts ? "active burst-stack-toggle" : "burst-stack-toggle"}
            aria-pressed={collapseBursts}
            onClick={onToggleCollapseBursts}
            title={collapseBursts ? "展開所有連拍組" : `折疊 ${burstGroupCount} 組連拍為最佳張`}
          >
            <GlassLayer material="clear" blur={2} tint={0.5} pull optics={GLASS_CONTROL_GROUP_OPTICS} />
            <span>{collapseBursts ? "已折疊連拍" : `折疊連拍 ${burstGroupCount}`}</span>
          </button>
        )}
      </div>
      <div className="library-tools-end">
        {onToggleSemanticMode && (
          <button
            type="button"
            data-glass-host=""
            className={semanticMode ? "toolbar-action-button active" : "toolbar-action-button"}
            aria-pressed={semanticMode}
            onClick={onToggleSemanticMode}
            title={
              semanticReady
                ? "切換離線 CLIP 語意搜尋模式（支援中英文描述）"
                : "前往設定下載選配離線語意搜尋模型（CLIP）"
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
          placeholder={semanticMode ? "語意搜尋，如夕陽" : "搜尋檔名、相機、鏡頭"}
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
