import type { ThumbnailWarmupProgress } from "../../types/photo";

type ThumbnailWarmupBarProps = {
  progress: ThumbnailWarmupProgress;
};

export function ThumbnailWarmupBar({ progress }: ThumbnailWarmupBarProps) {
  const clamped = Math.min(progress.processed, progress.total);
  const percent = progress.total ? Math.round((clamped / progress.total) * 100) : 0;

  return (
    <section
      className="warmup-progress-bar"
      role="status"
      aria-live="polite"
      aria-label={`首次開啟照片縮圖進度 ${clamped} / ${progress.total}（${percent}%）`}
    >
      <div className="warmup-progress-copy">
        <strong>首次開啟：正在背景建立照片縮圖快取</strong>
        <span>可立即開始篩選，畫面中的照片會優先載入</span>
      </div>
      <div className="warmup-progress-meter">
        <progress aria-label="縮圖快取建立進度" max={progress.total || 1} value={clamped} />
        <output>{clamped} / {progress.total} · {percent}%</output>
      </div>
    </section>
  );
}
