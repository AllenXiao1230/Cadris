import { moveTabFocus } from "../../lib/radioKeys";
import type { ReactNode } from "react";
import { isMacPlatform } from "../../lib/format";
import { GLASS_CONTROL_GROUP_OPTICS } from "../../lib/glassOptics";
import type { Workspace } from "../../types/photo";
import { Icon } from "../common/Icon";
import { CommandMenus } from "./CommandMenus";
import type { CommandItem } from "../dialogs/CommandPalette";
import { GlassLayer } from "../liquid-glass/glass-layer";

type AppHeaderProps = {
  workspace: Workspace;
  onSelectWorkspace: (workspace: Workspace) => void;
  ingestStatus?: {
    pendingCount: number;
    running: boolean;
    percent: number | null;
    detectedCards: number;
    loadingVolumes: boolean;
    onRefreshVolumes: () => void;
  };
  root: string;
  scanning: boolean;
  activity: ReactNode;
  externalChanges: number;
  commands: CommandItem[];
  progress?: { reviewed: number; total: number };
  filterBar?: { open: boolean; activeCount: number; onToggle: () => void };
  onChooseFolder: () => void;
  onRefreshLibrary: () => void;
  onHandoff: () => void;
  handoffDisabled: boolean;
  onOpenCommandPalette: () => void;
  onOpenSettings: () => void;
};

export function AppHeader({
  workspace,
  onSelectWorkspace,
  ingestStatus,
  root,
  scanning,
  activity,
  externalChanges,
  commands,
  progress,
  filterBar,
  onChooseFolder,
  onRefreshLibrary,
  onHandoff,
  handoffDisabled,
  onOpenCommandPalette,
  onOpenSettings,
}: AppHeaderProps) {
  const folderName = root ? root.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || root : "未開啟圖庫";
  const isMac = isMacPlatform();
  const paletteShortcut = isMac ? "⌘K" : "Ctrl+K";
  const cullShortcut = isMac ? "⌘1" : "Ctrl+1";
  const ingestShortcut = isMac ? "⌘2" : "Ctrl+2";

  return (
    <header>
      <div className="brand">
        <img src="/cadris-logo.svg" alt="Cadris" />
      </div>

      <div
        data-glass-host=""
        className="workspace-switcher"
        role="tablist" onKeyDown={moveTabFocus}
        aria-label="工作區切換"
      >
        <GlassLayer material="clear" blur={2} tint={0.46} pull optics={GLASS_CONTROL_GROUP_OPTICS} />
        <button
          type="button"
          role="tab"
          id="workspace-cull" aria-controls="workspace-panel"
          tabIndex={workspace === "cull" ? 0 : -1}
          aria-selected={workspace === "cull"}
          className={workspace === "cull" ? "workspace-tab active" : "workspace-tab"}
          onClick={() => onSelectWorkspace("cull")}
          title={`選片工作區 (${cullShortcut})`}
        >
          <span>選片</span>
        </button>
        <button
          type="button"
          role="tab"
          id="workspace-ingest" aria-controls="workspace-panel"
          tabIndex={workspace === "ingest" ? 0 : -1}
          aria-selected={workspace === "ingest"}
          className={workspace === "ingest" ? "workspace-tab active" : "workspace-tab"}
          onClick={() => onSelectWorkspace("ingest")}
          title={`記憶卡備份工作區 (${ingestShortcut})`}
        >
          {ingestStatus?.running && <span className="workspace-live-dot" aria-hidden="true" />}
          <span>備份</span>
          {ingestStatus && !ingestStatus.running && ingestStatus.pendingCount > 0 && (
            <span className="workspace-tab-badge" aria-label={`未完成批次 ${ingestStatus.pendingCount}`}>
              {ingestStatus.pendingCount}
            </span>
          )}
          {ingestStatus?.running && ingestStatus.percent !== null && (
            <span className="workspace-tab-badge" aria-label={`備份進度 ${ingestStatus.percent}%`}>
              {ingestStatus.percent}%
            </span>
          )}
        </button>
      </div>

      {workspace === "cull" ? (
        <>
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
          {root && <button type="button" className="icon-button library-handoff" onClick={onHandoff}
            aria-label="關閉圖庫並準備交接" title="關閉圖庫並準備交接" disabled={handoffDisabled}>
            <svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor"
              strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round">
              <path d="M4 14 12 5l8 9H4ZM4 19h16" />
            </svg>
          </button>}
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
        </>
      ) : (
        <div className="ingest-header-strip" aria-label="備份工作區狀態">
          <span className="ingest-header-pill">
            <Icon name="layers" />
            <span>
              {ingestStatus?.running
                ? `記憶卡備份執行中${ingestStatus.percent !== null ? ` · ${ingestStatus.percent}%` : ""}`
                : ingestStatus && ingestStatus.detectedCards > 0
                  ? `已偵測 ${ingestStatus.detectedCards} 張記憶卡`
                  : "記憶卡唯讀保護"}
            </span>
          </span>
          {ingestStatus && !ingestStatus.running && (
            <button
              type="button"
              className="ingest-header-refresh"
              disabled={ingestStatus.loadingVolumes}
              onClick={ingestStatus.onRefreshVolumes}
              title="重新偵測已插入的記憶卡與外接磁碟"
            >
              <Icon name="refresh" />
              <span>{ingestStatus.loadingVolumes ? "偵測中…" : "重新偵測記憶卡"}</span>
            </button>
          )}
        </div>
      )}

      <div className="header-actions">
        {activity}
        {workspace === "cull" && filterBar && (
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
