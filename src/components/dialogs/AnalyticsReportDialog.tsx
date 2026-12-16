import { moveRadioFocus } from "../../lib/radioKeys";
import { useDialogFocus } from "../../hooks/useDialogFocus";
import { useMemo, useState } from "react";
import { computeLibraryAnalytics, formatAnalyticsMarkdown, type AnalyticsBucket } from "../../lib/analytics";
import { bytes } from "../../lib/format";
import type { AssistanceResult, Photo } from "../../types/photo";
import { Icon } from "../common/Icon";

type AnalyticsReportDialogProps = {
  open: boolean;
  libraryName: string;
  allPhotos: Photo[];
  visiblePhotos: Photo[];
  assistanceByPath: ReadonlyMap<string, AssistanceResult>;
  onClose: () => void;
  onExportReport: (format: "md" | "json", content: string) => Promise<void>;
  onNotify: (message: string) => void;
};

function BucketList({ title, buckets }: { title: string; buckets: AnalyticsBucket[] }) {
  const maxTotal = buckets.reduce((max, b) => Math.max(max, b.total), 1);
  if (buckets.length === 0) return null;
  return (
    <section className="analytics-section">
      <h3>{title}</h3>
      <div className="analytics-bars">
        {buckets.slice(0, 8).map((bucket) => (
          <div className="analytics-bar-row" key={bucket.label}>
            <div className="analytics-bar-head">
              <span className="analytics-bar-label" title={bucket.label}>{bucket.label}</span>
              <span className="analytics-bar-meta">
                {bucket.total} 張 · 保留 {bucket.keep}（{bucket.keepRate.toFixed(0)}%）
              </span>
            </div>
            <div className="analytics-bar-track" aria-hidden="true">
              <div
                className="analytics-bar-fill"
                style={{ width: `${Math.max(4, Math.round((bucket.total / maxTotal) * 100))}%` }}
              />
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}

export function AnalyticsReportDialog({
  open,
  libraryName,
  allPhotos,
  visiblePhotos,
  assistanceByPath,
  onClose,
  onExportReport,
  onNotify,
}: AnalyticsReportDialogProps) {
  const dialogRef = useDialogFocus(open, onClose);
  const [scope, setScope] = useState<"all" | "filtered">("all");
  const [exporting, setExporting] = useState(false);

  const photos = scope === "all" ? allPhotos : visiblePhotos;
  const scopeLabel = scope === "all" ? "整個圖庫" : `目前篩選範圍（${visiblePhotos.length} 張）`;

  const report = useMemo(
    () => computeLibraryAnalytics(photos, scopeLabel, assistanceByPath),
    [photos, scopeLabel, assistanceByPath],
  );

  if (!open) return null;

  async function copyMarkdown() {
    const md = formatAnalyticsMarkdown(report, libraryName);
    try {
      await navigator.clipboard.writeText(md);
      onNotify("已複製 Markdown 審片統計報告至剪貼簿");
    } catch {
      onNotify("無法寫入剪貼簿，請改用匯出 .md 檔案");
    }
  }

  async function handleExport(format: "md" | "json") {
    setExporting(true);
    try {
      const content =
        format === "md"
          ? formatAnalyticsMarkdown(report, libraryName)
          : `${JSON.stringify({ libraryName, ...report }, null, 2)}\n`;
      await onExportReport(format, content);
    } finally {
      setExporting(false);
    }
  }

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onClick={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="dialog-card analytics-dialog-card"
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="analytics-dialog-title"
      >
        <div className="dialog-header">
          <div>
            <h2 id="analytics-dialog-title">審片統計與交片報告</h2>
            <p className="dialog-subtitle">
              {libraryName} · {report.total} 張（{bytes(report.totalBytes)}）
            </p>
          </div>
          <button type="button" className="icon-button" onClick={onClose} aria-label="關閉統計報告">
            <Icon name="close" />
          </button>
        </div>

        <div className="analytics-scope-row" role="radiogroup" onKeyDown={moveRadioFocus} aria-label="統計範圍">
          <button
            type="button"
            role="radio"
            aria-checked={scope === "all"}
            tabIndex={scope === "all" ? 0 : -1}
            className={scope === "all" ? "active" : ""}
            onClick={() => setScope("all")}
          >
            整個圖庫（{allPhotos.length}）
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={scope === "filtered"}
            tabIndex={scope === "filtered" ? 0 : -1}
            className={scope === "filtered" ? "active" : ""}
            onClick={() => setScope("filtered")}
          >
            目前篩選（{visiblePhotos.length}）
          </button>
        </div>

        <div className="analytics-kpi-grid">
          <div className="analytics-kpi">
            <span>保留</span>
            <strong>{report.keep}</strong>
            <small>保留率 {report.keepRate.toFixed(1)}%</small>
          </div>
          <div className="analytics-kpi">
            <span>淘汰</span>
            <strong>{report.reject}</strong>
            <small>已審 {report.reviewed} / {report.total}</small>
          </div>
          <div className="analytics-kpi">
            <span>未審</span>
            <strong>{report.unreviewed}</strong>
            <small>{report.total > 0 ? `${Math.round((report.reviewed / report.total) * 100)}% 完成` : "—"}</small>
          </div>
          <div className="analytics-kpi">
            <span>AI 品質</span>
            <strong>{report.ai.avgKeptQuality ?? "—"}</strong>
            <small>
              {report.ai.analyzedCount > 0
                ? `已析 ${report.ai.analyzedCount} · 模糊 ${report.ai.blurCount} · 閉眼 ${report.ai.blinkCount}`
                : "尚未執行 AI 分析"}
            </small>
          </div>
        </div>

        <div className="analytics-body">
          <section className="analytics-section">
            <h3>星等與色彩標籤</h3>
            <div className="analytics-pill-row">
              {report.ratings.map((item) => (
                <span className="analytics-pill" key={item.rating}>
                  {item.rating > 0 ? `${item.rating}★` : "未評"}：{item.count}
                </span>
              ))}
            </div>
            <div className="analytics-pill-row">
              {report.colorLabels.map((item) => (
                <span className="analytics-pill" key={item.label}>
                  <span className={`color-dot ${item.label}`} aria-hidden="true" />
                  {item.name}：{item.count}
                </span>
              ))}
            </div>
          </section>

          <BucketList title="相機機身" buckets={report.cameras} />
          <BucketList title="鏡頭分佈" buckets={report.lenses} />
          <BucketList title="焦段分佈" buckets={report.focalBuckets} />
          <BucketList title="光圈分佈" buckets={report.apertureBuckets} />
          <BucketList title="ISO 分佈" buckets={report.isoBuckets} />
          <BucketList title="色彩空間（ICC / EXIF）" buckets={report.colorSpaces} />
          <BucketList title="拍攝日期" buckets={report.dates} />
        </div>

        <div className="dialog-actions">
          <button type="button" onClick={() => void copyMarkdown()}>
            複製 Markdown
          </button>
          <button type="button" disabled={exporting} onClick={() => void handleExport("md")}>
            匯出 .md
          </button>
          <button type="button" disabled={exporting} onClick={() => void handleExport("json")}>
            匯出 .json
          </button>
          <button type="button" className="primary" onClick={onClose}>
            關閉
          </button>
        </div>
      </div>
    </div>
  );
}
