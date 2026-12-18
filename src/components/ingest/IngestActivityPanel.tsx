import { useState } from "react";
import type { IngestModel } from "../../hooks/useIngest";
import { formatSpeed, VERIFY_MODE_OPTIONS } from "../../lib/ingestPresets";

export function IngestActivityPanel({ model }: { model: IngestModel }) {
  const { lastResult, ejectedIds, retryFailed: onRetryFailed, exportReport: onExportReport } = model;
  const [confirmId, setConfirmId] = useState("");
  if (!lastResult) return null;
  return <>
    {lastResult.warnings.map((message, index) => <p role="alert" key={index}>{message}</p>)}
    {lastResult.cancelled && <p role="status">已取消，原批次已保留。請從「未完成批次」重新檢查後續傳。</p>}
    <p>本次校驗方式：{VERIFY_MODE_OPTIONS.find(o => o.value === lastResult.verifyMode)?.label}</p>
    <div className="analytics-kpi-grid">
      <div className="analytics-kpi">
        <span>已寫入至少一處</span>
        <strong>{lastResult.copiedFiles}</strong>
        <small>總計 {lastResult.totalFiles} 待傳</small>
      </div>
      <div className="analytics-kpi">
        <span>回讀校驗通過</span>
        <strong>{lastResult.verifiedFiles}</strong>
        <small>平均 {formatSpeed(lastResult.averageSpeedBps)}</small>
      </div>
      <div className="analytics-kpi">
        <span>去重略過</span>
        <strong>{lastResult.skippedLedger + lastResult.skippedDualSlot}</strong>
        <small>帳本 {lastResult.skippedLedger} · 雙卡槽 {lastResult.skippedDualSlot}</small>
      </div>
      <div className="analytics-kpi">
        <span>失敗項目</span>
        <strong className={lastResult.failedEntries.length > 0 ? "ingest-danger-text" : ""}>
          {lastResult.failedEntries.length}
        </strong>
        <small>{lastResult.cancelled ? "任務已取消" : `耗時 ${(lastResult.elapsedMs / 1000).toFixed(1)} 秒`}</small>
      </div>
    </div>

    <section className="ingest-panel">
      <div className="ingest-panel-head">
        <h2>各目的地結果</h2>
      </div>
      <div className="ingest-dest-results">
        {lastResult.destinations.map((dest) => (
          <div key={dest.role} className="ingest-dest-result-row">
            <div>
              <strong>{dest.role === "primary" ? "主目的地" : "副目的地"}</strong>
              <span title={dest.path}>{dest.path}</span>
            </div>
            <small>
              完成 {dest.completedFiles} · 校驗 {dest.verifiedFiles}
              {dest.failedFiles > 0 ? ` · 失敗 ${dest.failedFiles}` : ""}
            </small>
          </div>
        ))}
      </div>
    </section>

    {lastResult.failedEntries.length > 0 && (
      <section className="ingest-panel ingest-error-panel">
        <div className="ingest-panel-head">
          <h2>失敗清單（安全退卡已鎖定）</h2>
          <button type="button" className="ingest-mini-btn active" disabled={lastResult.cancelled} onClick={onRetryFailed}>
            僅補傳失敗目的地（{lastResult.failedEntries.length}）
          </button>
        </div>
        <ul className="ingest-failure-list">
          {lastResult.failedEntries.map((fail, i) => (
            <li key={`${fail.destinationRole}-${fail.targetRelative}-${i}`}>
              <strong>[{fail.destinationRole === "primary" ? "主碟" : "副碟"}] {fail.targetRelative}</strong>
              <span>{fail.error}</span>
            </li>
          ))}
        </ul>
      </section>
    )}

    <section className="ingest-panel">
      <div className="ingest-panel-head">
        <h2>安全退出記憶卡與報表匯出</h2>
      </div>
      <div className="ingest-post-actions">
        {model.checkingEject && <div role="status">退卡前重新核對來源及副本中…
          <button className="ingest-mini-btn" onClick={() => void model.cancelIngest()}>取消核對</button>
        </div>}
        {lastResult.cards.map(({ sourceId, label }) => {
          const safe = lastResult.safeToEjectSources.includes(sourceId);
          const left = lastResult.partialVerifiedSources[sourceId];
          const present = model.sources.some(s => s.id === sourceId && s.removable);
          if (ejectedIds.includes(sourceId)) return <span key={sourceId}>已退出 {label}</span>;
          if (!present) return null;
          if (!left) return <button key={sourceId} className="ingest-mini-btn backup-safe"
            disabled={!safe || model.checkingEject} onClick={() => void model.ejectCard(sourceId)}>
            {label} · {safe ? "重新核對全卡後退卡" : "鎖定退卡"}
          </button>;
          return <div key={sourceId}>
            <button className="ingest-mini-btn backup-warning" disabled={model.checkingEject} onClick={() => setConfirmId(sourceId)}>
              {label} · 退出記憶卡（部分備份：尚有 {left} 檔留於卡內，切勿格式化）
            </button>
            {confirmId === sourceId && <div role="alert">
              <p>{label} 尚有 {left} 檔未備份。退出後請保留原檔，切勿格式化。</p>
              <button className="ingest-mini-btn" onClick={() => setConfirmId("")}>取消</button>
              <button className="ingest-mini-btn backup-warning" disabled={model.checkingEject} onClick={() => {
                setConfirmId("");
                void model.ejectCard(sourceId, true);
              }}>確認退出部分備份記憶卡</button>
            </div>}
          </div>;
        })}
        <button type="button" className="ingest-mini-btn" onClick={() => onExportReport("mhl")}>
          匯出 ASC MHL 校驗清單
        </button>
        <button type="button" className="ingest-mini-btn" onClick={() => onExportReport("markdown")}>
          匯出 Markdown 交接報告
        </button>
      </div>
    </section>
    <button className="ingest-mini-btn" onClick={() => {
      model.setPanel(null);
      void model.openPrimaryAndStartCulling();
    }}>開啟主目的地進入選片</button>
  </>;
}
