import { Icon } from "../common/Icon";

type ReviewCompleteBannerProps = {
  totalCount: number;
  onInspectKeep: () => void;
  onCompareCandidates: () => void;
  onOpenCopyPicks: () => void;
  onOpenExportSettings: () => void;
  onDismiss: () => void;
};

export function ReviewCompleteBanner({
  totalCount,
  onInspectKeep,
  onCompareCandidates,
  onOpenCopyPicks,
  onOpenExportSettings,
  onDismiss,
}: ReviewCompleteBannerProps) {
  return (
    <section className="review-complete" aria-label="第一輪篩選完成">
      <div>
        <strong>第一輪篩選完成</strong>
        <span>{totalCount} 張照片都有決定；接著檢查保留結果、複製精選檔，或開啟匯出設定。</span>
      </div>
      <div>
        <button type="button" onClick={onInspectKeep}>檢查保留</button>
        <button type="button" onClick={onCompareCandidates}>比較候選</button>
        <button type="button" onClick={onOpenCopyPicks}>複製精選檔</button>
        <button type="button" onClick={onOpenExportSettings}>開啟匯出設定</button>
        <button type="button" className="icon-button" onClick={onDismiss} aria-label="關閉第一輪完成提示" title="關閉">
          <Icon name="close" />
        </button>
      </div>
    </section>
  );
}
