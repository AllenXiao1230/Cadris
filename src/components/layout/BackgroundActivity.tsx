import { useEffect, useRef, useState } from "react";
import { bytes } from "../../lib/format";
import { formatSpeed } from "../../lib/ingestPresets";
import type { IngestProgressEvent } from "../../types/ingest";
import type { AiAnalysisProgress, AiDownloadProgress, ScanProgress, SemanticIndexProgress, ThumbnailWarmupProgress } from "../../types/photo";

type ActivityProps = {
  root: string;
  scan: ScanProgress | null;
  thumbnails: ThumbnailWarmupProgress | null;
  analysis: AiAnalysisProgress | null;
  index: SemanticIndexProgress | null;
  aiDownload: AiDownloadProgress | null;
  semanticDownload: AiDownloadProgress | null;
  ingest?: IngestProgressEvent | null;
  onOpenIngest?: () => void;
};

type Job = {
  title: string;
  label: string;
  detail: string;
  processed: number;
  total: number;
  download?: boolean;
  onClick?: () => void;
};

function activeJobs({ root, scan, thumbnails, analysis, index, aiDownload, semanticDownload, ingest, onOpenIngest }: ActivityProps) {
  const jobs: Job[] = [];
  if (ingest && !ingest.done) {
    jobs.push({
      title: "多卡讀取備份",
      label: "多卡讀取備份進度",
      detail: `${ingest.processedFiles}/${ingest.totalFiles} 檔 · ${formatSpeed(ingest.speedBps)}`,
      processed: ingest.copiedBytes,
      total: ingest.totalBytes,
      download: true,
      onClick: onOpenIngest,
    });
  }
  if (scan) jobs.push({ ...scan, title: "掃描圖庫", label: scan.phase, detail: scan.phase });
  if (analysis && !analysis.done && analysis.root === root) {
    const engine = ({ "onnx-directml": "DirectML", "onnx-coreml": "CoreML", "onnx-cpu": "CPU" } as Record<string, string>)[analysis.engine] ?? "本機視覺引擎";
    jobs.push({ ...analysis, title: "AI 分析", label: "AI 照片品質分析進度", detail: `檢查對焦與模糊 · ${engine}` });
  }
  if (index && !index.done && index.root === root) {
    jobs.push({ ...index, title: "語意索引", label: "語意索引進度", detail: `已索引 ${index.indexed} 張` });
  }
  if (thumbnails && !thumbnails.done && thumbnails.root === root) {
    jobs.push({ ...thumbnails, title: "建立縮圖", label: "首次開啟照片縮圖進度", detail: `新增 ${thumbnails.newlyGenerated} 張縮圖，可繼續選片` });
  }
  for (const [title, progress] of [["下載 AI 模型", aiDownload], ["下載語意模型", semanticDownload]] as const) {
    if (progress && !progress.done) jobs.push({
      title, label: title, detail: progress.modelName, processed: progress.downloadedBytes,
      total: progress.totalBytes, download: true,
    });
  }
  return jobs;
}

function describe(job: Job) {
  const count = job.total ? Math.min(job.processed, job.total) : job.processed;
  const format = (n: number) => job.download ? (n ? bytes(n) : "0 KB") : String(n);
  const percent = job.total ? Math.round(count / job.total * 100) : null;
  const progress = job.total ? `${format(count)} / ${format(job.total)}` : count ? format(count) : "準備中";
  return {
    label: `${job.label} ${progress}${percent === null ? "" : `（${percent}%）`}`,
    text: percent === null ? progress : `${progress} · ${percent}%`,
  };
}

function Meter({ job }: { job: Job }) {
  return <progress aria-label={job.title} max={job.total || undefined} value={job.total ? job.processed : undefined} />;
}

export function BackgroundActivity(props: ActivityProps) {
  const jobs = activeJobs(props);
  return jobs.length ? <ActivityMenu key={props.root} jobs={jobs} /> : null;
}

function ActivityMenu({ jobs }: { jobs: Job[] }) {
  const [open, setOpen] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const first = jobs[0];
  const summary = describe(first);

  useEffect(() => {
    if (!open) return;
    const outside = (event: Event) => {
      if (!host.current?.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      trigger.current?.focus();
    };
    document.addEventListener("keydown", escape, true);
    document.addEventListener("pointerdown", outside);
    document.addEventListener("focusin", outside);
    return () => {
      document.removeEventListener("keydown", escape, true);
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("focusin", outside);
    };
  }, [open]);

  return (
    <div ref={host} className="activity-menu">
      <button type="button" ref={trigger} aria-expanded={open} aria-controls={open ? "activity-list" : undefined}
        aria-label={`背景工作，${jobs.length} 項`} aria-description={summary.label} onClick={() => setOpen(!open)}>
        <span className="activity-title">{first.title}{jobs.length > 1 && <b>+{jobs.length - 1}</b>}</span>
        <span className="activity-count" role="status" aria-live="off" aria-label={summary.label}>{summary.text}</span>
        <Meter job={first} />
        <svg viewBox="0 0 12 8" width="12" height="8" aria-hidden="true">
          <path d="M1 1.5 6 6.5 11 1.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {open && (
        <section id="activity-list" aria-label="背景工作明細" tabIndex={0}>
          <h2>背景工作</h2>
          {jobs.map((job) => (
            <div key={job.title} className="activity-row">
              <strong>{job.title}</strong>
              <span>{describe(job).text}</span>
              <Meter job={job} />
              <small>{job.detail}</small>
              {job.onClick && (
                <button
                  type="button"
                  className="ingest-mini-btn"
                  onClick={() => {
                    setOpen(false);
                    job.onClick?.();
                  }}
                >
                  開啟備份視窗
                </button>
              )}
            </div>
          ))}
        </section>
      )}
    </div>
  );
}
