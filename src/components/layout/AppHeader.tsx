import { Icon } from "../common/Icon";

type AppHeaderProps = {
  root: string;
  scanning: boolean;
  externalChanges: number;
  onChooseFolder: () => void;
  onRefreshLibrary: () => void;
  onOpenSettings: () => void;
};

export function AppHeader({
  root,
  scanning,
  externalChanges,
  onChooseFolder,
  onRefreshLibrary,
  onOpenSettings,
}: AppHeaderProps) {
  return (
    <header>
      <div className="brand" aria-label="Cadris">
        <img src="/cadris-logo.svg" alt="" />
      </div>
      <button
        type="button"
        className="primary icon-button"
        onClick={onChooseFolder}
        disabled={scanning}
        aria-label={root ? "更換照片資料夾" : "從資料夾開啟圖庫"}
        title={root ? "更換照片資料夾" : "從資料夾開啟圖庫"}
      >
        <Icon name="folder" />
      </button>
      <span title={root}>{root ? root.split(/[\\/]/).pop() : "未開啟圖庫"}</span>
      {root && externalChanges > 0 && (
        <button
          className="library-refresh icon-button"
          type="button"
          disabled={scanning}
          onClick={onRefreshLibrary}
          aria-label={`${externalChanges} 項外部更新，重新整理`}
          title="重新整理"
        >
          <Icon name="refresh" />
          <span>{externalChanges}</span>
        </button>
      )}
      <button type="button" className="settings-button icon-button" onClick={onOpenSettings} aria-label="設定" title="設定">
        <Icon name="settings" />
      </button>
    </header>
  );
}
