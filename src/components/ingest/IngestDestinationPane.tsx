import { useEffect, useMemo, useState } from "react";
import type { IngestModel } from "../../hooks/useIngest";
import { formatStorageBytes } from "../../lib/format";
import { destinationLevel, joinDir } from "../../lib/ingestTree";
import { tauriApi } from "../../lib/tauriApi";
import type { IngestDirectoryListing, IngestPlannedFile } from "../../types/ingest";
import { Crumbs, Thumb } from "./IngestRows";
import { Icon } from "../common/Icon";

export function IngestDestinationPane({ model: m }: { model: IngestModel }) {
  const { destRoot: root, destCwd: dir, setDestCwd, activeDestRole: role, planSummary: plan, lastResult,
    showingActivity: locked, showAllDestFolders } = m;
  const date = m.resumed ? "" : m.date;
  const [revision, refresh] = useState(0);
  const { creatingFolder: creating, setCreatingFolder: setCreating } = m;
  const [editing, setEditing] = useState(false);
  const [error, setError] = useState("");
  const location = useMemo(() => ({ root, dir }), [root, dir, lastResult, revision]);
  const [disk, setDisk] = useState<{ location: typeof location; listing: IngestDirectoryListing }>();
  const listing = disk?.location === location ? disk.listing : null;
  const [virtual, setVirtual] = useState<{ id: string; files: IngestPlannedFile[] }>();
  const [previewError, setPreviewError] = useState("");
  const planId = plan?.plannedFolders.some(f => f.role === role && f.relativeDir === dir) ? plan.planId : "";
  const id = JSON.stringify([planId, role, dir]);

  useEffect(() => {
    setEditing(false);
    setError("");
    if (!location.root) return;
    let current = true;
    void tauriApi.listIngestDirectoryEntries(location.root, location.dir).then(listing => {
      if (current) setDisk({ location, listing });
    }).catch(e => { if (current) setError(String(e)); });
    return () => { current = false; };
  }, [location]);

  useEffect(() => {
    setPreviewError("");
    if (!planId) return;
    let current = true;
    void tauriApi.listIngestPlannedFiles(planId, role, dir).then(files => {
      if (current) setVirtual({ id, files });
    }).catch(e => { if (current) setPreviewError(String(e)); });
    return () => { current = false; };
  }, [planId, id, role, dir]);

  const level = useMemo(() => destinationLevel(listing?.entries ?? [], plan?.plannedFolders ?? [],
    virtual?.id === id ? virtual.files : [], role, dir, date, showAllDestFolders),
    [listing, plan, virtual, id, role, dir, date, showAllDestFolders]);
  const space = plan?.spaces.find(s => s.role === role);
  const free = space?.availableBytes ?? listing?.availableBytes;
  const need = space?.requiredBytes ?? 0;
  const key = role === "primary" ? "primaryDestination" : "secondaryDestination";
  const path = dir ? joinDir(root.replace(/[\\/]+$/, ""), dir) : root;
  async function create(name: string) {
    setCreating(true);
    try {
      const created = await tauriApi.createIngestSubfolder(root, dir, name);
      m.refreshPlan();
      setDestCwd(created);
      setEditing(false);
    } catch (e) { setError(String(e)); }
    finally { setCreating(false); }
  }

  return <section className="backup-pane" aria-label="目的地">
    <div className="backup-bar">
      <div className="backup-scroll">
        {(["primary", "secondary"] as const).map(r =>
          <button key={r} aria-pressed={role === r} disabled={creating} onClick={() => m.setActiveDestRole(r)}>
            {r === "primary" ? "主目的地" : "副目的地"}
          </button>)}
        {role === "secondary" && root && <button disabled={locked || creating} aria-label="移除副目的地"
          onClick={() => m.setConfig({ ...m.config, secondaryDestination: "" })}><Icon name="close" /></button>}
      </div>
      <button disabled={locked || creating} onClick={() => m.chooseDestination(role)}>選擇資料夾</button>
      <button disabled={locked || !listing?.exists || !m.scanResult || creating} onClick={() => setEditing(!editing)}>
        <Icon name="folder" />新建資料夾
      </button>
      <button disabled={!root || creating} aria-label="重新整理目的地" title="重新整理目的地"
        onClick={() => { refresh(n => n + 1); if (!locked) m.refreshPlan(); }}><Icon name="refresh" /></button>
    </div>
    <div className="backup-info">
      {root ? <>
        <progress aria-label="所需空間占可用空間比例" max={Math.max(free ?? 0, 1)} value={need} />
        <span className={space?.sufficient === false ? "backup-warning" : ""}>
          需 {formatStorageBytes(need)} / 可用 {free == null ? "未知" : formatStorageBytes(free)}
        </span>
        {dir && listing?.exists && !locked && <button title={path} disabled={creating} onClick={() => m.setConfig({ ...m.config, [key]: path })}>
          設為目的地
        </button>}
      </> : role === "primary" ? "尚未選擇主目的地" : "選填，可同步寫入第二份備份"}
    </div>
    <Crumbs root={root || "目的地"} dir={dir} navigate={setDestCwd} disabled={creating} />
    {editing && !locked && <form className="backup-bar" onSubmit={e => {
      e.preventDefault();
      if (!creating) void create(String(new FormData(e.currentTarget).get("name")));
    }}>
      <input name="name" aria-label="新資料夾名稱" placeholder="新資料夾名稱" required autoFocus />
      <button disabled={creating}>建立</button>
      <button type="button" disabled={creating} onClick={() => { setEditing(false); setError(""); }}>取消</button>
    </form>}
    {(error || previewError) && <div role="alert" className="backup-warning">{error || previewError}</div>}
    <div key={path} className={"backup-files backup-" + m.viewStyle}>
      {!level.items.length && !error && <p className="backup-empty">{!root ? "選擇資料夾以預覽備份位置" :
        !listing || (planId && virtual?.id !== id && !previewError) ? "正在讀取…" : "此層沒有符合條件的項目"}</p>}
      {level.items.map(row => {
        const child = joinDir(dir, row.name);
        return <div key={row.name} className={"backup-row" + (row.pending ? " pending" : "")}>
          {row.isDir ?
            <button className="backup-name" title={row.name} disabled={creating} onClick={() => setDestCwd(child)}>
              <Icon name="folder" /><strong>{row.name}</strong>
            </button> :
            <>
              {m.viewStyle === "grid" && !m.running && row.disk?.isPhoto &&
                <Thumb path={joinDir(root.replace(/[\\/]+$/, ""), child)} />}
              <span className="backup-name" title={row.name}>
                <strong>{row.name}</strong>
                {row.virtual && <small title={row.virtual.sourceRelative}>{row.virtual.sourceRelative}</small>}
              </span>
            </>}
          {(!row.isDir || !!row.pending) && <span>{formatStorageBytes(row.size)}</span>}
          {row.disk && <span className="ingest-tag">磁碟已有</span>}
          {!!row.pending && <span className="ingest-tag ok">
            {row.virtual?.conflictRenamed && "防碰撞改名 · "}待寫入{row.isDir && " " + row.pending + " 檔"}
          </span>}
        </div>;
      })}
    </div>
    {level.hidden > 0 && <button onClick={() => m.setShowAllDestFolders(!showAllDestFolders)}>
      {showAllDestFolders ? "隱藏其他日期資料夾" : "顯示全部既有資料夾（隱藏 " + level.hidden + " 個）"}
    </button>}
  </section>;
}
