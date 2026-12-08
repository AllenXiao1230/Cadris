import { labels } from "../../lib/constants";
import type { Decision, SortOption } from "../../types/photo";
import { Icon } from "../common/Icon";

type LibraryToolbarProps = {
  filter: "all" | Decision;
  stats: Record<"all" | Decision, number>;
  reviewed: number;
  showAdvancedFilters: boolean;
  search: string;
  sortBy: SortOption;
  onFilterChange: (filter: "all" | Decision) => void;
  onToggleAdvancedFilters: () => void;
  onSearchChange: (search: string) => void;
  onSortChange: (sortBy: SortOption) => void;
};

export function LibraryToolbar({
  filter,
  stats,
  reviewed,
  showAdvancedFilters,
  search,
  sortBy,
  onFilterChange,
  onToggleAdvancedFilters,
  onSearchChange,
  onSortChange,
}: LibraryToolbarProps) {
  return (
    <nav aria-label="圖庫工具列">
      <div className="library-tools-start">
        <div className="filter-group" aria-label="篩選照片">
          {(["all", "unreviewed", "keep", "reject"] as const).map((nextFilter) => (
            <button
              key={nextFilter}
              type="button"
              aria-pressed={filter === nextFilter}
              className={filter === nextFilter ? "active" : ""}
              onClick={() => onFilterChange(nextFilter)}
            >
              {nextFilter === "all" ? `全部 ${stats.all}` : `${labels[nextFilter]} ${stats[nextFilter]}`}
            </button>
          ))}
        </div>
        <button
          type="button"
          className={showAdvancedFilters ? "active icon-button" : "icon-button"}
          aria-pressed={showAdvancedFilters}
          onClick={onToggleAdvancedFilters}
          aria-label="進階篩選"
          title="進階篩選"
        >
          <Icon name="filter" />
        </button>
      </div>
      {reviewed === stats.all ? (
        <span className="review-progress review-complete-label" role="status">第一輪完成</span>
      ) : (
        <output className="review-progress" aria-label={`審查進度 ${reviewed} / ${stats.all}`}>
          {reviewed} / {stats.all}
        </output>
      )}
      <div className="library-tools-end">
        <label className="sr-only" htmlFor="photo-search">搜尋</label>
        <input id="photo-search" value={search} onChange={(event) => onSearchChange(event.target.value)} placeholder="搜尋" />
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
