import type { ReactNode } from "react";
import { isMacPlatform } from "../../lib/format";
import { GLASS_CONTROL_GROUP_OPTICS } from "../../lib/glassOptics";
import { Icon } from "../common/Icon";
import { CommandMenus } from "./CommandMenus";
import type { CommandItem } from "../dialogs/CommandPalette";
import { GlassLayer } from "../liquid-glass/glass-layer";

type AppHeaderProps = {
  root: string;
  scanning: boolean;
  activity: ReactNode;
  externalChanges: number;
  commands: CommandItem[];
  progress?: { reviewed: number; total: number };
  filterBar?: { open: boolean; activeCount: number; onToggle: () => void };
  onChooseFolder: () => void;
  onRefreshLibrary: () => void;
  onOpenCommandPalette: () => void;
  onOpenSettings: () => void;
};

export function AppHeader({
  root,
  scanning,
  activity,
  externalChanges,
  commands,
  progress,
  filterBar,
  onChooseFolder,
  onRefreshLibrary,
  onOpenCommandPalette,
  onOpenSettings,
}: AppHeaderProps) {
  const folderName = root ? root.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || root : "未開啟圖庫";
  const paletteShortcut = isMacPlatform() ? "⌘K" : "Ctrl+K";
  return (
    <header>
      <div className="brand">
        <img src="/cadris-logo.svg" alt="Cadris" />
      </div>
      <CommandMenus commands={commands} />
      <button
        type="button"
        className="folder-button"
        onClick={onChooseFolder}
        disabled={scanning}
        aria-label={root ? "更換照片資料夾" : "從資料夾開啟圖庫"}
        title={root || "從資料夾開啟圖庫"}
      >
        <Icon name="folder" />
        <span>{folderName}</span>
      </button>
      {root && externalChanges > 0 && (
        <button
          data-glass-host=""
          className="library-refresh icon-button"
          type="button"
          disabled={scanning}
          onClick={onRefreshLibrary}
          aria-label={`${externalChanges} 項外部更新，重新整理`}
          title="重新整理"
        >
          <GlassLayer material="clear" blur={2} tint={0.5} pull optics={GLASS_CONTROL_GROUP_OPTICS} />
          <Icon name="refresh" />
          <span>{externalChanges}</span>
        </button>
      )}
      {progress && (
        progress.reviewed === progress.total ? (
          <span className="review-progress review-complete-label" role="status">第一輪完成</span>
        ) : (
          <output className="review-progress" aria-label={`審查進度 ${progress.reviewed} / ${progress.total}`}>
            <span>已審 {progress.reviewed} / {progress.total}</span>
            <progress aria-hidden="true" value={progress.reviewed} max={progress.total} />
          </output>
        )
      )}
      <div className="header-actions">
        {activity}
        {filterBar && (
          <button
            type="button"
            className={filterBar.open ? "active icon-button filter-bar-toggle" : "icon-button filter-bar-toggle"}
            aria-expanded={filterBar.open}
            aria-controls={filterBar.open ? "library-toolbar" : undefined}
            onClick={filterBar.onToggle}
            aria-label="篩選列"
            title={filterBar.activeCount ? `篩選列（已套用 ${filterBar.activeCount} 項條件）` : "展開或收合篩選列"}
            aria-description={filterBar.activeCount ? `已套用 ${filterBar.activeCount} 項條件` : undefined}
          >
            <Icon name="filter" />
            {filterBar.activeCount > 0 && <span className="filter-count" aria-hidden="true">{filterBar.activeCount}</span>}
          </button>
        )}
        <button
          type="button"
          className="icon-button"
          onClick={onOpenCommandPalette}
          aria-label={`命令面板（${paletteShortcut}）`}
          title={`命令面板 (${paletteShortcut})`}
        >
          <Icon name="search" />
        </button>
        <button
          type="button"
          className="icon-button"
          onClick={onOpenSettings}
          aria-label="設定"
          title="設定"
        >
          <Icon name="settings" />
        </button>
      </div>
    </header>
  );
}
