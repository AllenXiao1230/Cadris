//! Portable write intents live beside the decisions. Window state is never
//! evidence that an external sidecar was successfully written.
use super::{
    db::DbState,
    export::{self, ExportRow},
    paths::{file_blake3_hex, validate_relative_path},
};
use crate::models::XmpSyncResult;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path, sync::Mutex};
fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

pub fn init(c: &Connection) -> Result<(), String> {
    c.execute_batch("
 CREATE TABLE IF NOT EXISTS explorer_links(folder TEXT NOT NULL,name TEXT NOT NULL,digest TEXT NOT NULL,PRIMARY KEY(folder,name));
 CREATE TABLE IF NOT EXISTS handoff_receipts(revision INTEGER PRIMARY KEY,device TEXT,closed_at INTEGER);
 CREATE TABLE IF NOT EXISTS xmp_pending(photo_id TEXT PRIMARY KEY,relative_path TEXT NOT NULL,digest TEXT NOT NULL,revision INTEGER NOT NULL,problem TEXT,attempted INTEGER);
 CREATE INDEX IF NOT EXISTS pending_path ON xmp_pending(relative_path);
 CREATE TABLE IF NOT EXISTS xmp_base(sidecar TEXT PRIMARY KEY,digest TEXT NOT NULL,payload TEXT);
 CREATE TABLE IF NOT EXISTS xmp_bulk(id INTEGER PRIMARY KEY,problem TEXT);
 CREATE TEMP TABLE session_options(auto_xmp INTEGER,was_dirty INTEGER,device TEXT);
 INSERT INTO session_options SELECT 0,dirty,'' FROM portable_library;
 CREATE TEMP TABLE inherited_finder AS SELECT relative_path,revision FROM native_sync_queue;
 CREATE INDEX temp.inherited_paths ON inherited_finder(relative_path,revision);
 ").map_err(err)?;
    // Reject damaged or unsupported auxiliary tables before accepting edits.
    for sql in [
        "SELECT revision,device,closed_at FROM handoff_receipts LIMIT 0",
        "SELECT photo_id,relative_path,digest,revision,problem,attempted FROM xmp_pending LIMIT 0",
        "SELECT sidecar,digest,payload FROM xmp_base LIMIT 0",
        "SELECT id,problem FROM xmp_bulk LIMIT 0",
        "SELECT folder,name,digest FROM explorer_links LIMIT 0",
    ] {
        c.prepare(sql)
            .map_err(|e| format!("交接資料表欄位不完整，請先還原圖庫：{e}"))?;
    }
    for op in [
        "INSERT",
        "UPDATE OF rating,decision,note,color_label,keywords_json,iptc_json",
    ] {
        c.execute_batch(&format!("CREATE TEMP TRIGGER queue_xmp_{} AFTER {op} ON main.decisions BEGIN
     INSERT INTO xmp_pending(photo_id,relative_path,digest,revision)
     SELECT photo_id,relative_path,digest,random() FROM portable_photos p
     WHERE relative_path=NEW.relative_path AND digest IS NOT NULL AND
      ((SELECT auto_xmp FROM session_options)=1 OR EXISTS(SELECT 1 FROM xmp_pending x WHERE x.photo_id=p.photo_id))
     ON CONFLICT(photo_id) DO UPDATE SET revision=random(),relative_path=excluded.relative_path;
 END;",op.split_whitespace().next().unwrap_or_default())).map_err(err)?;
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Pending {
    sidecar: String,
    paths: Vec<String>,
    error: String,
    attempted: Option<i64>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    library_id: String,
    mount: String,
    revision: i64,
    was_dirty: bool,
    device: String,
    closed_at: Option<i64>,
    reviewed: i64,
    total: i64,
    finder: i64,
    shortcuts: i64,
    deliveries: i64,
    xmp: Vec<Pending>,
    bulk: Option<String>,
}
fn sidecar(path: &str) -> String {
    Path::new(path)
        .with_extension("xmp")
        .to_string_lossy()
        .replace('\\', "/")
}

pub fn status(db: &DbState, root: &Path, auto: Option<bool>) -> Result<Status, String> {
    db.with_manifest(root, |c, _| read_status(c, root, auto))
}

fn read_status(c: &Connection, root: &Path, auto: Option<bool>) -> Result<Status, String> {
    if let Some(enabled) = auto {
        c.execute("UPDATE session_options SET auto_xmp=?1", [enabled])
            .map_err(err)?;
    }
    let mount = blake3::hash(
        &serde_json::to_vec(&super::paths::directory_id(&root.join(".cadris"))?)
            .map_err(|e| e.to_string())?,
    )
    .to_hex()
    .to_string();
    let mut q=c.prepare("SELECT COALESCE(p.relative_path,x.relative_path),CASE WHEN p.photo_id IS NULL THEN '來源身分待核對' ELSE COALESCE(x.problem,'待寫入') END,x.attempted
 FROM xmp_pending x LEFT JOIN portable_photos p ON x.photo_id=p.photo_id AND p.digest=x.digest ORDER BY 1").map_err(err)?;
    let mut rows = q.query([]).map_err(err)?;
    let mut groups = BTreeMap::new();
    while let Some(r) = rows.next().map_err(err)? {
        let path: String = r.get(0).map_err(err)?;
        let key = sidecar(&path);
        groups
            .entry(key.clone())
            .or_insert(Pending {
                sidecar: key,
                paths: vec![],
                error: r.get(1).map_err(err)?,
                attempted: r.get(2).map_err(err)?,
            })
            .paths
            .push(path);
    }
    c.query_row("SELECT l.library_id,l.revision,o.was_dirty,COALESCE(h.device,''),h.closed_at,
 (SELECT COUNT(*) FROM library_photos JOIN decisions USING(relative_path) WHERE decision IN ('keep','reject')),
 (SELECT COUNT(*) FROM library_photos),(SELECT COUNT(*) FROM native_sync_queue),(SELECT COUNT(*) FROM explorer_links),
 (SELECT COUNT(*) FROM delivery_batches WHERE state!='done'),(SELECT problem FROM xmp_bulk WHERE id=1)
 FROM portable_library l CROSS JOIN session_options o LEFT JOIN handoff_receipts h ON h.revision=l.revision",[],|r|Ok(Status{
 library_id:r.get(0)?,mount,revision:r.get(1)?,was_dirty:r.get(2)?,device:r.get(3)?,closed_at:r.get(4)?,reviewed:r.get(5)?,total:r.get(6)?,finder:r.get(7)?,shortcuts:r.get(8)?,deliveries:r.get(9)?,xmp:groups.into_values().collect(),bulk:r.get(10)?})).map_err(err)
}

fn external(root: &Path, key: &str) -> Result<String, String> {
    let path = root.join(validate_relative_path(key)?);
    let parent = path
        .parent()
        .ok_or("無效的 XMP 路徑")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !parent.starts_with(root.canonicalize().map_err(|e| e.to_string())?) {
        return Err("XMP 超出圖庫".into());
    }
    match path.symlink_metadata() {
        Ok(m) if m.file_type().is_file() && m.len() <= 32 * 1024 * 1024 => file_blake3_hex(&path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("missing".into()),
        _ => Err("XMP 路徑無效、非一般檔案或檔案過大".into()),
    }
}

struct Group {
    rows: Vec<ExportRow>,
    tickets: Vec<(String, i64)>,
    base: Option<(String, Option<String>)>,
}
pub fn sync(
    db: &DbState,
    root: &Path,
    selected: Option<&[String]>,
    people: bool,
) -> Result<XmpSyncResult, String> {
    static WRITER: Mutex<()> = Mutex::new(());
    let _guard = WRITER.lock().map_err(|_| "無法取得 XMP 寫入鎖")?;
    let mut result = XmpSyncResult {
        written: 0,
        skipped: 0,
        failed: vec![],
        retry_paths: vec![],
    };
    // A batch marker survives even if the initial inventory cannot be read.
    if selected.is_none() {
        db.with_manifest(root, |c, _| {
            c.execute(
                "INSERT OR REPLACE INTO xmp_bulk VALUES(1,'清單未建立，請重新核對全圖庫')",
                [],
            )
            .map_err(err)?;
            Ok(())
        })?;
    }
    let groups = db.with_manifest(root, |c, _| inventory(c, selected, people, &mut result))?;
    for (key, g) in groups {
        let paths: Vec<_> = g.rows.iter().map(|r| r.relative_path.clone()).collect();
        let payload = blake3::hash(&serde_json::to_vec(&g.rows).map_err(|e| e.to_string())?)
            .to_hex()
            .to_string();
        let write = (|| -> Result<(usize, String), String> {
            super::portable::verify_sources(db, root, paths.iter())?;
            let before = external(root, &key)?;
            if g.base.as_ref().is_some_and(|(b, _)| *b != before) {
                return Err("側車檔已由外部變更，請先檢查內容".into());
            }
            db.with_manifest(root, |c, _| {
                for (id, revision) in &g.tickets {
                    let current = c.query_row(
                        "SELECT EXISTS(SELECT 1 FROM xmp_pending x JOIN portable_photos p
                         USING(photo_id,relative_path,digest) WHERE x.photo_id=?1 AND x.revision=?2)",
                        params![id, revision],
                        |r| r.get::<_, bool>(0),
                    ).map_err(err)?;
                    if !current {
                        return Err("已有新決定，請依最新內容重試".into());
                    }
                }
                if g.base.as_ref().is_some_and(|(hash,last)| *hash==before && last.as_ref()==Some(&payload)) {
                    return Ok((0,before));
                }
                c.execute("INSERT OR REPLACE INTO xmp_base VALUES(?1,?2,NULL)",[&key,&before]).map_err(err)?;
                let response = export::sync_checked(root, g.rows, true, Some(&before))?;
                if let Some(reason) = response.failed.first() {
                    return Err(reason.clone());
                }
                Ok((response.written, external(root, &key)?))
            })
        })();
        db.with_manifest(root, |c, _| {
            let tx = c.transaction().map_err(err)?;
            if let Ok((_, hash)) = &write {
                tx.execute(
                    "INSERT OR REPLACE INTO xmp_base VALUES(?1,?2,?3)",
                    [&key, hash, &payload],
                )
                .map_err(err)?;
            }
            for (id, rev) in &g.tickets {
                if let Err(problem) = &write {
                    tx.execute(
                        "UPDATE xmp_pending SET problem=?3 WHERE photo_id=?1 AND revision=?2",
                        params![id, rev, problem],
                    )
                    .map_err(err)?;
                } else {
                    tx.execute(
                        "DELETE FROM xmp_pending WHERE photo_id=?1 AND revision=?2",
                        params![id, rev],
                    )
                    .map_err(err)?;
                }
            }
            tx.commit().map_err(err)
        })?;
        match write {
            Ok((0, _)) => result.skipped += paths.len(),
            Ok((count, _)) => result.written += count,
            Err(reason) => {
                result.retry_paths.extend(paths);
                result.failed.push(format!("{key} · {reason}"));
            }
        }
    }
    Ok(result)
}

fn inventory(
    c: &mut Connection,
    selected: Option<&[String]>,
    people: bool,
    result: &mut XmpSyncResult,
) -> Result<BTreeMap<String, Group>, String> {
    let tx = c.transaction().map_err(err)?;
    let rows = export::read_xmp_rows(&tx, selected, people)?;
    let mut groups = BTreeMap::<String, Group>::new();
    let mut wanted = std::collections::HashSet::new();
    if let Some(selected) = selected {
        let found: std::collections::HashSet<_> =
            rows.iter().map(|r| r.relative_path.as_str()).collect();
        if let Some(missing) = selected.iter().find(|p| !found.contains(p.as_str())) {
            return Err(format!("{missing} 已不在圖庫，待辦仍保留"));
        }
    }
    for row in &rows {
        if selected.is_some()
            || row.decision != "unreviewed"
            || row.rating > 0
            || row.color_label != "none"
            || !row.note.is_empty()
            || !row.keywords.is_empty()
            || row.iptc != crate::models::PhotoIptc::default()
        {
            wanted.insert(sidecar(&row.relative_path));
        }
    }
    {
        let mut q = tx
            .prepare("SELECT relative_path FROM xmp_pending")
            .map_err(err)?;
        for p in q.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
            wanted.insert(sidecar(&p.map_err(err)?));
        }
    }
    for row in rows {
        let key = sidecar(&row.relative_path);
        if !wanted.contains(&key) {
            result.skipped += 1;
            continue;
        }
        let (id, digest): (String, String) = tx
            .query_row(
                "SELECT photo_id,digest FROM portable_photos WHERE relative_path=?1",
                [&row.relative_path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| format!("{} 缺少照片身分或摘要", row.relative_path))?;
        // Never transfer an orphaned retry to a new photo occupying an old path.
        if tx.query_row("SELECT EXISTS(SELECT 1 FROM xmp_pending x WHERE x.relative_path=?1 AND x.photo_id!=?2 AND NOT EXISTS(SELECT 1 FROM portable_photos p WHERE p.photo_id=x.photo_id AND p.relative_path!=?1))",params![row.relative_path,id],|r|r.get::<_,bool>(0)).map_err(err)?{
    return Err(format!("{} 照片身分已變更，保留原待辦",row.relative_path));
  }
        let rev:i64=tx.query_row("INSERT INTO xmp_pending VALUES(?1,?2,?3,random(),NULL,unixepoch())
   ON CONFLICT(photo_id) DO UPDATE SET revision=random(),attempted=unixepoch(),relative_path=excluded.relative_path
   WHERE digest=excluded.digest RETURNING revision",params![id,row.relative_path,digest],|r|r.get(0)).map_err(|_|"來源摘要已變更，未覆寫 XMP")?;
        let group = groups.entry(key).or_insert_with(|| Group {
            rows: vec![],
            tickets: vec![],
            base: None,
        });
        group.rows.push(row);
        group.tickets.push((id, rev));
    }
    for (key, g) in &mut groups {
        g.base = tx
            .query_row(
                "SELECT digest,payload FROM xmp_base WHERE sidecar=?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
    }
    if selected.is_none() {
        tx.execute("DELETE FROM xmp_bulk WHERE id=1", [])
            .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receipt_failure_keeps_dirty_revision_and_writer() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let db = DbState::default();
        {
            let task = db.begin_scan(root).unwrap();
            task.with_manifest(root, |c, _| {
                c.execute_batch(
                    "CREATE TEMP TRIGGER fail_receipt BEFORE INSERT ON handoff_receipts
                  BEGIN SELECT RAISE(ABORT,'disk full'); END;",
                )
                .map_err(err)
            })
            .unwrap();
        }
        assert!(db.close_library(root, || Ok(())).is_err());
        {
            let task = db.task(root).unwrap();
            task.with_manifest(root, |c, _| {
                let state = c
                    .query_row("SELECT dirty,revision FROM portable_library", [], |r| {
                        Ok((r.get::<_, bool>(0)?, r.get::<_, i64>(1)?))
                    })
                    .map_err(err)?;
                assert_eq!(state, (true, 0));
                c.execute_batch("DROP TRIGGER temp.fail_receipt")
                    .map_err(err)
            })
            .unwrap();
        }
        db.close_library(root, || Ok(())).unwrap();
    }
    #[test]
    fn incomplete_tables_fail_closed() {
        let temp = tempfile::tempdir().unwrap();
        super::super::db::open_manifest(temp.path())
            .unwrap()
            .execute_batch("DROP TABLE xmp_base;CREATE TABLE xmp_base(sidecar TEXT PRIMARY KEY)")
            .unwrap();
        assert!(super::super::db::open_manifest(temp.path()).is_err());
    }

    #[test]
    fn paired_pending_survives_handoff_and_retries_only_the_newest_revision() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("old");
        std::fs::create_dir(&old).unwrap();
        let db = DbState::default();
        let task = db.begin_scan(&old).unwrap();
        assert!(!status(&task, &old, Some(true)).unwrap().was_dirty);
        let paths = vec!["a.ARW".to_string(), "a.JPG".into()];
        task.with_manifest(&old,|c,_|{
   for name in &paths{
    let path=old.join(name);
    std::fs::write(&path,b"source").unwrap();
    c.execute("INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at) VALUES(?1,'a','jpg',6,0,0)",[name]).unwrap();
    c.execute("INSERT INTO portable_photos VALUES(?1,?1,?2)",params![name,file_blake3_hex(&path)?]).unwrap();
    c.execute("INSERT INTO decisions(relative_path,decision,rating,updated_at) VALUES(?1,'keep',2,1)",[name]).unwrap();
   }
   c.execute("UPDATE session_options SET device='desk'",[]).unwrap();Ok(())
  }).unwrap();
        std::fs::create_dir(old.join("a.xmp")).unwrap();
        let result = sync(&task, &old, Some(&paths), false).unwrap();
        assert_eq!(result.failed.len(), 1);
        let m = status(&task, &old, None).unwrap();
        assert_eq!((m.xmp.len(), m.xmp[0].paths.len()), (1, 2));
        drop(task);
        db.close_library(&old, || Ok(())).unwrap();
        let root = temp.path().join("new");
        std::fs::rename(old, &root).unwrap();
        let reopened = db.begin_scan(&root).unwrap();
        let next = status(&reopened, &root, None).unwrap();
        assert_eq!(next.device, "desk");
        assert_eq!(next.library_id, m.library_id);
        assert_eq!(next.xmp.len(), 1);
        reopened
            .with_manifest(&root, |c, _| {
                c.execute("UPDATE decisions SET rating=5", []).unwrap();
                Ok(())
            })
            .unwrap();
        std::fs::remove_dir(root.join("a.xmp")).unwrap();
        assert_eq!(
            sync(&reopened, &root, Some(&paths), false).unwrap().written,
            1
        );
        assert!(status(&reopened, &root, None).unwrap().xmp.is_empty());
        let path = root.join("a.xmp");
        assert_eq!(
            export::parse_xmp_metadata_full(&std::fs::read_to_string(&path).unwrap()).rating,
            Some(5)
        );
        assert_eq!(
            sync(&reopened, &root, Some(&paths), false).unwrap().written,
            0
        );
        std::fs::write(&path, b"other editor").unwrap();
        assert_eq!(
            sync(&reopened, &root, Some(&paths), false)
                .unwrap()
                .failed
                .len(),
            1
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"other editor");
    }
}
