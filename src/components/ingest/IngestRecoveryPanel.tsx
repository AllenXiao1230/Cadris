import { useMemo, useState } from "react";
import type { IngestModel } from "../../hooks/useIngest";
import type { RecoveryRow, RecoveryTarget } from "../../types/ingest";
import { formatStorageBytes } from "../../lib/format";
import { tauriApi } from "../../lib/tauriApi";

const labels: Record<RecoveryRow["status"], string> = {
  verified: "已核實", pending: "待寫入", failed: "先前失敗", missing: "副本遺失", conflict: "內容衝突",
};

function TargetPane({ target }: { target: RecoveryTarget }) {
  const [mode, setMode] = useState("all");
  const [page, setPage] = useState(0);
  const limit = 80;
  const { space, verified, pending, conflicts, rows } = target;
  const title = space.role === "primary" ? "主目的地" : "副目的地";
  const visible = useMemo(() => rows.filter(row => mode === "all" || row.status === mode ||
    (mode === "write" && row.status !== "verified" && row.status !== "conflict")), [rows, mode]);
  return <section className="backup-pane" aria-label={title}>
    <div className="backup-bar">
      <h3>{title}</h3>
      <select aria-label={title + "檔案狀態"} value={mode} onChange={e => { setMode(e.target.value); setPage(0); }}>
        <option value="all">全部 {rows.length} 檔</option>
        <option value="write">待寫入 {pending} 檔</option>
        <option value="verified">已核實 {verified} 檔</option>
        <option value="conflict">衝突 {conflicts} 檔</option>
      </select>
    </div>
    <div className="recovery-path" title={space.path}>{space.path}</div>
    <div className="backup-info">
      <strong>已核實 {verified}</strong> · 待寫入 {pending} ·
      <span className={conflicts ? "backup-warning" : ""}>衝突 {conflicts}</span>
    </div>
    <div className="recovery-space">需 {formatStorageBytes(space.requiredBytes)} · 可用 {space.availableBytes === null ? "未知" : formatStorageBytes(space.availableBytes)}</div>
    {space.error && <div className="backup-warning" role="alert">{space.error}</div>}
    <div className="backup-files" key={page + mode} tabIndex={0}>
      {visible.slice(page * limit, (page + 1) * limit).map(row => <div key={row.target}
        className={"backup-row" + (row.status === "verified" ? "" : " pending")}>
        <span className="backup-name" title={row.target + "\n" + row.source}>
          <strong>{row.target}</strong><small>{row.source}</small>
        </span>
        <span>{formatStorageBytes(row.size)}</span>
        <span className={"ingest-tag " + (row.status === "verified" ? "ok" : row.status === "pending" ? "" : "warn")}>
          {labels[row.status]}
        </span>
      </div>)}
      {!visible.length && <p className="backup-empty">沒有符合的項目</p>}
    </div>
    {visible.length > limit && <div className="backup-bar">
      <button disabled={!page} onClick={() => setPage(page - 1)}>上一頁</button>
      <span>{page + 1} / {Math.ceil(visible.length / limit)}</span>
      <button disabled={(page + 1) * limit >= visible.length} onClick={() => setPage(page + 1)}>下一頁</button>
    </div>}
  </section>;
}

export function IngestRecoveryPanel({ model: m }: { model: IngestModel }) {
  const [forget, setForget] = useState("");
  const { recovery: preview, recovering: job, checkingRecovery: busy } = m;
  const writes = preview?.targets.reduce((n, target) => n + target.pending, 0);
  return <div className="recovery-body">
    {(m.recoveryError || m.pendingError) && <div role="alert" className="backup-warning">{m.recoveryError || m.pendingError}</div>}
    {!job ? <>
      <div className="backup-bar">
        <span>請連接原始來源與備份磁碟。檢查時只會讀取檔案。</span>
        <button disabled={busy} onClick={m.refreshPending}>重新整理</button>
      </div>
      <div className="backup-files">
        {!m.pending.length && !m.pendingError && <p className="backup-empty">目前沒有未完成的批次</p>}
        {m.pending.map(entry => <div className="recovery-job" key={entry.jobId}>
          <div className="backup-bar">
            <strong>{entry.sources.join("、") || entry.jobId}</strong>
            {entry.createdAt > 0 && <time>{new Date(entry.createdAt * 1000).toLocaleString()}</time>}
          </div>
          {entry.error ? <p className="backup-warning">{entry.error}</p> : <>
            <div className="recovery-path" title={entry.primaryDestination}>{entry.primaryDestination}</div>
            <p>原計畫寫入 {entry.totalFiles} 檔 · 未納入 {entry.excluded} 檔</p>
          </>}
          <div className="backup-bar">
            {forget === entry.jobId ? <>
              <span className="backup-warning">只刪除本機恢復紀錄，保留原檔與副本。此操作無法復原。</span>
              <button disabled={busy} onClick={() => setForget("")}>取消</button>
              <button disabled={busy} onClick={() => m.forgetJob(entry.jobId)}>確認忘記</button>
            </> : <>
              <button disabled={busy} onClick={() => setForget(entry.jobId)}>忘記批次</button>
              {!entry.error && <button disabled={busy} className="backup-start" onClick={() => m.inspectJob(entry)}>檢查副本</button>}
            </>}
          </div>
        </div>)}
      </div>
    </> : <>
      <div className="backup-bar">
        <button disabled={busy} onClick={m.backToPending}>返回批次</button>
        <strong>{job.sources.join("、")} · {job.totalFiles} 檔</strong>
        {job.excluded > 0 && <span className="backup-warning">部分備份 · {job.excluded} 檔未納入，切勿格式化</span>}
      </div>
      {busy && <div className="backup-empty" role="status">
        正在核對來源及各目的地的完整內容…
        <button onClick={() => void tauriApi.cancelIngestJob().catch(() => {})}>取消檢查</button>
      </div>}
      {preview && <div className="backup-panes" data-count={preview.targets.length}>
        {preview.targets.map(t => <TargetPane key={t.space.role} target={t} />)}
      </div>}
      {!busy && <div className="backup-bar">
        <span>{preview && !preview.canResume ? "請先處理衝突或容量問題，再重新檢查。" :
          "沿用原始檔名與編號。只補缺檔，完成後回讀校驗，不自動退卡。"}</span>
        <button onClick={() => m.inspectJob(job)}>重新檢查</button>
        {preview && <button className="backup-start" disabled={!preview.canResume} onClick={m.resumeJob}>
          {writes ? "確認續傳" : "確認並完成紀錄"}
        </button>}
      </div>}
    </>}
  </div>;
}
