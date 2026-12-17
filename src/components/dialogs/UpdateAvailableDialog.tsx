import { useLayoutEffect, useRef } from "react";
import type { AppUpdateInfo } from "../../types/photo";
import { Icon } from "../common/Icon";

type Props = {
  info: AppUpdateInfo;
  error: string | null;
  installing: boolean;
  onDismiss: () => void;
  onInstall: () => void;
  onDownload: (url: string) => void;
};

export function UpdateAvailableDialog({ info, error, installing, onDismiss, onInstall, onDownload }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  return <dialog className="settings-help update-dialog" data-glass-host="" ref={ref}
    aria-labelledby="update-heading" aria-describedby="update-summary"
    onKeyDown={event => event.stopPropagation()}
    onCancel={event => { event.preventDefault(); if (!installing) onDismiss(); }}>
    <div>
      <div className="help-heading">
        <h3 id="update-heading">有新版本可用</h3>
        <button type="button" className="icon-button" disabled={installing} aria-label="關閉更新提醒" onClick={onDismiss}>
          <Icon name="close" />
        </button>
      </div>
      <p className="update-version">Cadris <strong>v{info.latestVersion}</strong></p>
      <p id="update-summary">目前版本 v{info.currentVersion}。{info.canInstallInApp
        ? "安裝前請先儲存工作。驗證更新後，程式會重新啟動。"
        : "可前往 GitHub 發行頁查看更新並下載安裝檔。"}</p>
      {info.releaseNotes && <div className="update-notes" tabIndex={0}>{info.releaseNotes}</div>}
      {error && <p role="alert" className="ingest-danger-text">{error}</p>}
      <div className="dialog-actions">
        <button type="button" disabled={installing} onClick={onDismiss}>稍後再說</button>
        <button type="button" className={info.canInstallInApp ? "" : "primary"} disabled={installing}
          onClick={() => onDownload(info.releaseUrl)}>{info.canInstallInApp ? "發行說明" : "前往下載"}</button>
        {info.canInstallInApp && <button type="button" className="primary" disabled={installing}
          onClick={onInstall}>{installing ? "下載驗證中…" : "立即更新"}</button>}
      </div>
    </div>
  </dialog>;
}
