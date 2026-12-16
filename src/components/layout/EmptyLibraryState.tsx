import { defaultShortcuts } from "../../lib/constants";
import { shortcutLabel } from "../../lib/format";
import type { RecentLibrary, ShortcutMap } from "../../types/photo";
import { Icon } from "../common/Icon";
import { GlassLayer } from "../liquid-glass/glass-layer";

type EmptyLibraryStateProps = {
  root: string;
  scanning: boolean;
  shortcuts?: ShortcutMap;
  recentLibraries?: RecentLibrary[];
  onChooseFolder: () => void;
  onOpenIngest?: () => void;
  onOpenRecent?: (path: string) => void;
  onRemoveRecent?: (path: string) => void;
};

export function EmptyLibraryState({
  root,
  scanning,
  shortcuts = defaultShortcuts,
  recentLibraries = [],
  onChooseFolder,
  onOpenIngest,
  onOpenRecent,
  onRemoveRecent,
}: EmptyLibraryStateProps) {
  const keepKey = shortcutLabel(shortcuts.keep);
  const rejectKey = shortcutLabel(shortcuts.reject);
  const clearKey = shortcutLabel(shortcuts.unreviewed);
  return (
    <section className="empty empty-guide" aria-labelledby="empty-guide-title">
      {root ? (
        <div className="empty-guide-mark" aria-hidden="true">
          <Icon name="folder" />
        </div>
      ) : (
        <img src="/cadris-logo.svg" alt="" aria-hidden="true" className="empty-guide-logo" />
      )}
      <h1 id="empty-guide-title">{root ? "這個資料夾沒有可檢視的照片" : "從一個照片資料夾開始"}</h1>
      <p className="empty-lede">
        {root
          ? "請選擇另一個含有 JPEG、PNG、HEIC、TIFF、WebP 或 RAW 照片的資料夾。"
          : "直接開啟資料夾選片，原始照片會留在原處。"}
      </p>
      <div className="empty-actions">
        <button
          type="button"
          data-glass-host=""
          className="primary open-library-button"
          onClick={onChooseFolder}
          disabled={scanning}
          aria-label={root ? "選擇另一個照片資料夾" : "開啟照片資料夾"}
        >
          <GlassLayer material="tinted" pull />
          <Icon name="folder" />
          <span>{root ? "選擇另一個資料夾" : "開啟照片資料夾"}</span>
        </button>
        {onOpenIngest && (
          <button
            type="button"
            className="open-ingest-button"
            onClick={onOpenIngest}
            disabled={scanning}
            aria-label="從記憶卡多卡讀取備份並依拍攝時間重命名"
          >
            <Icon name="layers" />
            <span>從記憶卡讀取備份</span>
          </button>
        )}
      </div>
      {root ? (
        <p className="empty-help">照片載入後即可使用 {keepKey}、{rejectKey}、{clearKey} 和 0–5 快速篩選。</p>
      ) : (
        <>
          <p className="empty-help">選片快捷鍵</p>
          <p className="empty-shortcuts" aria-label="快速鍵說明">
            <span><kbd>{keepKey}</kbd> 保留</span>
            <span><kbd>{rejectKey}</kbd> 淘汰</span>
            <span><kbd>{clearKey}</kbd> 清除</span>
            <span><kbd>0–5</kbd> 星等</span>
          </p>
          {recentLibraries.length > 0 && onOpenRecent && (
            <div className="recent-libraries" aria-label="最近開啟的圖庫">
              <h2>最近開啟的圖庫</h2>
              <ul>
                {recentLibraries.slice(0, 5).map((entry) => (
                  <li key={entry.path}>
                    <button
                      type="button"
                      className="recent-library-button"
                      disabled={scanning}
                      onClick={() => onOpenRecent(entry.path)}
                      title={entry.path}
                    >
                      <strong>{entry.name}</strong>
                      <span>
                        {entry.reviewedCount} / {entry.totalCount} 張已審
                      </span>
                    </button>
                    {onRemoveRecent && (
                      <button
                        type="button"
                        className="recent-library-remove"
                        onClick={() => onRemoveRecent(entry.path)}
                        aria-label={`從最近清單移除 ${entry.name}`}
                        title="從最近清單移除"
                      >
                        <Icon name="close" />
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </>
      )}
    </section>
  );
}
