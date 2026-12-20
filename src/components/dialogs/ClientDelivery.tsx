import { CopyAuditDialog } from "./CopyAuditDialog";
import { DeliveryProgress } from "./DeliveryProgress";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { tauriApi } from "../../lib/tauriApi";
import { changesReply, filters, matchesReply, type AdoptChange, type AdoptFields, type Comparison,
  type DeliveryBatch, type Reply, type ReplyFilter } from "../../lib/clientDelivery";
import type { Photo } from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";

type Props = {
  root: string;
  photos: Photo[];
  mode: "compare" | "history";
  onClose: () => void;
  onChange: (changes: AdoptChange[]) => void;
};

const pageSize = 32;
const statusText = { done: "已完成", paused: "已暫停", failed: "待處理", interrupted: "已中斷", running: "進行中" };
const kindText = { copy: "精選原檔", folder: "資料夾挑片包", "single-html": "單檔挑片包" };
const fieldNames = { flags: "旗標", stars: "星等", notes: "追加留言" };
const choices = Object.keys(fieldNames) as (keyof AdoptFields)[];

function Answer({ value }: { value: Reply | null }) {
  if (!value) return <span className="cd-quiet">未回覆</span>;
  return <div className="cd-answer">
    <span data-flag={value.decision}>{value.decision === "keep" ? "保留" : value.decision === "reject" ? "淘汰" : "未選"}</span>
    <span>{value.rating ? value.rating + " 星" : "未評星"}</span>
    {value.note && <p>{value.note}</p>}
  </div>;
}

export function ClientDelivery({ root, photos, mode, onClose, onChange }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [view, setView] = useState<Comparison>();
  const [audit,setAudit]=useState<DeliveryBatch>();
  const [batches, setBatches] = useState<DeliveryBatch[]>([]);
  const [filter, setFilter] = useState<ReplyFilter>("all");
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(new Set<string>());
  const [fields, setFields] = useState<AdoptFields>({ flags: true, stars: false, notes: false });
  const [pending, setPending] = useState<string[] | "undo" | null>(null);
  const [busy, setBusy] = useState(true);
  const [running, setRunning] = useState(false);
  const [message, setMessage] = useState("");
  const [problem, setProblem] = useState("");
  const [page, setPage] = useState(0);
  const grid = useRef<HTMLDivElement>(null);
  const photoMap = useMemo(() => new Map(photos.map(v => [v.relativePath, v])), [photos]);
  const compare = mode === "compare";
  const rows = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return (view?.rows ?? []).filter(r => matchesReply(r, filter) &&
      (!needle || r.path.toLowerCase().includes(needle) || r.client?.note.toLowerCase().includes(needle)));
  }, [view, filter, query]);
  const eligible = rows.filter(row => changesReply(row, fields));
  const selectedItems = eligible.filter(r => selected.has(r.item)).map(r => r.item);

  useLayoutEffect(() => {
    const el = dialog.current!;
    el.showModal();
    return () => el.close();
  }, []);
  useEffect(() => {
    let gone = false;
    const load = compare ? tauriApi.clientComparison(root, null).then(v => { if (!gone) setView(v); })
      : tauriApi.deliveryHistory(root).then(v => { if (!gone) setBatches(v); });
    load.catch(e => { if (!gone) setProblem(String(e)); }).finally(() => { if (!gone) setBusy(false); });
    return () => { gone = true; };
  }, [root, compare]);
  useEffect(() => { grid.current?.scrollTo(0, 0); }, [page, query, filter, view]);

  function resetSelection() {
    setSelected(new Set());
    setPending(null);
    setPage(0);
  }
  async function perform(work: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setProblem("");
    setMessage("");
    try { await work(); }
    catch (error) { setProblem(String(error)); }
    finally { setBusy(false); }
  }
  async function loadPack(pack: string) {
    const next = await tauriApi.clientComparison(root, pack);
    setView(next);
    setFilter("all");
    setQuery("");
    resetSelection();
  }
  async function commit() {
    if (!view || !pending) return;
    const undo = pending === "undo";
    const changed = await tauriApi.adoptReplies(root, {
      pack: view.pack, token: view.token, ...fields,
      items: pending === "undo" ? [] : pending, undo: undo ? view.undo : null,
    });
    onChange(changed);
    resetSelection();
    setMessage((undo ? "已復原 " : "已採用 ") + changed.length + " 張照片的決定。");
    setView(await tauriApi.clientComparison(root, view.pack));
  }
  async function deliver(batch: DeliveryBatch, reissue: boolean) {
    const destination = batch.kind === "single-html"
      ? await save({ title: "另存挑片包", defaultPath: "Cadris-Proof.html", filters: [{ name: "HTML", extensions: ["html"] }] })
      : await open({ title: !reissue && batch.kind === "copy" ? "選擇原交付資料夾，將先核對已完成副本" : "選擇輸出資料夾",
        directory: true, multiple: false });
    if (typeof destination !== "string" || !destination) return;
    setRunning(true);
    try {
      const id = await tauriApi.resumeDelivery(root, batch.id, destination, reissue);
      const next = await tauriApi.deliveryHistory(root);
      setBatches(next);
      const result = next.find(b => b.id === id);
      if (result?.state === "done") setMessage("交付完成，已核對 " + result.total + " 個檔案。");
      else setProblem(result?.problem || "仍有未完成項目，請查看批次紀錄。");
    } catch (error) {
      setBatches(await tauriApi.deliveryHistory(root).catch(() => batches));
      throw error;
    } finally { setRunning(false); }
  }
  function dismiss() {
    if (busy) return;
    if (pending) setPending(null);
    else onClose();
  }
  const locked = busy || !!pending;
  return <dialog className="client-delivery" ref={dialog} aria-labelledby="cd-title"
    onKeyDown={event => event.stopPropagation()} onCancel={event => { event.preventDefault(); dismiss(); }}>
    <div className="cd-title">
      <h2 id="cd-title">{compare ? "客戶回覆比對" : "交付紀錄與續傳"}</h2>
      {view?.packs.length ? <select value={view.pack} aria-label="挑片包批次" disabled={locked}
        onChange={event => void perform(() => loadPack(event.target.value))}>
        {view.packs.map(p => <option key={p.id} value={p.id}>{p.title || "挑片包"} · {p.id.slice(-8)}</option>)}
      </select> : null}
      <button type="button" disabled={busy} onClick={dismiss}>{pending ? "返回" : "關閉"}</button>
    </div>
    {compare && view?.pack ? <>
      <div className="cd-tools">
        <select aria-label="回覆篩選" value={filter} disabled={locked} onChange={e => { setFilter(e.target.value as ReplyFilter); resetSelection(); }}>
          {(Object.keys(filters) as ReplyFilter[]).map(key =>
            <option key={key} value={key}>{filters[key]}（{view.rows.filter(r => matchesReply(r, key)).length}）</option>)}
        </select>
        <input type="search" value={query} disabled={locked} placeholder="搜尋檔名或客戶留言" aria-label="搜尋檔名或客戶留言"
          onChange={e => { setQuery(e.target.value); resetSelection(); }} />
        <span>{rows.length} 張</span>
        {view.undo && <button disabled={locked} onClick={() => setPending("undo")}>復原上次採用</button>}
      </div>
      {(view.pack.startsWith("legacy-") || view.missing > 0) && <p className="cd-notice">
        {view.pack.startsWith("legacy-") && "舊版挑片包僅能比對已回傳的項目。"}
        {view.missing > 0 && "有 " + view.missing + " 張原檔缺失或身分不符，已排除。"}
      </p>}
      <div className="cd-scroll" ref={grid}>
        <div className="cd-row cd-head">
          <label><input type="checkbox" aria-label="選取篩選內可採用項目" disabled={locked || !eligible.length}
            checked={!!eligible.length && selectedItems.length === eligible.length}
            onChange={e => setSelected(new Set(e.target.checked ? eligible.map(r => r.item) : []))} />照片</label>
          <span>我的決定</span><span>客戶回覆</span><span>單張</span>
        </div>
        {rows.slice(page * pageSize, (page + 1) * pageSize).map(row => {
          const photo = photoMap.get(row.path);
          const disabled = locked || !changesReply(row, fields);
          return <div key={row.id} className="cd-row" data-selected={selected.has(row.item)}>
            <label><input type="checkbox" disabled={disabled} aria-label={"選取 " + row.path} checked={selected.has(row.item)}
              onChange={e => { const next = new Set(selected); if (e.target.checked) next.add(row.item); else next.delete(row.item); setSelected(next); }} />
              {photo && <CachedPhotoImage root={root} photo={photo} alt="" className="cd-preview" />}
              <span>{row.path}</span></label>
            <Answer value={row.mine} /><Answer value={row.client} />
            <button disabled={disabled} aria-label={"採用 " + row.path} onClick={() => setPending([row.item])}>採用</button>
          </div>;
        })}
        {!rows.length && <p className="cd-empty">沒有符合條件的照片。請更換篩選或清除搜尋。</p>}
      </div>
      {rows.length > pageSize && <div className="cd-pages">
        <button disabled={locked || !page} onClick={() => setPage(page - 1)}>上一頁</button>
        {page + 1} / {Math.ceil(rows.length / pageSize)}
        <button disabled={locked || (page + 1) * pageSize >= rows.length} onClick={() => setPage(page + 1)}>下一頁</button>
      </div>}
      {!pending ? <div className="cd-actions">
        {choices.map(key => <label key={key}><input type="checkbox" checked={fields[key]} disabled={busy}
          onChange={e => { setFields({ ...fields, [key]: e.target.checked }); setSelected(new Set()); }} />{fieldNames[key]}</label>)}
        <button className="cd-primary" disabled={busy || !selectedItems.length}
          onClick={() => setPending(selectedItems)}>採用所選（{selectedItems.length}）</button>
        <small>僅採用有值且不同的欄位。未選與未評星不會清除原決定。全選包含目前篩選的所有頁。</small>
      </div> : <div className="cd-actions">
        <span role="status">{pending === "undo" ? "將還原此批上次採用前的決定。" :
          "即將採用 " + pending.length + " 張的" + choices.filter(k => fields[k]).map(k => fieldNames[k]).join("、") + "。客戶原始回覆會保留。"}</span>
        <button disabled={busy} onClick={() => setPending(null)}>取消</button>
        <button autoFocus className="cd-primary" disabled={busy} onClick={() => void perform(commit)}>{pending === "undo" ? "確認復原" : "確認採用"}</button>
      </div>}
    </> : compare ? !busy && <p className="cd-empty">尚無客戶回覆。請先從「交付 → 匯入客戶回覆（JSON）」保存回覆。</p> :
      <div className="cd-scroll">
        {!busy && !batches.length && <p className="cd-empty">尚無交付紀錄。複製精選或匯出挑片包後，批次會出現在這裡。</p>}
        {batches.map(b => <article className="cd-batch" key={b.id}>
          <div className="cd-line"><strong>{b.title || kindText[b.kind]}</strong><span data-state={b.state}>{statusText[b.state]}</span></div>
          <p>{new Date(b.started * 1000).toLocaleString("zh-TW", { hour12: false })} · {kindText[b.kind]} · {b.id.slice(-8)}</p>
          <p>{b.groups} 組 · {b.ready} / {b.total} 個檔案{b.kind !== "copy" && b.state !== "done" ? "已備妥預覽" : ""} · 第 {b.attempts} 次執行</p>
          <p className="cd-path">{b.output || b.destination}</p>
          {b.problem && <p className="cd-problem">{b.problem}</p>}
          {!!b.issues.length && <details><summary>問題清單（{b.issues.length}）</summary>
            <ul>{b.issues.map((v, i) => <li key={i}>{v}</li>)}</ul></details>}
          <div className="cd-line">
            {b.state==="done" && b.kind==="copy" && <button disabled={busy} onClick={()=>setAudit(b)}>復查副本</button>}
            {b.output && <button disabled={busy} onClick={() => void perform(() => tauriApi.openDeliveryFolder(root, b.id))}>開啟資料夾</button>}
            {(b.problem || !!b.issues.length) && <button disabled={busy} onClick={() => void perform(async () => {
              await navigator.clipboard.writeText([b.problem, ...b.issues].filter(Boolean).join("\n"));
              setMessage("已複製問題清單。");
            })}>複製問題清單</button>}
            {b.state !== "done" && b.state !== "running" && <button className="cd-primary" disabled={busy}
              onClick={() => void perform(() => deliver(b, false))}>{b.kind === "copy" ? "僅補傳未完成檔案" : "繼續製作挑片包"}</button>}
            <button disabled={busy || b.state === "running"} onClick={() => void perform(() => deliver(b, true))}>重新輸出新批次</button>
          </div>
        </article>)}
      </div>}
    {running ? <DeliveryProgress root={root} /> : busy && <div className="cd-notice" role="status">處理中…</div>}
    {problem && <div className="cd-notice cd-problem" role="alert">{problem}</div>}
    {message && <div className="cd-notice" role="status">{message}</div>}
    {audit && <CopyAuditDialog library={root} delivery={audit} onClose={()=>setAudit(undefined)}/>}
  </dialog>;
}
