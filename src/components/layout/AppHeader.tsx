import type { ReactNode } from "react";
import { isMacPlatform } from "../../lib/format";
import { GLASS_CONTROL_GROUP_OPTICS } from "../../lib/glassOptics";
import { Icon } from "../common/Icon";
import { CommandMenus } from "./CommandMenus";
import type { CommandItem } from "./CommandPalette";
import { GlassLayer } from "../liquid-glass/glass-layer";

type AppHeaderProps = {
  root: string;
  scanning: boolean;
  activity: ReactNode;
  externalChanges: number;
  commands: CommandItem[];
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
      <div className="header-actions">
        {activity}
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
