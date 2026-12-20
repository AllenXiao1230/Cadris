//! Customer feedback stays separate until an explicit, revision-checked adoption.
use super::{
    db::DbState,
    paths::{file_blake3_hex, library_photo_path},
};
use crate::commands::decisions::{write_edits, ReviewEdit};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Value {
    decision: String,
    rating: u8,
    note: String,
}

#[derive(Serialize)]
struct Row {
    item: String,
    path: String,
    mine: Value,
    client: Option<Value>,
    id: String,
    digest: String,
}

#[derive(Serialize)]
struct Pack {
    id: String,
    title: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    packs: Vec<Pack>,
    pack: String,
    rows: Vec<Row>,
    missing: i64,
    token: String,
    undo: Option<String>,
}

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}
fn value(r: &rusqlite::Row<'_>, offset: usize) -> rusqlite::Result<Value> {
    Ok(Value {
        decision: r.get(offset)?,
        rating: r.get(offset + 1)?,
        note: r.get(offset + 2)?,
    })
}
pub fn comparison(c: &Connection, requested: Option<&str>) -> Result<Comparison, String> {
    let mut q = c
        .prepare(
            "SELECT r.pack,COALESCE(b.title,'') FROM
 (SELECT pack,MAX(rowid) AS ordering FROM client_replies GROUP BY pack
 UNION ALL SELECT pack,0 FROM adoption_undo WHERE pack NOT IN (SELECT pack FROM client_replies)) r
 LEFT JOIN delivery_batches b ON b.id=r.pack ORDER BY r.ordering DESC",
        )
        .map_err(db_err)?;
    let packs = q
        .query_map([], |r| {
            Ok(Pack {
                id: r.get(0)?,
                title: r.get(1)?,
            })
        })
        .map_err(db_err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_err)?;
    let pack = requested
        .map(str::to_owned)
        .or_else(|| packs.first().map(|p| p.id.clone()))
        .unwrap_or_default();
    let mut q=c.prepare("SELECT i.item,p.relative_path,i.photo_id,i.digest,
 COALESCE(d.decision,'unreviewed'),COALESCE(d.rating,0),COALESCE(d.note,''),r.decision,r.rating,r.note
 FROM proof_items i JOIN portable_photos p ON p.photo_id=i.photo_id AND p.digest=i.digest
 JOIN library_photos l ON l.relative_path=p.relative_path LEFT JOIN decisions d ON d.relative_path=p.relative_path
 LEFT JOIN client_replies r ON r.pack=i.pack AND r.item=i.item WHERE i.pack=?1 ORDER BY i.rowid").map_err(db_err)?;
    let rows = q
        .query_map([&pack], |r| {
            Ok(Row {
                item: r.get(0)?,
                path: r.get(1)?,
                id: r.get(2)?,
                digest: r.get(3)?,
                mine: value(r, 4)?,
                client: if r.get::<_, Option<String>>(7)?.is_some() {
                    Some(value(r, 7)?)
                } else {
                    None
                },
            })
        })
        .map_err(db_err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_err)?;
    let total: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM proof_items WHERE pack=?1",
            [&pack],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    let undo = c
        .query_row(
            "SELECT revision FROM adoption_undo WHERE pack=?1",
            [&pack],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_err)?;
    let token = blake3::hash(&serde_json::to_vec(&(&pack, &rows)).map_err(|e| e.to_string())?)
        .to_hex()
        .to_string();
    Ok(Comparison {
        packs,
        pack,
        missing: total - rows.len() as i64,
        rows,
        token,
        undo,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pack: String,
    token: String,
    items: Vec<String>,
    flags: bool,
    stars: bool,
    notes: bool,
    undo: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Change {
    id: String,
    path: String,
    digest: String,
    before: Value,
    after: Value,
}

fn changes(c: &Connection, req: &Request) -> Result<Vec<Change>, String> {
    let view = comparison(c, Some(&req.pack))?;
    if view.token != req.token {
        return Err("回覆或審片資料已變更，請重新開啟比對。".into());
    }
    let mut result = Vec::new();
    if let Some(revision) = &req.undo {
        let data: String = c
            .query_row(
                "SELECT changes FROM adoption_undo WHERE pack=?1 AND revision=?2",
                params![req.pack, revision],
                |r| r.get(0),
            )
            .map_err(|_| "已無法復原這次採用")?;
        let previous: Vec<Change> = serde_json::from_str(&data).map_err(|e| e.to_string())?;
        let current: std::collections::HashMap<_, _> =
            view.rows.into_iter().map(|r| (r.id.clone(), r)).collect();
        for old in previous {
            let row = current.get(&old.id).ok_or("照片已移除，無法復原")?;
            if row.digest != old.digest || row.mine != old.after {
                return Err("採用後已另行編輯，為保留新決定，已停止復原。".into());
            }
            result.push(Change {
                id: old.id,
                path: row.path.clone(),
                digest: old.digest,
                before: old.after,
                after: old.before,
            });
        }
    } else {
        let mut selected: HashSet<_> = req.items.iter().collect();
        if selected.len() != req.items.len() || selected.len() > 2000 {
            return Err("選取清單無效".into());
        }
        for r in view.rows {
            if !selected.remove(&r.item) {
                continue;
            }
            let Some(client) = r.client else { continue };
            let mut after = r.mine.clone();
            if req.flags && client.decision != "unreviewed" {
                after.decision = client.decision
            }
            if req.stars && client.rating > 0 {
                after.rating = client.rating
            }
            if req.notes && !client.note.trim().is_empty() {
                let line = format!("客戶：{}", client.note.trim());
                if after.note != line && !after.note.ends_with(&format!("\n{line}")) {
                    if !after.note.is_empty() {
                        after.note.push('\n');
                    }
                    after.note.push_str(&line);
                }
            }
            if after != r.mine {
                result.push(Change {
                    id: r.id,
                    path: r.path,
                    digest: r.digest,
                    before: r.mine,
                    after,
                })
            }
        }
        if !selected.is_empty() {
            return Err("選取的照片不在目前挑片包".into());
        }
    }
    if result.is_empty() {
        return Err("選取的欄位沒有變更。".into());
    }
    for change in &result {
        let v = &change.after;
        if v.rating > 5
            || !matches!(v.decision.as_str(), "keep" | "unreviewed" | "reject")
            || v.note.chars().count() > 8192
            || v.note.contains('\0')
        {
            return Err(format!(
                "{} 的欄位無效或備註超過 8192 字，未寫入任何變更。",
                change.path
            ));
        }
    }
    Ok(result)
}

pub fn apply(db: &DbState, root: &Path, req: &Request) -> Result<Vec<Change>, String> {
    let plan = db.with_manifest(root, |c, _| changes(c, req))?;
    for edit in &plan {
        if file_blake3_hex(&library_photo_path(root, &edit.path)?)? != edit.digest {
            return Err(format!("{} 原檔已變更，請重新掃描", edit.path));
        }
    }
    db.with_manifest(root, |c, _| {
        let tx = c.transaction().map_err(db_err)?;
        if changes(&tx, req)? != plan {
            return Err("比對結果已改變，未套用。".into());
        }
        let edits = plan
            .iter()
            .map(|v| ReviewEdit {
                relative_path: v.path.clone(),
                decision: (v.before.decision != v.after.decision).then(|| v.after.decision.clone()),
                rating: (v.before.rating != v.after.rating).then_some(v.after.rating),
                note: (v.before.note != v.after.note).then(|| v.after.note.clone()),
                color_label: None,
            })
            .collect::<Vec<_>>();
        write_edits(&tx, &edits)?;
        if req.undo.is_some() {
            tx.execute("DELETE FROM adoption_undo WHERE pack=?1", [&req.pack])
                .map_err(db_err)?;
        } else {
            tx.execute(
                "INSERT OR REPLACE INTO adoption_undo VALUES(?1,lower(hex(randomblob(16))),?2)",
                params![
                    req.pack,
                    serde_json::to_string(&plan).map_err(|e| e.to_string())?
                ],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)
    })?;
    let _ = super::sync::flush_and_spawn_native_sync(db, root);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_adoption_is_atomic_and_undo_detects_intervening_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let db = DbState::default().begin_scan(root).unwrap();
        db.with_manifest(root,|c,_|{
 for path in ["one.jpg","two.jpg","three.jpg"]{
   std::fs::write(root.join(path),path).unwrap();
   c.execute("INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at) VALUES(?1,'x','jpg',1,1,1)",[path]).unwrap();
   c.execute("INSERT INTO portable_photos VALUES(?1,?1,?2)",params![path,file_blake3_hex(&root.join(path))?]).unwrap();
   c.execute("INSERT INTO decisions(relative_path,decision,rating,note,updated_at) VALUES(?1,'reject',3,'mine',1)",[path]).unwrap();
 }
 c.execute_batch("INSERT INTO proof_items SELECT 'a',photo_id,photo_id,digest FROM portable_photos;
 INSERT INTO client_replies VALUES('a','one.jpg','keep',5,'retouch'),('a','two.jpg','keep',0,''),('b','one.jpg','reject',1,'other');
 CREATE TRIGGER fail_second BEFORE UPDATE ON decisions WHEN NEW.relative_path='two.jpg' BEGIN SELECT RAISE(ABORT,'full'); END;").unwrap();Ok(())
 }).unwrap();
        let view = || {
            db.with_manifest(root, |c, _| comparison(c, Some("a")))
                .unwrap()
        };
        assert_eq!(view().rows.len(), 3);
        assert!(view().rows[2].client.is_none());
        let mut req = Request {
            pack: "a".into(),
            token: view().token,
            items: vec!["one.jpg".into(), "two.jpg".into()],
            flags: true,
            stars: true,
            notes: true,
            undo: None,
        };
        assert!(apply(&db, root, &req).is_err());
        assert_eq!(view().rows[0].mine.rating, 3);
        db.with_manifest(root, |c, _| {
            c.execute_batch("DROP TRIGGER fail_second").unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(apply(&db, root, &req).unwrap().len(), 2);
        assert!(apply(&db, root, &req).is_err());
        let adopted = view();
        assert_eq!(adopted.rows[0].mine.note, "mine\n客戶：retouch");
        assert_eq!(adopted.rows[1].mine.rating, 3);
        req.token = adopted.token;
        assert!(apply(&db, root, &req).is_err());
        req.undo = adopted.undo;
        apply(&db, root, &req).unwrap();
        assert_eq!(view().rows[0].mine.note, "mine");
        req.undo = None;
        req.token = view().token;
        req.items.pop();
        apply(&db, root, &req).unwrap();
        db.with_manifest(root, |c, _| {
            c.execute_batch("UPDATE decisions SET rating=2 WHERE relative_path='one.jpg'")
                .unwrap();
            Ok(())
        })
        .unwrap();
        req.undo = view().undo;
        req.token = view().token;
        assert!(apply(&db, root, &req).is_err());
        assert_eq!(view().rows[0].mine.rating, 2);
    }
}
