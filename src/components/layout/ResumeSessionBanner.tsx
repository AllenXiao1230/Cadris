import { activeFilterChips } from "../gallery/AdvancedFilters";
import { readPortableView } from "../../lib/portableReview";
import { labels } from "../../lib/constants";
import type { ReviewSession } from "../../types/photo";

type Props = {
  session: ReviewSession;
  photoName: string;
  reviewedCount: number;
  totalCount: number;
  resultCount: number;
  problem: string;
  missing: boolean;
  onResume: () => void;
  onNext: () => void;
  onFirst: () => void;
  onDismiss: () => void;
};

export function ResumeSessionBanner({ session, photoName, reviewedCount, totalCount, resultCount, problem, missing,
  onResume, onNext, onFirst, onDismiss }: Props) {
  const filter = session.activeFilter;
  const saved = readPortableView(session.workspace);
  const conditions = saved ? [saved.search && "搜尋「" + saved.search + "」",
    ...activeFilterChips(saved.advancedFilter).map(chip => chip.label)].filter(Boolean).join(" · ") : "";
  return <section className="resume-session-banner" aria-label="續接上次審片位置">
    <div>
      <strong>{session.device && session.device + " · "}{session.pausedAt ? "暫停於" : "上次停在"} {photoName}</strong>
      <span>{session.updatedAt && new Date(session.updatedAt * 1000).toLocaleString() + " · "}
        全圖庫已審 {reviewedCount} / {totalCount} 張{filter && filter !== "all" && " · 篩選「" + labels[filter] + "」"}</span>
      {conditions && <span className="resume-conditions" title={conditions}>{conditions}</span>}
      {problem && <span>目前篩選結果 {resultCount} 張</span>}
      {(problem || missing) && <span role="alert">{problem || "原照片不在圖庫中，已保留上次紀錄。"}</span>}
    </div>
    <div className="resume-session-actions">
      {problem || missing ? <button className="resume-primary" onClick={onFirst}>從頭找未審</button> :
        <>
          <button className="resume-primary" onClick={onResume}>{session.workspace ? "接續原畫面" : "跳回上次位置"}</button>
          <button onClick={onNext}>從下一張未審開始</button>
        </>}
      <button onClick={onDismiss}>{problem || missing ? "清除條件" : "留在開頭"}</button>
    </div>
  </section>;
}
