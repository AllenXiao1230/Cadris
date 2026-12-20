import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { tauriApi } from "../../lib/tauriApi";
import { formatStorageBytes as bytes } from "../../lib/format";
import type { ArchiveRecord, AuditProgress, CheckRequest, CopyAudit } from "../../lib/continuity";
import type { DeliveryBatch } from "../../lib/clientDelivery";

type Props = {onClose:()=>void; onBusy?:(busy:boolean)=>void; delivery?:DeliveryBatch; library?:string};
const filters = [{name:"Cadris 唯讀核對清單",extensions:["cadris-check"]}];
const labels:Record<string,string> = {primary:"主碟", secondary:"副碟", verified:"一致", missing:"缺少",
  conflict:"內容不同", unreadable:"無法讀取", unchecked:"未檢查"};
const date = (seconds:number) => new Date(seconds*1000).toLocaleString("zh-TW",{hour12:false});
const initial:CheckRequest = {id:"",role:"primary",primary:"",secondary:"",source:"",newCopy:false};

export function CopyAuditDialog({delivery,library,onClose,onBusy}:Props) {
  const ref=useRef<HTMLDialogElement>(null);
  const [records,setRecords]=useState<ArchiveRecord[]>([]);
  const [request,setRequest]=useState<CheckRequest>(()=>delivery ? {...initial,library,id:delivery.id}:initial);
  const [result,setResult]=useState<CopyAudit>();
  const [message,setMessage]=useState("");
  const [error,setError]=useState("");
  const [busy,setBusy]=useState(false);
  const [progress,setProgress]=useState<AuditProgress>();
  const [page,setPage]=useState(0);
  const [all,setAll]=useState(false);
  const record=records.find(r=>r.id===request.id);
  const both=!!(record?.secondary || request.imported);
  const rows=result?.rows.filter(r=>all || r.status!=="verified") ?? [];
  const paths={primary:request.primary || delivery?.destination || record?.primary,secondary:request.secondary || record?.secondary};
  useLayoutEffect(()=>{
    const dialog=ref.current!;
    dialog.showModal();
    return ()=>dialog.close();
  },[]);
  useEffect(()=>{
    let live=true;
    if(!delivery) void tauriApi.listBackupHistory().then(items=>{
      if(!live)return;
      setRecords(items);
      const first=items.find(r=>!r.error);
      if(first)setRequest(current=>current.imported?current:{...initial,id:first.id});
    }).catch(e=>{if(live)setError(String(e));});
    const listener=listen<AuditProgress>("cadris://copy-audit",event=>{if(live)setProgress(event.payload);});
    return ()=>{live=false;void listener.then(stop=>stop()).catch(()=>{});};
  },[delivery]);

  function change(next:Partial<CheckRequest>){
    setRequest({...request,...next});
    setResult(undefined);
    setMessage("");
    setError("");
    setPage(0);
  }
  async function run(token?:string){
    if(busy)return;
    setError("");setBusy(true);onBusy?.(true);setProgress(undefined);setPage(0);
    setMessage(token?"重新驗證計畫並補缺中…":"正在唯讀復查…");
    setResult(undefined);
    try{
      const report=await tauriApi.checkBackupCopies(request,token);
      setResult(report);
      setAll(report.verified===report.rows.length);
    }catch(e){setError(String(e));}
    finally{setMessage("");setBusy(false);onBusy?.(false);}
  }
  async function choose(role:"primary"|"secondary"){
    try{
      const path=await open({directory:true,multiple:false,title:"選擇"+labels[role]+"根目錄"});
      if(path)change({[role]:path});
    }catch(e){setError(String(e));}
  }
  async function checklist(load:boolean){
    try{
      if(load){
        const file=await open({filters,multiple:false});
        if(file)change({...initial,imported:file});
      }else{
        const path=await save({filters,defaultPath:request.id+".cadris-check"});
        if(!path)return;
        await tauriApi.exportBackupChecklist(request.id,path);
        setMessage("已匯出唯讀清單，包含相對檔名和摘要。");
      }
    }catch(e){setError(String(e));}
  }
  return <dialog ref={ref} className="settings-help update-dialog copy-audit" aria-labelledby="copy-audit-title"
    onCancel={e=>{e.stopPropagation();e.preventDefault();if(!busy)onClose();}} onKeyDown={e=>e.stopPropagation()}>
    <div>
      <h3 id="copy-audit-title">{delivery?"精選副本復查":"歷史批次"}</h3>
      <p>逐檔比對內容摘要。復查不會退出磁碟，也不代表可以清空記憶卡。</p>
      <fieldset disabled={busy}>
        {!delivery && <>
          <div className="audit-line">
            <label>備份批次 <select value={request.id} onChange={e=>change({...initial,id:e.target.value,imported:undefined})}>
              <option value="">選擇本機紀錄</option>
              {records.map(r=><option key={r.id} value={r.id}>{r.created?date(r.created):"無法讀取"} · {r.id.slice(-8)} · {r.count} 檔</option>)}
            </select></label>
            <button onClick={()=>void checklist(true)}>開啟核對清單</button>
            {record && !record.error && <button onClick={()=>void checklist(false)}>匯出唯讀清單</button>}
          </div>
          {!records.length && !request.imported && <p>尚無完成清單。舊批次證據不足，無法事後推定備份範圍。</p>}
          {record && <p>{record.id} · {record.verification==="readBack"?"當時已回讀":"當時僅核對來源"} · 排除 {record.excluded} 檔</p>}
          {record?.error && <p role="alert">證據不足 · {record.error}</p>}
          {request.imported && <p>外部清單僅供唯讀核對，請指定目的地。{request.imported}</p>}
        </>}
        {delivery && <p>{delivery.id} · {date(delivery.started)}</p>}
        {(request.id || request.imported) && !record?.error && <>
          {(["primary","secondary"] as const).map(role=>(role==="primary" || both) && <div key={role} className="audit-path">
            <strong>{labels[role]}</strong><span>{paths[role] || "未指定"}</span>
            <button onClick={()=>void choose(role)}>重選{labels[role]}</button>
          </div>)}
          <div className="audit-line">
            {both && <label>檢查範圍 <select value={request.role} onChange={e=>change({role:e.target.value,newCopy:false})}>
              <option value="primary">主碟</option><option value="secondary">副碟</option><option value="both">兩者</option>
            </select></label>}
            {!request.imported && <label>補缺來源 <select value={request.source} onChange={e=>change({source:e.target.value,newCopy:false})}>
              <option value="">僅復查</option><option value="original">原始來源</option>
              {both && <option value="replica">另一份副本（重新驗證）</option>}
            </select></label>}
            {request.source && request.role!=="both" && <label><input type="checkbox" checked={request.newCopy}
              onChange={e=>change({newCopy:e.target.checked})}/> 建立新副本</label>}
            <button className="primary" disabled={request.newCopy && !(request.role==="primary"?request.primary:request.secondary)}
              onClick={()=>void run()}>{request.source?"預覽補缺計畫":"開始唯讀復查"}</button>
          </div>
          {request.newCopy && <p>重選另一個空白資料夾後，先預覽全部檔案。中斷後請取消勾選，重新復查該位置。</p>}
        </>}
      </fieldset>
      {error && <p role="alert" className="ingest-danger-text">{error}</p>}
      {message && <p role="status">{message}</p>}
      {busy && progress && <div className="audit-line"><progress value={progress.processed} max={progress.total || 1}/>
        {progress.processed} / {progress.total} 檔 · {bytes(progress.bytes)} / {bytes(progress.totalBytes)}</div>}
      {result && <section aria-label="復查結果">
        <h4>{result.cancelled?"已取消":result.repaired?"已新增 "+result.repaired+" 檔":result.token?"補缺預覽":"復查結果"} · {date(result.checkedAt)}</h4>
        <p role="status">一致 {result.verified}（{bytes(result.bytes)}） · 缺少 {result.missing} · 內容不同 {result.conflicts} · 無法讀取 {result.unreadable} · 未檢查 {result.unchecked}</p>
        {result.excluded>0 && <p className="ingest-danger-text">原批次排除 {result.excluded} 檔，僅復查已選取的範圍。</p>}
        {result.warnings.map((warning,i)=><p key={i} className="ingest-danger-text">{warning}</p>)}
        {result.token && <p>將新增 {result.repairable} 檔 · {bytes(result.required)}。只會寫入下列有來源的缺檔，保留衝突檔。</p>}
        <label><input type="checkbox" checked={all} onChange={e=>{setPage(0);setAll(e.target.checked);}}/> 顯示一致項目</label>
        <ul>{rows.slice(page*50,page*50+50).map((r,i)=><li key={i}>
          <strong>{labels[r.role]} · {labels[r.status]}</strong> {r.path} · {bytes(r.size)} {r.problem}
          {r.from && <div>來源 {r.from} → {r.role==="primary"?paths.primary:paths.secondary}</div>}
        </li>)}</ul>
        {rows.length>50 && <div className="audit-line">
          <button disabled={!page} onClick={()=>setPage(page-1)}>上一頁</button>
          {page+1} / {Math.ceil(rows.length/50)}
          <button disabled={(page+1)*50>=rows.length} onClick={()=>setPage(page+1)}>下一頁</button></div>}
      </section>}
      <div className="dialog-actions">
        {busy?<button onClick={()=>void tauriApi.cancelIngestJob().catch(e=>setError(String(e)))}>取消作業</button>:<button onClick={onClose}>關閉</button>}
        {result?.token && !busy && <button className="primary" onClick={()=>void run(result.token)}>
          {request.newCopy?"確認建立新副本":"確認只補缺檔"}（{result.repairable}）</button>}
      </div>
    </div>
  </dialog>;
}
