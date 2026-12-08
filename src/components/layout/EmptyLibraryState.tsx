import { Icon } from "../common/Icon";

type EmptyLibraryStateProps = {
  root: string;
  scanning: boolean;
  onChooseFolder: () => void;
};

export function EmptyLibraryState({ root, scanning, onChooseFolder }: EmptyLibraryStateProps) {
  return (
    <section className="empty empty-guide" aria-labelledby="empty-guide-title">
      <div className="empty-guide-mark" aria-hidden="true">
        <Icon name="folder" />
      </div>
      <h1 id="empty-guide-title">{root ? "這個資料夾沒有可檢視的照片" : "從一個照片資料夾開始"}</h1>
      <p className="empty-lede">
        {root
          ? "請選擇另一個含有 JPEG、HEIC、TIFF、WebP 或 RAW 照片的資料夾。"
          : "快速完成第一輪篩選；Cadris 不會移動或刪除你的原始照片。"}
      </p>
      <button
        type="button"
        className="primary open-library-button"
        onClick={onChooseFolder}
        disabled={scanning}
        aria-label={root ? "選擇另一個照片資料夾" : "開啟照片資料夾"}
      >
        <Icon name="folder" />
        <span>{root ? "選擇另一個資料夾" : "開啟照片資料夾"}</span>
      </button>
      {root ? (
        <p className="empty-help">照片載入後即可使用 Z、X、U 和 0–5 快速篩選。</p>
      ) : (
        <>
          <p className="empty-help">開始後可用鍵盤快速決定：</p>
          <p className="empty-shortcuts" aria-label="快速鍵說明">
            <span><kbd>Z</kbd> 保留</span>
            <span><kbd>X</kbd> 淘汰</span>
            <span><kbd>U</kbd> 清除</span>
            <span><kbd>0–5</kbd> 星等</span>
          </p>
        </>
      )}
    </section>
  );
}
