import type { HandoffStatus } from "../../lib/continuity";
import { useLayoutEffect, useRef, useState } from "react";
import { deviceLabel } from "../../lib/portableReview";

type Props = {
  info?: HandoffStatus;
  root: string;
  drafts: number;
  reopening: boolean;
  explorer: boolean;
  branch: string;
  onRetry: () => void;
  onReview: () => void;
  onDelivery: () => void;
  deciding: boolean;
  busy: boolean;
  error: string;
  pending: boolean;
  paused: boolean;
  onClose: () => void;
  onConfirm: (device: string) => void;
};

export function HandoffDialog({ info,root,drafts,reopening,branch,explorer,onRetry,onReview,onDelivery,deciding,busy,error,pending,paused,onClose,onConfirm }: Props) {
  const later=info && (info.xmp.length || info.bulk || info.finder || info.deliveries);
  const date=(value:number)=>new Date(value*1000).toLocaleString("zh-TW",{hour12:false});
  const ref = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState(deviceLabel);
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  return <dialog ref={ref} className="settings-help update-dialog handoff-dialog" aria-labelledby="handoff-title"
    onCancel={event => { event.preventDefault(); if (!busy && !branch) onClose(); }} onKeyDown={event => event.stopPropagation()}>
    <div>
      <h3 id="handoff-title">{reopening ? "接續圖庫工作" : "關閉圖庫並準備交接"}</h3>
      {branch && <p role="alert" className="ingest-danger-text">{branch}</p>}
      {info && <>
        <p>{root} · {info.libraryId.slice(-8)} · 修訂 {info.revision}<br/>
          {info.closedAt ? (info.device || "裝置未命名")+" · "+date(info.closedAt) : "尚無可驗證的交接紀錄"}</p>
        {info.wasDirty && <p className="ingest-danger-text">上次未正常關閉。請先核對照片和待辦。</p>}
        <section><strong>圖庫保存</strong><p>已審 {info.reviewed} / {info.total} 張 · {drafts} 份備註待存
          <br/>{busy ? "正在等待寫入與背景工作完成…" : "圖庫仍開啟，關閉時將寫回資料庫並釋放鎖定。"}</p></section>
        <section><strong>外部同步</strong>
          <p>XMP · {info.xmp.reduce((n,x)=>n+x.paths.length,0)} 張照片 · {info.xmp.length} 份側車檔</p>
          {info.bulk && <p>{info.bulk}</p>}
          {info.xmp.length>0 && <details><summary>待辦明細</summary>
            <ul>{info.xmp.map(x=><li key={x.sidecar}>{x.sidecar} · {x.paths.length} 張 · {x.error} {x.attempted && date(x.attempted)}</li>)}</ul></details>}
          <p>Finder 待辦 {info.finder} 項 · 已記錄捷徑 {info.shortcuts} 個<br/>實際標籤與捷徑差異需在對應裝置檢查。</p>
          {!branch && !deciding && <div className="dialog-actions">
            {(info.bulk || info.xmp.length>0) && <button disabled={busy} onClick={onRetry}>{info.bulk?"重新核對全部 XMP":"重試待辦 XMP"}</button>}
            <button disabled={busy} onClick={onReview}>預覽{explorer ? "捷徑" : " Finder 標籤"}</button></div>}
        </section>
        <section><strong>未完成交付 · {info.deliveries} 批</strong>
          {info.deliveries>0 && !branch && !deciding && <button disabled={busy} onClick={onDelivery}>查看交付紀錄</button>}</section>
      </>}
      {!reopening && <p>{pending ? "尚未選擇接續方式，將保留上次的審片位置。" :
        paused ? "工作階段已暫停，將保留暫停時的位置。" :
        "儲存目前的照片位置、檢視與篩選條件，並停止圖庫背景工作。"}
        請等圖庫關閉後再從系統安全退出磁碟。</p>}
      {!reopening && !deciding && !pending && !paused && <label>這台裝置的顯示名稱
        <input maxLength={32} value={name} disabled={busy} onChange={event => setName(event.target.value)} />
      </label>}
      {error && <p role="alert" className="ingest-danger-text">{error}</p>}
      <div className="dialog-actions">
        {!reopening && <button disabled={busy} onClick={onClose}>取消</button>}
        <button disabled={busy || (!info && !error)} className="primary" onClick={() => onConfirm(name.trim() || deviceLabel())}>
          {reopening ? "確認開啟這份圖庫" : busy ? "正在關閉圖庫…" : later ? "保留待辦並關閉" : error ? "重試交接" : "儲存並關閉"}
        </button>
      </div>
    </div>
  </dialog>;
}
