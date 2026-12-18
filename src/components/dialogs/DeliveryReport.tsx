import { useLayoutEffect, useRef, useState } from "react";
import type { FeedbackPreview } from "../../lib/tauriApi";

export type DeliveryReportData = {
  title: string;
  summary: string;
  errors?: string[];
  feedback?: FeedbackPreview;
  action?: string;
  execute?: () => Promise<void>;
};

function describe(value: { decision: string; rating: number; note: string }) {
  const flag = value.decision === "keep" ? "保留" : value.decision === "reject" ? "淘汰" : "未選";
  return flag + " · " + value.rating + " 星" + (value.note ? " · " + value.note : "");
}

export function DeliveryReport({ data, close }: { data: DeliveryReportData; close: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const rows = data.feedback?.rows;
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  return <dialog ref={ref} className="settings-help update-dialog reviewed-sync-dialog" data-glass-host=""
    aria-labelledby="delivery-report-title" onKeyDown={event => event.stopPropagation()}
    onCancel={event => { event.preventDefault(); if (!busy) close(); }}>
    <div>
      <h3 id="delivery-report-title">{data.title}</h3>
      <p role="status">{data.summary}</p>
      {data.feedback?.legacy && <p role="alert">舊版回覆沒有挑片包識別碼。請先確認目前圖庫及每個檔名。</p>}
      {rows && rows.length > 0 && <ol className="client-replies">
        {rows.map((r, i) => <li key={i}>
          <strong>{r.path}</strong>{r.batch && " · 批次 " + r.batch.slice(0, 10)}
          <div>客戶　{describe(r)}{r.previous && !r.changed && "（相同）"}</div>
          {r.previous && r.changed && <div>上次　{describe(r.previous)}</div>}
          {r.photographer && <div>我的　{describe(r.photographer)}</div>}
        </li>)}
      </ol>}
      {data.errors && <ul>{data.errors.map((message, i) => <li key={i}>{message}</li>)}</ul>}
      {error && <p role="alert">{error}</p>}
      <div className="dialog-actions">
        <button disabled={busy} onClick={close}>{data.action ? "取消" : "關閉"}</button>
        {data.execute && <button disabled={busy} className="primary" onClick={async () => {
          setBusy(true);
          try { await data.execute?.(); }
          catch (reason) { setError(String(reason)); }
          finally { setBusy(false); }
        }}>{busy ? "處理中…" : data.action}</button>}
      </div>
    </div>
  </dialog>;
}
