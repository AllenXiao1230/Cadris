import type {SyncPreview} from "../../lib/continuity";
import { useLayoutEffect, useRef, useState } from "react";
import { tauriApi } from "../../lib/tauriApi";
import type { NativeSyncStatus, ReviewedSyncResult } from "../../types/photo";

type Props = {
  root: string;
  keep: number;
  reject: number;
  explorer: boolean;
  onStatus: (status: NativeSyncStatus) => void;
  onClose: () => void;
};

export function ReviewedSyncDialog({ root, keep, reject, explorer, onStatus, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<ReviewedSyncResult>();
  const [error, setError] = useState("");
  const [preview,setPreview] = useState<SyncPreview>();
  const [refresh,setRefresh] = useState(0);
  const [page,setPage] = useState(0);
  useLayoutEffect(() => {
    let active=true;
    setPreview(undefined);
    setPage(0);
    void tauriApi.previewReviewedItems(root,keep,reject).then(value=>{
      if(active) setPreview(value);
    }).catch(reason=>{if(active) setError(String(reason));});
    return () => {active=false;};
  },[root,keep,reject,refresh]);
  const cleanup = keep + reject === 0;
  const summary = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!busy && (result || error)) summary.current?.focus();
  }, [busy, result, error]);

  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);

  async function sync() {
    if (busy) return;
    if(!preview?.token){setError("");setRefresh(n=>n+1);return;}
    setBusy(true);
    setError("");
    setResult(undefined);
    try {
      const next = await tauriApi.syncReviewedItems(root, keep, reject,preview.token);
      const status = await tauriApi.nativeSyncStatus(root).catch(() => null);
      if (status) onStatus(status);
      setResult(next);
      if(next.failed) setRefresh(n=>n+1);
    } catch (cause) {
      setPreview(undefined);
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function openFolder() {
    setError("");
    try {
      await tauriApi.openReviewedFolder(root);
    } catch (cause) {
      setError(String(cause));
    }
  }

  return (
    <dialog
      ref={ref}
      className="settings-help update-dialog reviewed-sync-dialog"
      aria-labelledby="reviewed-sync-title"
      onCancel={event => { event.preventDefault(); if (!busy) onClose(); }}
      onKeyDown={event => event.stopPropagation()}
    >
      <div>
        <h3 id="reviewed-sync-title">同步已審項目到{explorer ? "檔案總管" : " Finder"}</h3>
        {!result && <>
          <p className="update-version">保留 {keep} 張 · 淘汰 {reject} 張</p>
          <p>{cleanup && !explorer ? "圖庫目前沒有已審照片，將清除先前同步的 Finder 旗標及星等。" : cleanup
            ? "圖庫目前沒有已審照片。這會清除上次同步的捷徑，保留手動修改的捷徑和其他檔案。"
            : "同步整個圖庫中已標為保留或淘汰的照片，不受目前篩選條件限制。"}</p>
          {explorer ? !cleanup && <>
            <p>在圖庫的「Cadris 已審」資料夾下，依「保留」和「淘汰」建立捷徑。捷徑名稱包含星等和色標，原檔不變。</p>
            <p>重新同步會移除已過期的捷徑，保留手動修改的捷徑。</p>
          </> : <p>將旗標、星等和色標寫入原檔的 Finder 標籤，保留其他標籤和影像內容。</p>}
        </>}
        {!busy && !preview && !error && <p>正在讀取目前裝置的同步狀態…</p>}
        {preview && !busy && (!result || result.failed>0) && <>
          <strong>本次差異</strong>
          <p>{["新增","變更","移除","無需更新","衝突","不可用"].map(action=>action+" "+preview.rows.filter(r=>r.action===action).length).join(" · ")}</p>
          <ul aria-label="同步差異">{preview.rows.slice(page*50,page*50+50).map((row,i)=>
            <li key={i}><strong>{row.action}</strong> {row.path} · {row.detail}</li>)}</ul>
          {preview.rows.length>50 && <div className="dialog-actions">
            <button disabled={!page} onClick={()=>setPage(page-1)}>上一頁</button>
            <button disabled={(page+1)*50>=preview.rows.length} onClick={()=>setPage(page+1)}>下一頁</button></div>}
        </>}
        <div role="status" ref={summary} tabIndex={-1}>
          {error && <p role="alert" className="ingest-danger-text">{error}</p>}
          {busy && <p>核對來源並同步中，請保持圖庫連線…</p>}
          {result && <>
            <p className="update-version">{result.failed ? "部分項目未同步" : "同步完成"}</p>
            <p>已同步 {result.synced} 張{explorer ? <> · 已移除 {result.removed} 個舊捷徑</> : <> · 已處理 {result.removed} 張取消旗標的照片</>} · 失敗 {result.failed} 項</p>
            {result.failed > 0 && explorer && <p>部分舊捷徑可能仍在資料夾中。請檢查以下項目後重新同步。</p>}
          </>}
        </div>
        {result && result.issues.length > 0 && (
          <ul aria-label="同步失敗項目">
            {result.issues.map((issue, index) => <li key={index}>{issue}</li>)}
            {result.failed > result.issues.length && <li>另有 {result.failed - result.issues.length} 項未列出</li>}
          </ul>
        )}
        <div className="dialog-actions">
          <button disabled={busy} onClick={onClose}>{result ? "關閉" : "取消"}</button>
          {explorer && result && <button onClick={() => void openFolder()}>開啟捷徑資料夾</button>}
          {(!result || result.failed > 0) && (
            <button disabled={busy || (!preview?.token && !error)} className="primary" onClick={() => void sync()}>
              {busy ? "同步中…" : error && !preview ? "重新預覽" : result || error ? "重試" : cleanup ? (explorer ? "清除舊捷徑" : "清除舊旗標") : "開始同步"}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
