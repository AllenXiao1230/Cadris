import type { IngestModel } from "../../hooks/useIngest";
import { useDialogFocus } from "../../hooks/useDialogFocus";
import { bytes } from "../../lib/format";
import { FOLDER_MODE_OPTIONS, formatEta, formatSpeed, RENAME_MODE_OPTIONS } from "../../lib/ingestPresets";
import type { IngestFolderMode, IngestRenameMode } from "../../types/ingest";
import { Icon } from "../common/Icon";
import { IngestActivityPanel } from "./IngestActivityPanel";
import { IngestDestinationPane } from "./IngestDestinationPane";
import { IngestRulesDrawer } from "./IngestRulesDrawer";
import { IngestSourcePane } from "./IngestSourcePane";

function Drawer({ model }: { model: IngestModel }) {
  const close = () => model.setPanel(null);
  const ref = useDialogFocus(true, close);
  const rules = model.panel === "rules";
  return <div className="backup-backdrop" onMouseDown={e => { if (e.target === e.currentTarget) close(); }}>
    <div ref={ref} role="dialog" aria-modal="true" aria-labelledby="backup-drawer-title" data-glass-host=""
      className={"backup-drawer" + (rules ? "" : " results")}>
      <div className="backup-bar">
        <h2 id="backup-drawer-title">{rules ? "備份規則與進階設定" : "本次結果與報表"}</h2>
        <button onClick={close} aria-label="關閉"><Icon name="close" /></button>
      </div>
      <div className="backup-settings">
        {rules ? <IngestRulesDrawer model={model} /> : <IngestActivityPanel model={model} />}
      </div>
    </div>
  </div>;
}

export function IngestWorkspace({ model: m, onSwitchToCull }: { model: IngestModel; onSwitchToCull: () => void }) {
  const { config, setConfig, planSummary: plan, scope, selected, running, lastResult, date, dateMode,
    showingActivity: locked, progress: p } = m;
  const blocked = plan?.spaces.find(space => !space.sufficient);
  const warnings = [...new Set([...(m.scanResult?.warnings ?? []), ...(plan?.warnings ?? [])])];
  const mismatch = plan && !locked && plan.totalConsidered !== selected.count;
  const reason = mismatch ? "預覽與勾選數量不一致，請重新掃描。" :
    blocked ? blocked.error || "目的地空間不足" : m.planError;
  const ready = !locked && !m.creatingFolder && !m.planning && !reason && !!plan?.toCopyCount;
  const percent = p?.totalBytes ? Math.min(100, Math.round(100 * p.copiedBytes / p.totalBytes)) : 0;
  const finished = locked && !running && lastResult;
  return <section className="backup-workspace" aria-labelledby="ingest-workspace-title">
    <div className="backup-bar">
      <h1 id="ingest-workspace-title">記憶卡備份工作區</h1>
      <label>命名
        <select disabled={locked || m.creatingFolder} value={config.renameMode} onChange={e =>
          setConfig({ ...config, renameMode: e.target.value as IngestRenameMode })}>
          {RENAME_MODE_OPTIONS.map(o => <option key={o.value} value={o.value}>{o.label}</option>)}
        </select>
      </label>
      <label>分類
        <select disabled={locked || m.creatingFolder} value={config.folderMode} onChange={e =>
          setConfig({ ...config, folderMode: e.target.value as IngestFolderMode })}>
          {FOLDER_MODE_OPTIONS.map(o => <option key={o.value} value={o.value}>{o.label}</option>)}
        </select>
      </label>
      <div className="backup-group">
        <button aria-pressed={m.viewStyle === "list"} onClick={() => m.setViewStyle("list")}><Icon name="flow" />清單</button>
        <button aria-pressed={m.viewStyle === "grid"} onClick={() => m.setViewStyle("grid")}><Icon name="grid" />縮圖</button>
      </div>
      <button disabled={locked || m.creatingFolder} aria-haspopup="dialog" onClick={() => m.setPanel("rules")}><Icon name="settings" />備份規則</button>
    </div>
    <div className="backup-bar">
      <span>拍攝日期</span>
      <div className="backup-group">
        {(["all", "today", "date"] as const).map((mode, i) =>
          <button key={mode} disabled={locked || m.creatingFolder} aria-pressed={mode === dateMode} onClick={() => m.setDateMode(mode)}>
            {["全部", "今日", "指定日期"][i]}
          </button>)}
      </div>
      {dateMode === "date" && <input type="date" aria-label="指定拍攝日期" disabled={locked || m.creatingFolder}
        value={m.specificDate} onChange={e => { if (e.target.value) m.setSpecificDate(e.target.value); }} />}
      <div className="backup-scroll">
        {scope.dates.map(day => <button key={day.date} disabled={locked || m.creatingFolder} aria-pressed={date === day.date}
          title={bytes(day.totalBytes)} onClick={() => { m.setSpecificDate(day.date); m.setDateMode("date"); }}>
          {day.date} ({day.fileCount})
        </button>)}
      </div>
    </div>
    {running && <div className="backup-bar backup-progress">
      <strong>{percent}%</strong><progress aria-label="備份進度" max="100" value={percent} />
      {p && <span>{p.processedFiles} / {p.totalFiles} 檔 · {formatSpeed(p.speedBps)} · {formatEta(p.etaSeconds)}</span>}
      <div className="backup-scroll">
        {p?.cards.map(c => <span key={c.sourceId}>{c.label} <progress aria-label={c.label}
          value={c.copiedBytes} max={c.totalBytes || 1} /> {formatSpeed(c.speedBps)}</span>)}
      </div>
      <button onClick={onSwitchToCull}>切回選片（背景執行）</button>
      <button onClick={m.cancelIngest}>安全取消</button>
    </div>}
    <div className="backup-panes">
      <IngestSourcePane model={m} />
      <IngestDestinationPane model={m} />
    </div>
    {reason && !locked && <div role="alert" className="ingest-danger-text">{reason}</div>}
    {!!warnings.length && !locked && <details className="backup-warning">
      <summary>檢視 {warnings.length} 項警告</summary>
      {warnings.map(w => <div key={w}>{w}</div>)}
    </details>}
    <footer className="backup-bar">
      <div className="backup-summary" role="status">
        <strong>{date ? (dateMode === "today" ? "今日 " : "指定日期 ") + date : "全部日期"}
          {date && "（略過他日 " + scope.otherDates + " 檔）"} · 已選 {selected.count} 檔（{bytes(selected.size)}）</strong>
        <span>
          {m.partial && <b className="backup-warning">部分備份 · 停用自動退卡　</b>}
          {scope.visible.length > selected.count && "手動排除 " + (scope.visible.length - selected.count) + " 檔 · "}
          {scope.mediaExcluded > 0 && "類型排除 " + scope.mediaExcluded + " 檔 · "}
          {finished ? lastResult.cancelled ? "已取消" : "已複製 " + lastResult.copiedFiles + " 檔 · 失敗 " + lastResult.failedEntries.length :
            plan ? plan.spaces.map(s => (s.role === "primary" ? "主碟 " : "副碟 ") + bytes(s.requiredBytes)).join(" · ") +
            " · 帳本略過 " + plan.skippedLedgerCount + " · 雙卡槽去重 " + plan.skippedDualSlotCount :
            m.planning ? "正在計算備份範圍…" : "選擇來源與主目的地以開始備份"}
        </span>
      </div>
      {lastResult && !running && <button disabled={m.creatingFolder} aria-haspopup="dialog" onClick={() => m.setPanel("results")}>本次結果與報表</button>}
      {finished ? <button className="backup-start" onClick={() => m.setViewMode("setup")}>規劃下一批</button> :
        !running && <button className="backup-start" disabled={!ready} onClick={m.startIngest}>
          開始備份{plan && "（" + plan.toCopyCount + " 檔）"}
        </button>}
    </footer>
    {m.panel && <Drawer model={m} />}
  </section>;
}
