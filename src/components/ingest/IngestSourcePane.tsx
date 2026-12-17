import { useEffect, useMemo } from "react";
import type { IngestModel } from "../../hooks/useIngest";
import { formatStorageBytes } from "../../lib/format";
import { fileKey, joinDir, pairId, selection, sourceLevel } from "../../lib/ingestTree";
import { Icon } from "../common/Icon";
import { Crumbs, statusBadgeText, Thumb } from "./IngestRows";

export function IngestSourcePane({ model: m }: { model: IngestModel }) {
  const { scope, activeSources, activeSourceView, sourceCwd, setSourceCwd, excludedKeys, showingActivity: locked } = m;
  const card = activeSources.find(s => s.id === activeSourceView);
  const level = useMemo(() => sourceLevel(scope.visible, card?.id ?? "", sourceCwd), [scope, card, sourceCwd]);
  const statuses = useMemo(() => new Map(m.planSummary?.previewItems.map(item =>
    [item.sourceId + "::" + item.sourceRelative, item])), [m.planSummary]);
  useEffect(() => { setSourceCwd(level.dir); }, [level.dir, setSourceCwd]);
  const grid = m.viewStyle === "grid";
  function view(id: string) {
    m.setActiveSourceView(id);
    setSourceCwd("");
  }
  return <section className="backup-pane" aria-label="來源">
    <div className="backup-bar">
      <h2>來源</h2>
      <div className="backup-scroll">
        <button aria-pressed={!card} onClick={() => view("")}>全部已選</button>
        {m.sources.map(src => {
          const enabled = m.selectedSourceIds.includes(src.id);
          return <span className="backup-card" key={src.id} title={src.path}>
            <input type="checkbox" aria-label={"納入 " + src.label} checked={enabled}
              disabled={locked || m.loadingVolumes} onChange={() => m.toggleSourceSelection(src.id)} />
            <button aria-pressed={src.id === card?.id} disabled={!enabled}
              onClick={() => view(src.id)}>{src.label}</button>
            {src.id.startsWith("manual:") && <button disabled={locked} aria-label={"移除 " + src.label}
              onClick={() => m.removeManualSource(src.id)}><Icon name="close" /></button>}
          </span>;
        })}
      </div>
      <button disabled={locked} onClick={m.addManualFolderSource}><Icon name="folder" />加入來源</button>
      <button disabled={locked || m.loadingVolumes} aria-label="重新偵測記憶卡" title="重新偵測記憶卡" onClick={m.refreshVolumes}><Icon name="refresh" /></button>
    </div>
    <div className="backup-info">
      <input type="checkbox" aria-label="全選符合條件的檔案" checked={m.selected.checked}
        ref={el => { if (el) el.indeterminate = m.selected.mixed; }}
        disabled={locked || !scope.visible.length} onChange={() => m.toggleSelection(scope.visible)} />
      已選 {m.selected.count} / {scope.visible.length} 檔 · {formatStorageBytes(m.selected.size)}
      {m.partial && <span className="backup-warning">部分備份</span>}
    </div>
    <Crumbs root={card?.label ?? "全部已選卡"} dir={level.dir} navigate={setSourceCwd} />
    <div key={level.dir} className={"backup-files backup-" + m.viewStyle}>
      {!scope.visible.length && <p className="backup-empty">
        {m.loadingVolumes || m.scanningSources ? "正在讀取來源…" : !activeSources.length
          ? "插入記憶卡或加入來源資料夾" : "沒有符合條件的檔案"}
      </p>}
      {level.folders.map(([name, files]) => {
        const state = selection(files, excludedKeys);
        return <div className="backup-row" key={name}>
          <input type="checkbox" checked={state.checked} aria-label={"選取資料夾 " + name} disabled={locked}
            ref={el => { if (el) el.indeterminate = state.mixed; }} onChange={() => m.toggleSelection(files)} />
          <button className="backup-name" title={name} onClick={() => setSourceCwd(joinDir(level.dir, name))}>
            <Icon name="folder" /><strong>{name}</strong>
          </button>
          <span>{state.count} / {files.length} 檔</span><span>{formatStorageBytes(state.size)}</span>
        </div>;
      })}
      {level.leaves.map(file => {
        const key = fileKey(file);
        const pair = scope.pairs.get(pairId(file))!;
        const src = activeSources.find(s => s.id === file.sourceId)!;
        const item = statuses.get(key);
        const path = joinDir(src.path.replace(/[\\/]+$/, ""), file.relativePath);
        const status = excludedKeys.has(key) ? "未選取" : item && statusBadgeText(item.status);
        return <div className="backup-row" key={key}>
          <input type="checkbox" checked={!excludedKeys.has(key)} disabled={locked}
            aria-label={"選取 " + file.fileName} onChange={() => m.toggleSelection(pair)} />
          {grid && !m.running && file.mediaKind === "photo" && <Thumb path={path} key={path} />}
          <span className="backup-name" title={path + (item ? " → " + item.targetRelative : "")}>
            <strong>{file.fileName}</strong>
            <small>{activeSources.length > 1 && src.label + " · "}{file.capturedDisplay}</small>
          </span>
          {pair.length > 1 && <small title={"同步勾選 " + pair.map(f => f.fileName).join("、")}>
            {pair.some(f => f.isRaw) && pair.some(f => /^jpe?g$/i.test(f.extension)) ? "RAW+JPG" : "配對"}
          </small>}
          <span>{formatStorageBytes(file.size)}</span>
          {(item?.warning || file.healthWarning) && <span className="backup-warning" title={item?.warning || file.healthWarning}>警告</span>}
          {status && <span className="ingest-tag">{status}</span>}
        </div>;
      })}
    </div>
  </section>;
}
