//! Durable delivery journal. A destination recorded on another machine is display
//! metadata only. Resuming always requires a newly bound destination.
use super::{
    db::DbState,
    paths::{file_blake3_hex, library_photo_path},
};
use crate::models::{CopyPicksRequest, ProofingPackRequest};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Default, Clone)]
pub struct Worker(Arc<Mutex<Option<Arc<AtomicBool>>>>);
pub struct Permit<'a> {
    worker: &'a Worker,
    cancel: Arc<AtomicBool>,
}
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.worker.0.lock() {
            *slot = None;
        }
    }
}
impl Worker {
    fn start(&self) -> Result<Permit<'_>, String> {
        let mut slot = self.0.lock().map_err(|e| e.to_string())?;
        if slot.is_some() {
            return Err("已有交付工作正在執行".into());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *slot = Some(cancel.clone());
        Ok(Permit {
            worker: self,
            cancel,
        })
    }
    pub fn pause(&self) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .as_ref()
            .ok_or("目前沒有交付工作")?
            .store(true, Ordering::Release);
        Ok(())
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Options {
    Copy {
        preserve: bool,
    },
    Proof {
        mode: String,
        title: String,
        watermark: String,
        edge: u32,
    },
}

#[derive(Debug, Clone)]
pub struct Item {
    pub seq: i64,
    pub id: String,
    pub digest: String,
    pub path: String,
    pub original: String,
    pub target: Option<String>,
    pub state: String,
    pub checkpoint: Option<String>,
}

pub struct Batch<'a> {
    pub db: &'a DbState,
    pub root: &'a Path,
    pub location: super::portable::LibraryLocation,
    pub id: String,
    pub items: Vec<Item>,
    pub options: Options,
    pub destination: String,
    permit: Permit<'a>,
}

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}
fn load(c: &Connection, id: &str) -> Result<Vec<Item>, String> {
    let mut stmt=c.prepare("SELECT i.seq,i.photo_id,i.digest,COALESCE(p.relative_path,''),i.original,i.target,i.state,i.checkpoint
 FROM delivery_items i LEFT JOIN portable_photos p ON i.photo_id=p.photo_id AND p.digest=i.digest
 WHERE i.batch=?1 ORDER BY i.seq").map_err(err)?;
    let items = stmt
        .query_map([id], |r| {
            Ok(Item {
                seq: r.get(0)?,
                id: r.get(1)?,
                digest: r.get(2)?,
                path: r.get(3)?,
                original: r.get(4)?,
                target: r.get(5)?,
                state: r.get(6)?,
                checkpoint: r.get(7)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    if items.is_empty() {
        return Err("找不到交付項目".into());
    }
    Ok(items)
}

impl<'a> Batch<'a> {
    fn start(
        db: &'a DbState,
        root: &'a Path,
        destination: String,
        source: Source,
    ) -> Result<Self, String> {
        if destination.trim().is_empty()
            || !Path::new(&destination).is_absolute()
            || destination.contains('\0')
        {
            return Err("請重新選擇輸出位置".into());
        }
        let permit = db.delivery.start()?;
        db.with_manifest(root, |_, _| Ok(()))?;
        let location = super::portable::LibraryLocation::local(root)?;
        let (id, items, options) =
            db.with_manifest(root, |c, _| start_journal(c, &destination, source))?;
        Ok(Self {
            db,
            root,
            location,
            id,
            items,
            options,
            destination,
            permit,
        })
    }
    pub fn check(&self) -> Result<(), String> {
        if self.permit.cancel.load(Ordering::Acquire) {
            return Err("已暫停，請從交付紀錄繼續。".into());
        }
        self.db.with_manifest(self.root, |_, _| Ok(()))
    }
    pub fn source(&self, item: &Item) -> Result<std::path::PathBuf, String> {
        if item.path.is_empty() {
            return Err("照片已移除或摘要不符".into());
        }
        let path = library_photo_path(&self.location.media, &item.path)?;
        if file_blake3_hex(&path)? != item.digest {
            return Err("原檔內容已變更，請重新掃描".into());
        }
        Ok(path)
    }
    pub fn bind(&self) -> Result<(), String> {
        self.db.with_manifest(self.root, |c, _| {
            c.execute(
                "UPDATE delivery_batches SET destination=?2 WHERE id=?1",
                params![self.id, self.destination],
            )
            .map(|_| ())
            .map_err(err)
        })
    }
    pub fn record(
        &self,
        item: &Item,
        state: &str,
        target: Option<&str>,
        checkpoint: Option<&str>,
        problem: Option<&str>,
    ) -> Result<(), String> {
        self.db.with_manifest(self.root, |c, _| {
            c.execute(
                "UPDATE delivery_items SET state=?3,target=COALESCE(?4,target),
                    checkpoint=COALESCE(?5,checkpoint),problem=?6 WHERE batch=?1 AND seq=?2",
                params![self.id, item.seq, state, target, checkpoint, problem],
            )
            .map_err(err)?;
            Ok(())
        })
    }
    fn settle<T>(
        &self,
        result: Result<T, String>,
        summary: impl FnOnce(&T) -> (Option<String>, Option<String>),
    ) -> Result<T, String> {
        let (output, problem) = match &result {
            Ok(v) => summary(v),
            Err(e) => (None, Some(e.clone())),
        };
        let state = if problem.is_none() {
            "done"
        } else if self.permit.cancel.load(Ordering::Acquire) {
            "paused"
        } else {
            "failed"
        };
        self.db.with_manifest(self.root,|c,_|{
            c.execute(
                "UPDATE delivery_batches SET state=?2,output=?3,problem=?4,updated=unixepoch() WHERE id=?1",
                params![self.id,state,output,problem],
            ).map_err(err)?;
            Ok(())
        })?;
        result
    }
    fn proof(&self) -> Result<crate::models::ProofingPackResult, String> {
        self.settle(super::proofing::render_batch(self), |r| {
            (Some(r.output_path.clone()), None)
        })
    }
    fn copy(
        &self,
        app: Option<&tauri::AppHandle>,
    ) -> Result<crate::models::CopyPicksResult, String> {
        self.settle(super::copy_picks::run(self, app), |r| {
            (
                Some(self.destination.clone()),
                (!r.failed.is_empty()).then(|| format!("{} 個檔案尚未完成", r.failed.len())),
            )
        })
    }
}
enum Source {
    New(Options, Vec<String>),
    Existing(String, bool),
}

fn start_journal(
    c: &mut Connection,
    destination: &str,
    source: Source,
) -> Result<(String, Vec<Item>, Options), String> {
    let tx = c.transaction().map_err(err)?;
    tx.execute(
        "UPDATE delivery_batches SET state='interrupted' WHERE state='running'",
        [],
    )
    .map_err(err)?;
    let (id, options) = match source {
        Source::New(options, paths) => {
            let id = create(&tx, &options, destination)?;
            let mut q=tx.prepare("INSERT INTO delivery_items(batch,seq,photo_id,digest,original,group_key,state)
         SELECT ?1,?2,photo_id,digest,relative_path,?4,'pending' FROM portable_photos WHERE relative_path=?3 AND digest IS NOT NULL").map_err(err)?;
            for (index, path) in paths.iter().enumerate() {
                super::paths::validate_relative_path(path)?;
                if q.execute(params![
                    id,
                    index as i64 + 1,
                    path,
                    Path::new(path).with_extension("").to_string_lossy()
                ])
                .map_err(err)?
                    != 1
                {
                    return Err(format!("{path} 尚未建立摘要，請重新掃描"));
                }
            }
            (id, options)
        }
        Source::Existing(old, reissue) => {
            let (json, state): (String, String) = tx
                .query_row(
                    "SELECT options,state FROM delivery_batches WHERE id=?1",
                    [&old],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(err)?;
            let options: Options = serde_json::from_str(&json).map_err(|e| e.to_string())?;
            if reissue {
                let id = create(&tx, &options, destination)?;
                tx.execute("INSERT INTO delivery_items(batch,seq,photo_id,digest,original,group_key,state)
          SELECT ?1,seq,photo_id,digest,original,group_key,'pending' FROM delivery_items WHERE batch=?2",params![id,old]).map_err(err)?;
                (id, options)
            } else {
                if state == "done" {
                    return Err("此批次已完成，請改用重新輸出".into());
                }
                tx.execute("UPDATE delivery_batches SET attempts=attempts+1,state='running',problem=NULL,updated=unixepoch()
            WHERE id=?1",[&old]).map_err(err)?;
                (old, options)
            }
        }
    };
    let items = load(&tx, &id)?;
    tx.commit().map_err(err)?;
    Ok((id, items, options))
}
fn create(c: &Connection, options: &Options, destination: &str) -> Result<String, String> {
    let (kind, title) = match options {
        Options::Copy { .. } => ("copy", "複製精選"),
        Options::Proof { mode, title, .. } => (mode.as_str(), title.as_str()),
    };
    c.query_row(
        "INSERT INTO delivery_batches(id,kind,title,options,destination,state,started,updated)
 VALUES(lower(hex(randomblob(16))),?1,?2,?3,?4,'running',unixepoch(),unixepoch()) RETURNING id",
        params![
            kind,
            title,
            serde_json::to_string(options).map_err(|e| e.to_string())?,
            destination
        ],
        |r| r.get(0),
    )
    .map_err(err)
}

pub fn proof(
    db: &DbState,
    root: &Path,
    r: ProofingPackRequest,
) -> Result<crate::models::ProofingPackResult, String> {
    if r.relative_paths.is_empty() || r.relative_paths.len() > 2000 {
        return Err("請選擇 1 至 2000 張照片".into());
    }
    let mode = match r.mode.as_str() {
        "folder" => "folder",
        "single-html" => "single-html",
        _ if r.relative_paths.len() > 150 => "folder",
        _ => "single-html",
    };
    let options = Options::Proof {
        mode: mode.into(),
        title: r.title.trim().chars().take(120).collect(),
        watermark: r.watermark_text,
        edge: r.max_edge,
    };
    Batch::start(
        db,
        root,
        r.destination,
        Source::New(options, r.relative_paths),
    )?
    .proof()
}
pub fn copy(
    db: &DbState,
    root: &Path,
    r: CopyPicksRequest,
    app: Option<&tauri::AppHandle>,
) -> Result<crate::models::CopyPicksResult, String> {
    Batch::start(
        db,
        root,
        r.destination,
        Source::New(
            Options::Copy {
                preserve: r.preserve_structure,
            },
            r.relative_paths,
        ),
    )?
    .copy(app)
}
pub fn retry(
    db: &DbState,
    root: &Path,
    id: String,
    destination: String,
    reissue: bool,
    app: Option<&tauri::AppHandle>,
) -> Result<String, String> {
    let batch = Batch::start(db, root, destination, Source::Existing(id, reissue))?;
    match batch.options {
        Options::Copy { .. } => {
            batch.copy(app)?;
        }
        Options::Proof { .. } => {
            batch.proof()?;
        }
    }
    Ok(batch.id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    id: String,
    kind: String,
    title: String,
    destination: String,
    output: Option<String>,
    state: String,
    problem: Option<String>,
    started: i64,
    updated: i64,
    attempts: i64,
    total: i64,
    groups: i64,
    ready: i64,
    issues: Vec<String>,
}

pub fn history(db: &DbState, root: &Path) -> Result<Vec<Summary>, String> {
    let busy = db.delivery.0.lock().map_err(|e| e.to_string())?.is_some();
    db.with_manifest(root, |c, _| read_history(c, busy))
}

fn read_history(c: &Connection, busy: bool) -> Result<Vec<Summary>, String> {
    let mut q = c
        .prepare(
            "SELECT id,kind,title,destination,output,b.state,b.problem,started,updated,attempts,
 count(*),sum(i.state IN ('ready','done')),count(distinct i.group_key)
 FROM delivery_batches b JOIN delivery_items i ON i.batch=b.id GROUP BY id ORDER BY b.rowid DESC",
        )
        .map_err(err)?;
    let mut batches = q
        .query_map([], |r| {
            let mut state: String = r.get(5)?;
            if state == "running" && !busy {
                state = "interrupted".into();
            }
            Ok(Summary {
                id: r.get(0)?,
                kind: r.get(1)?,
                title: r.get(2)?,
                destination: r.get(3)?,
                output: r.get(4)?,
                state,
                problem: r.get(6)?,
                started: r.get(7)?,
                updated: r.get(8)?,
                attempts: r.get(9)?,
                total: r.get(10)?,
                groups: r.get(12)?,
                ready: r.get(11)?,
                issues: vec![],
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    let mut items=c.prepare("SELECT original,problem FROM delivery_items WHERE batch=?1 AND problem IS NOT NULL ORDER BY seq").map_err(err)?;
    for b in batches.iter_mut().filter(|b| b.state != "done") {
        b.issues = items
            .query_map([&b.id], |r| {
                Ok(format!(
                    "{} · {}",
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?
                ))
            })
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?;
    }
    Ok(batches)
}

#[derive(Serialize)]
pub struct Progress {
    ready: i64,
    total: i64,
    failed: i64,
}
pub fn progress(db: &DbState, root: &Path) -> Result<Progress, String> {
    db.with_manifest(root,|c,_|c.query_row("SELECT count(*),COALESCE(sum(state IN ('done','ready')),0),COALESCE(sum(state='failed'),0)
 FROM delivery_items WHERE batch=(SELECT id FROM delivery_batches WHERE state='running' ORDER BY rowid DESC LIMIT 1)",[],|r|
 Ok(Progress{total:r.get(0)?,ready:r.get(1)?,failed:r.get(2)?})).map_err(err))
}

#[cfg(test)]
#[path = "delivery_tests.rs"]
mod tests;
