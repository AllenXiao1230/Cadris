import { labels } from "../../lib/constants";
import type { Decision } from "../../types/photo";

type ResumeSessionBannerProps = {
  photoName: string;
  activeFilter?: "all" | Decision;
  reviewedCount: number;
  totalCount: number;
  onResume: () => void;
  onDismiss: () => void;
};

export function ResumeSessionBanner({
  photoName,
  activeFilter,
  reviewedCount,
  totalCount,
  onResume,
  onDismiss,
}: ResumeSessionBannerProps) {
  const filterNote = activeFilter && activeFilter !== "all" ? ` · 篩選「${labels[activeFilter]}」` : "";
  return (
    <section className="resume-session-banner" aria-label="續接上次審片位置">
      <div>
        <strong>上次停在 {photoName}</strong>
        <span>
          已審 {reviewedCount} / {totalCount} 張{filterNote}，要跳回上次的審片位置嗎？
        </span>
      </div>
      <div className="resume-session-actions">
        <button type="button" className="resume-primary" onClick={onResume}>
          跳回上次位置
        </button>
        <button type="button" onClick={onDismiss}>
          留在開頭
        </button>
      </div>
    </section>
  );
}
