import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import type { ScanProgress } from "../../types/photo";
import { Icon } from "../common/Icon";
import { GlassLayer } from "../liquid-glass/glass-layer";

type ScanProgressDialogProps = {
  progress: ScanProgress;
};

export function ScanProgressDialog({ progress }: ScanProgressDialogProps) {
  const clamped = progress.total ? Math.min(progress.processed, progress.total) : 0;
  const percent = progress.total ? Math.round((clamped / progress.total) * 100) : null;
  const countText = progress.total
    ? `${clamped} / ${progress.total}`
    : progress.processed > 0
      ? `已找到 ${progress.processed} 張照片`
      : "準備中";

  return (
    <div className="scan-progress-backdrop">
      <section data-glass-host="" className="scan-progress-dialog" aria-labelledby="scan-progress-title" aria-describedby="scan-progress-status">
        <GlassLayer material="clear" blur={5} tint={0.74} swell={false} optics={GLASS_DIALOG_OPTICS} />
        <div className="scan-progress-heading">
          <span className="scan-progress-mark" aria-hidden="true">
            <Icon name="folder" />
          </span>
          <div>
            <h2 id="scan-progress-title">{progress.isFirstOpen ? "首次開啟圖庫" : "正在載入圖庫"}</h2>
            <p id="scan-progress-status" role="status" aria-live="polite" aria-label={`${progress.phase} ${progress.processed} / ${progress.total}`}>
              {progress.phase}
            </p>
          </div>
        </div>
        <progress aria-label="圖庫載入進度" max={progress.total || undefined} value={progress.total ? clamped : undefined} />
        <div className="scan-progress-meta">
          <output>{countText}</output>
          <span>{percent !== null ? `${percent}%` : "請稍候"}</span>
        </div>
        {progress.isFirstOpen && (
          <p className="scan-progress-hint">首次開啟會建立本機索引與縮圖快取，之後重新開啟將大幅加速。</p>
        )}
      </section>
    </div>
  );
}
