import type { ScanProgress } from "../../types/photo";
import { Icon } from "../common/Icon";

type ScanProgressDialogProps = {
  progress: ScanProgress;
};

export function ScanProgressDialog({ progress }: ScanProgressDialogProps) {
  const clamped = progress.total ? Math.min(progress.processed, progress.total) : 0;

  return (
    <div className="scan-progress-backdrop">
      <section className="scan-progress-dialog" aria-labelledby="scan-progress-title" aria-describedby="scan-progress-status">
        <div className="scan-progress-heading">
          <span className="scan-progress-mark" aria-hidden="true">
            <Icon name="folder" />
          </span>
          <div>
            <h2 id="scan-progress-title">正在載入圖庫</h2>
            <p id="scan-progress-status" role="status" aria-live="polite" aria-label={`${progress.phase} ${progress.processed} / ${progress.total}`}>
              {progress.phase}
            </p>
          </div>
        </div>
        <progress aria-label="圖庫載入進度" max={progress.total || undefined} value={progress.total ? clamped : undefined} />
        <div className="scan-progress-meta">
          <output>{progress.total ? `${clamped} / ${progress.total}` : "準備中"}</output>
          <span>{progress.total ? `${Math.round((clamped / progress.total) * 100)}%` : "請稍候"}</span>
        </div>
      </section>
    </div>
  );
}
