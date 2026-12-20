//! Explicit delivery of the active library's reviewed photos. Never accept paths from the UI.
use crate::core::db::DbState;
use serde::Serialize;
use std::path::Path;

#[cfg(any(windows, target_os = "macos", test))]
use crate::core::paths::{library_photo_path, modified_at};

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryResult {
    synced: usize,
    removed: usize,
    failed: usize,
    issues: Vec<String>,
}

#[cfg(any(windows, target_os = "macos", test))]
#[derive(Serialize)]
struct Entry {
    relative: String,
    decision: String,
    rating: u8,
    color: String,
    size: u64,
    modified: u64,
    digest: Option<String>,
    #[cfg(target_os = "macos")]
    revision: Option<i64>,
}

#[cfg(any(windows, target_os = "macos", test))]
fn reviewed(db: &DbState, root: &Path, keep: usize, reject: usize) -> Result<Vec<Entry>, String> {
    db.with_manifest(root, |conn, _| {
        let mut stmt = conn
            .prepare(
                "SELECT p.relative_path, d.decision,d.rating,d.color_label,p.size,p.modified_at,i.digest,q.revision
            FROM library_photos p JOIN decisions d USING(relative_path)
            LEFT JOIN portable_photos i USING(relative_path)
            LEFT JOIN native_sync_queue q USING(relative_path)
            WHERE d.decision IN ('keep','reject') OR (?1 AND i.photo_id IN (SELECT photo_id FROM finder_tracked)) ORDER BY p.relative_path",
            )
            .map_err(|e| e.to_string())?;
        let entries = stmt
            .query_map([cfg!(target_os="macos")], |r| {
                Ok(Entry {
                    relative: r.get(0)?,
                    decision: r.get(1)?,
                    rating: r.get(2)?,
                    color: r.get(3)?,
                    size: r.get::<_, i64>(4)? as u64,
                    modified: r.get::<_, i64>(5)? as u64,
                    digest:r.get(6)?,
                    #[cfg(target_os="macos")]
                    revision:r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if entries.iter().filter(|r|r.decision=="reject").count()!=reject
            || entries.iter().filter(|r| r.decision == "keep").count() != keep
        {
            return Err("審片數量已變更，請重新整理圖庫後再同步。".into());
        }
        Ok(entries)
    })
}

#[cfg(any(windows, target_os = "macos", test))]
impl Entry {
    fn source(&self, root: &Path) -> Result<std::path::PathBuf, String> {
        let path = library_photo_path(root, &self.relative)?;
        let meta = path.metadata().map_err(|e| e.to_string())?;
        if self.size != meta.len() || self.modified != modified_at(&meta) {
            return Err("檔案已變更，請重新整理圖庫".into());
        }
        let expected = self.digest.as_ref().ok_or("缺少來源摘要，請重新掃描")?;
        if crate::core::paths::file_blake3_hex(&path)? != *expected {
            return Err("來源摘要不符，請確認原檔".into());
        }
        Ok(path)
    }
}

#[cfg(any(windows, target_os = "macos"))]
impl DeliveryResult {
    fn failure(&mut self, path: &str, error: String) {
        self.failed += 1;
        if self.issues.len() < 100 {
            self.issues.push(format!("{path} · {error}"));
        }
    }
}

#[cfg(windows)]
#[path = "explorer_links.rs"]
pub mod explorer;

#[derive(Serialize)]
struct Diff {
    path: String,
    action: &'static str,
    detail: String,
}
#[derive(Serialize)]
pub struct Preview {
    pub token: String,
    rows: Vec<Diff>,
}

pub fn preview(db: &DbState, root: &Path, keep: usize, reject: usize) -> Result<Preview, String> {
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (db, root, keep, reject);
        Ok(Preview {
            token: String::new(),
            rows: vec![Diff {
                path: String::new(),
                action: "不可用",
                detail: "需在對應裝置檢查".into(),
            }],
        })
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let entries = reviewed(db, root, keep, reject)?;
        inspect(db, root, &entries)
    }
}
#[cfg(any(windows, target_os = "macos"))]
fn inspect(db: &DbState, root: &Path, entries: &[Entry]) -> Result<Preview, String> {
    #[cfg(windows)]
    let rows = explorer::differences(db, root, entries)?;
    #[cfg(target_os = "macos")]
    let rows: Vec<_> = entries
        .iter()
        .map(|e| {
            let pair = e
                .source(root)
                .and_then(|p| super::sync::finder_diff(&p, &e.decision, &e.color, Some(e.rating)));
            let (action, detail) = match pair {
                Err(error) => ("不可用", error),
                Ok((a, b)) => {
                    let tags = |v: Vec<String>| {
                        v.into_iter()
                            .filter(|v| v.starts_with("Cadris: "))
                            .map(|v| v.replace('\n', "/"))
                            .collect::<Vec<_>>()
                            .join("、")
                    };
                    let (old, new) = (tags(a), tags(b));
                    (
                        if old == new {
                            "無需更新"
                        } else if old.is_empty() {
                            "新增"
                        } else if new.is_empty() {
                            "移除"
                        } else {
                            "變更"
                        },
                        format!("{old} → {new}"),
                    )
                }
            };
            Diff {
                path: e.relative.clone(),
                action,
                detail,
            }
        })
        .collect();
    let _ = db;
    let data = serde_json::to_vec(&(entries, &rows, crate::core::paths::directory_id(root)?))
        .map_err(|e| e.to_string())?;
    Ok(Preview {
        token: blake3::hash(&data).to_hex().to_string(),
        rows,
    })
}

pub fn deliver(
    db: &DbState,
    root: &Path,
    keep: usize,
    reject: usize,
    token: &str,
) -> Result<DeliveryResult, String> {
    #[cfg(any(windows, target_os = "macos"))]
    static DELIVERY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[cfg(any(windows, target_os = "macos"))]
    let _delivery = DELIVERY.try_lock().map_err(|_| "已審項目正在同步中")?;
    #[cfg(target_os = "macos")]
    let _guard = super::sync::lock_native_writer()?;
    #[cfg(any(windows, target_os = "macos"))]
    let entries = reviewed(db, root, keep, reject)?;
    #[cfg(any(windows, target_os = "macos"))]
    let checked = inspect(db, root, &entries)?;
    #[cfg(any(windows, target_os = "macos"))]
    if checked.token != token {
        return Err("差異已變更，請重新預覽".into());
    }
    #[cfg(windows)]
    {
        explorer::publish(db, root, &entries)
    }
    #[cfg(target_os = "macos")]
    {
        let mut result = DeliveryResult::default();
        let mut completed = Vec::new();
        for (item, diff) in entries.into_iter().zip(checked.rows) {
            db.with_manifest(root, |_, _| Ok(()))?;
            if diff.action == "無需更新" {
                completed.push(item);
                continue;
            }
            if diff.action == "不可用" {
                result.failure(&item.relative, diff.detail);
                continue;
            }
            match item.source(root).and_then(|path| {
                super::sync::write_finder_tags(
                    &path,
                    &item.decision,
                    &item.color,
                    Some(item.rating),
                )
            }) {
                Ok(_) => {
                    if item.decision == "unreviewed" {
                        result.removed += 1;
                    } else {
                        result.synced += 1;
                    }
                    completed.push(item)
                }
                Err(error) => result.failure(&item.relative, error),
            }
        }
        db.with_manifest(root, |conn, _| {
            let transaction = conn.transaction().map_err(|e| e.to_string())?;
            {
                let mut remove = transaction
                    .prepare(
                        "DELETE FROM native_sync_queue
                     WHERE relative_path=?1 AND revision=?2",
                    )
                    .map_err(|e| e.to_string())?;
                for item in completed {
                    let sql = if item.decision == "unreviewed" {
                        "DELETE FROM finder_tracked WHERE photo_id IN (SELECT photo_id FROM portable_photos WHERE relative_path=?1)"
                    } else {
                        "INSERT OR IGNORE INTO finder_tracked SELECT photo_id FROM portable_photos WHERE relative_path=?1"
                    };
                    transaction.execute(sql,[&item.relative]).map_err(|e|e.to_string())?;
                    remove
                        .execute(rusqlite::params![item.relative,item.revision])
                        .map_err(|e| e.to_string())?;
                }
            }
            transaction.commit().map_err(|e| e.to_string())
        })?;
        Ok(result)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (db, root, keep, reject, token);
        Err("已審項目同步目前支援 Windows 和 macOS。".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn delivery_uses_the_active_manifest_and_handles_a_changed_photo() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let db = DbState::default().begin_scan(root).unwrap();
        let path = root.join("one.jpg");
        std::fs::write(&path, b"abc").unwrap();
        let time = modified_at(&path.metadata().unwrap()) as i64;
        db.with_manifest(root, |conn, _| {
            conn.execute(
                "INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at)
                 VALUES('one.jpg','one','jpg',3,?1,1)", [time],
            ).unwrap();
            conn.execute("INSERT INTO portable_photos VALUES('one.jpg','one',?1)",[crate::core::paths::file_blake3_hex(&path)?]).unwrap();
            conn.execute_batch(
                "INSERT INTO decisions(relative_path,decision,rating,color_label,updated_at)
                 VALUES('one.jpg','keep',3,'yellow',1);
                 INSERT INTO native_sync_queue(relative_path,decision,color_label,queued_at)
                 VALUES('one.jpg','keep','yellow',1);",
            ).unwrap();
            Ok(())
        }).unwrap();
        let result = deliver(&db, root, 1, 0, &preview(&db, root, 1, 0).unwrap().token).unwrap();
        assert_eq!(result.synced, 1, "{:?}", result.issues);
        let status = db
            .with_manifest(root, |conn, _| {
                crate::core::sync::read_native_sync_status(conn)
            })
            .unwrap();
        #[cfg(windows)]
        {
            assert!(status.has_shortcuts);
            assert!(explorer::output(&db, root).unwrap().is_dir());
        }
        #[cfg(target_os = "macos")]
        {
            assert_eq!(status.pending, 0);
            let tags = crate::core::sync::read_native_finder_tags(&path);
            assert_eq!(
                tags,
                ["Cadris: Keep\n2", "Cadris: Yellow\n5", "Cadris: ★★★"]
            );
        }
        let second = preview(&db, root, 1, 0).unwrap();
        assert_eq!(deliver(&db, root, 1, 0, &second.token).unwrap().synced, 0);
        std::fs::write(&path, b"changed").unwrap();
        assert!(deliver(&db, root, 1, 0, &second.token).is_err());
        assert_eq!(
            deliver(&db, root, 1, 0, &preview(&db, root, 1, 0).unwrap().token)
                .unwrap()
                .failed,
            1
        );
    }

    #[test]
    fn reviewed_uses_all_indexed_decisions_and_rejects_changed_sources() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let db = DbState::default();
        let task = db.begin_scan(root).unwrap();
        let path = root.join("a.jpg");
        std::fs::write(&path, b"abc").unwrap();
        let time = modified_at(&path.metadata().unwrap());
        task.with_manifest(root,|conn,_|{
            conn.execute_batch("WITH RECURSIVE files(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM files WHERE i<513)
                INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at)
                SELECT i||'.ARW','a','ARW',1,1,1 FROM files;
                INSERT INTO decisions(relative_path,decision,rating,color_label,updated_at)
                SELECT relative_path,'keep',5,'blue',1 FROM library_photos;
                INSERT INTO decisions(relative_path,decision,rating,updated_at) VALUES
                ('a.jpg','reject',0,1),('removed.jpg','keep',3,1),('b.jpg','unreviewed',5,1);
                INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at) VALUES
                ('b.jpg','b','jpg',1,1,1);").unwrap();
            conn.execute("INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at)
                VALUES('a.jpg','a','jpg',3,?1,1)",[time as i64]).unwrap();
            Ok(())
        }).unwrap();
        assert!(reviewed(&task, root, 513, 0).is_err());
        let entries = reviewed(&task, root, 513, 1).unwrap();
        assert_eq!(entries.len(), 514);
        assert_eq!(entries[0].rating, 5);
        assert_eq!(entries[0].color, "blue");

        let mut photo = entries
            .into_iter()
            .find(|p| p.decision == "reject")
            .unwrap();
        photo.digest = Some(crate::core::paths::file_blake3_hex(&path).unwrap());
        assert!(photo.source(root).is_ok());
        std::fs::write(&path, b"def").unwrap();
        photo.modified = modified_at(&path.metadata().unwrap());
        assert!(photo.source(root).is_err());
        std::fs::write(&path, b"changed").unwrap();
        assert!(photo.source(root).is_err());
    }
}
