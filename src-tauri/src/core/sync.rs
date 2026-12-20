use crate::{
    core::{db::DbState, paths::library_photo_path},
    models::{NativeSyncStatus, SyncIssue},
};
use rusqlite::{params, Connection};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

pub const MAX_AUTO_SYNC_ATTEMPTS: i64 = 5;
static NATIVE_SYNC_WORKER_ACTIVE: AtomicBool = AtomicBool::new(false);

#[cfg(all(test, target_os = "macos"))]
pub fn sync_native_metadata(
    path: &Path,
    decision: &str,
    color_label: &str,
) -> Result<bool, String> {
    write_finder_tags(path, decision, color_label, None)
}

#[cfg(target_os = "macos")]
pub(super) fn lock_native_writer() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    WRITER.lock().map_err(|_| "無法取得 Finder 同步鎖".into())
}

#[cfg(any(target_os = "macos", test))]
fn merged_tags(
    existing: Vec<String>,
    decision: &str,
    color_label: &str,
    rating: Option<u8>,
) -> Vec<String> {
    let mut tags: Vec<String> = existing
        .into_iter()
        .filter(|tag| {
            let name = tag.split('\n').next().unwrap_or(tag);
            if (rating.is_some() || decision == "unreviewed")
                && matches!(
                    name,
                    "Cadris: ★" | "Cadris: ★★" | "Cadris: ★★★" | "Cadris: ★★★★" | "Cadris: ★★★★★"
                )
            {
                return false;
            }
            !matches!(
                name,
                "Cadris: Keep"
                    | "Cadris: Reject"
                    | "Cadris: Red"
                    | "Cadris: Yellow"
                    | "Cadris: Blue"
                    | "Cadris: Purple"
            )
        })
        .collect();
    match decision {
        "keep" => tags.push("Cadris: Keep\n2".into()),
        "reject" => tags.push("Cadris: Reject\n6".into()),
        _ => {}
    }
    match color_label {
        "red" => tags.push("Cadris: Red\n6".into()),
        "yellow" => tags.push("Cadris: Yellow\n5".into()),
        "blue" => tags.push("Cadris: Blue\n4".into()),
        "purple" => tags.push("Cadris: Purple\n3".into()),
        _ => {}
    }
    if let Some(stars @ 1..=5) = rating.filter(|_| decision != "unreviewed") {
        tags.push(format!("Cadris: {}", "★".repeat(stars as usize)));
    }
    tags
}

#[cfg(target_os = "macos")]
pub(super) fn finder_diff(
    path: &Path,
    decision: &str,
    color_label: &str,
    rating: Option<u8>,
) -> Result<(Vec<String>, Vec<String>), String> {
    const ATTRIBUTE: &str = "com.apple.metadata:_kMDItemUserTags";
    let existing = match xattr::get(path, ATTRIBUTE)
        .map_err(|error| format!("無法讀取 Finder 標籤：{error}"))?
    {
        Some(bytes) => plist::from_bytes::<Vec<String>>(&bytes).map_err(|error| {
            format!("既有的 Finder 標籤格式無法解析，為避免覆蓋已中止寫入：{error}")
        })?,
        None => Vec::new(),
    };
    let tags = merged_tags(existing.clone(), decision, color_label, rating);
    Ok((existing, tags))
}
#[cfg(target_os = "macos")]
pub(super) fn write_finder_tags(
    path: &Path,
    decision: &str,
    color_label: &str,
    rating: Option<u8>,
) -> Result<bool, String> {
    const ATTRIBUTE: &str = "com.apple.metadata:_kMDItemUserTags";
    let (existing, tags) = finder_diff(path, decision, color_label, rating)?;
    if tags == existing {
        return Ok(true);
    }
    if tags.is_empty() {
        match xattr::remove(path, ATTRIBUTE) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("無法移除 Finder 標籤：{error}")),
        }
        return Ok(true);
    }
    let mut bytes = Vec::new();
    plist::to_writer_binary(&mut bytes, &tags)
        .map_err(|error| format!("無法編碼 Finder 標籤：{error}"))?;
    xattr::set(path, ATTRIBUTE, &bytes)
        .map_err(|error| format!("無法寫入 Finder 標籤：{error}"))?;
    Ok(true)
}

#[cfg(not(target_os = "macos"))]
pub fn sync_native_metadata(_: &Path, _: &str, _: &str) -> Result<bool, String> {
    Ok(false)
}

#[cfg(all(test, target_os = "macos"))]
pub fn sync_native_decision(path: &Path, decision: &str) -> Result<bool, String> {
    sync_native_metadata(path, decision, "none")
}

#[cfg(target_os = "macos")]
pub fn read_native_finder_tags(path: &Path) -> Vec<String> {
    const ATTRIBUTE: &str = "com.apple.metadata:_kMDItemUserTags";
    let Ok(Some(bytes)) = xattr::get(path, ATTRIBUTE) else {
        return Vec::new();
    };
    plist::from_bytes::<Vec<String>>(&bytes).unwrap_or_default()
}

#[cfg(not(target_os = "macos"))]
pub fn read_native_finder_tags(_: &Path) -> Vec<String> {
    Vec::new()
}

struct PendingTag {
    relative: String,
    decision: String,
    color: String,
    revision: i64,
    rating: u8,
    digest: Option<String>,
}
enum SyncOutcome {
    Synced(String, i64, bool),
    Skipped,
    Failed(String, i64, String),
}

fn select_sync_batch(
    connection: &Connection,
    limit: usize,
    include_exhausted: bool,
) -> Result<Vec<PendingTag>, String> {
    let max_attempts = if include_exhausted {
        i64::MAX
    } else {
        MAX_AUTO_SYNC_ATTEMPTS
    };
    let mut statement = connection
        .prepare_cached(
            "SELECT q.relative_path,COALESCE(d.decision,q.decision),COALESCE(d.color_label,q.color_label,'none'),
             q.revision,COALESCE(d.rating,0),p.digest FROM native_sync_queue q
             LEFT JOIN decisions d USING(relative_path) LEFT JOIN portable_photos p USING(relative_path)
             WHERE attempts < ?2 AND (?3 OR NOT EXISTS(SELECT 1 FROM inherited_finder h WHERE h.relative_path=q.relative_path AND h.revision=q.revision))
             ORDER BY attempts ASC, queued_at ASC LIMIT ?1",
        )
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?;
    let rows = statement
        .query_map(
            params![limit as i64, max_attempts, include_exhausted],
            |row| {
                Ok(PendingTag {
                    relative: row.get(0)?,
                    decision: row.get(1)?,
                    color: row.get(2)?,
                    revision: row.get(3)?,
                    rating: row.get(4)?,
                    digest: row.get(5)?,
                })
            },
        )
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?;
    Ok(rows)
}

fn execute_sync_batch(root: &Path, queued: Vec<PendingTag>) -> Vec<SyncOutcome> {
    queued
        .into_iter()
        .map(|tag| {
            let result = library_photo_path(root, &tag.relative).and_then(|path| {
                if let Some(expected) = tag.digest {
                    if crate::core::paths::file_blake3_hex(&path)? != expected {
                        return Err("照片內容已改變，已停止同步".into());
                    }
                }
                #[cfg(target_os = "macos")]
                {
                    write_finder_tags(&path, &tag.decision, &tag.color, Some(tag.rating))
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = tag.rating;
                    sync_native_metadata(&path, &tag.decision, &tag.color)
                }
            });
            match result {
                Ok(true) => {
                    SyncOutcome::Synced(tag.relative, tag.revision, tag.decision != "unreviewed")
                }
                Ok(false) => SyncOutcome::Skipped,
                Err(e) => SyncOutcome::Failed(tag.relative, tag.revision, e),
            }
        })
        .collect()
}

fn apply_sync_outcomes(
    connection: &mut Connection,
    outcomes: Vec<SyncOutcome>,
) -> Result<(usize, usize), String> {
    let mut synced = 0;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("無法開始更新 Finder 標籤同步佇列：{error}"))?;
    {
        let mut delete_stmt = transaction
            .prepare_cached(
                "DELETE FROM native_sync_queue WHERE relative_path = ?1 AND revision=?2",
            )
            .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
        let mut fail_stmt = transaction
            .prepare_cached(
                "UPDATE native_sync_queue
                 SET attempts = attempts + 1, last_error = ?2
                 WHERE relative_path = ?1 AND revision=?3",
            )
            .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
        for outcome in outcomes {
            match outcome {
                SyncOutcome::Synced(relative_path, revision, reviewed) => {
                    let sql = if reviewed {
                        "INSERT OR IGNORE INTO finder_tracked SELECT photo_id FROM portable_photos WHERE relative_path=?1"
                    } else {
                        "DELETE FROM finder_tracked WHERE photo_id IN (SELECT photo_id FROM portable_photos WHERE relative_path=?1)"
                    };
                    transaction
                        .execute(sql, [&relative_path])
                        .map_err(|e| e.to_string())?;
                    delete_stmt
                        .execute(params![relative_path, revision])
                        .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
                    synced += 1;
                }
                SyncOutcome::Skipped => {}
                SyncOutcome::Failed(relative_path, revision, error) => {
                    fail_stmt
                        .execute(params![relative_path, error, revision])
                        .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
                }
            }
        }
    }
    transaction
        .commit()
        .map_err(|error| format!("無法完成更新 Finder 標籤同步佇列：{error}"))?;
    let pending = pending_native_sync_count(connection)?;
    Ok((synced, pending))
}

pub fn flush_native_sync_queue_detached(
    db: &DbState,
    root: &Path,
    limit: usize,
    include_exhausted: bool,
) -> Result<(usize, usize), String> {
    if !cfg!(target_os = "macos") {
        return Ok((0, 0));
    }
    #[cfg(target_os = "macos")]
    let _guard = lock_native_writer()?;
    let queued = db.with_manifest(root, |connection, _| {
        select_sync_batch(connection, limit, include_exhausted)
    })?;
    if queued.is_empty() {
        let pending =
            db.with_manifest(root, |connection, _| pending_native_sync_count(connection))?;
        return Ok((0, pending));
    }
    let outcomes = execute_sync_batch(root, queued);
    db.with_manifest(root, |connection, _| {
        apply_sync_outcomes(connection, outcomes)
    })
}

pub fn flush_and_spawn_native_sync(db: &DbState, root: &Path) -> Result<(usize, usize), String> {
    let (native_synced, pending_native_sync) =
        flush_native_sync_queue_detached(db, root, 32, false)?;
    if cfg!(target_os = "macos")
        && native_synced > 0
        && pending_native_sync > 0
        && NATIVE_SYNC_WORKER_ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    {
        let bg_db = db.clone();
        let bg_root = root.to_path_buf();
        if thread::Builder::new()
            .name("cadris-native-sync".into())
            .spawn(move || {
                while let Ok((synced, remaining)) =
                    flush_native_sync_queue_detached(&bg_db, &bg_root, 128, false)
                {
                    if synced == 0 || remaining == 0 {
                        break;
                    }
                }
                NATIVE_SYNC_WORKER_ACTIVE.store(false, Ordering::Release);
            })
            .is_err()
        {
            NATIVE_SYNC_WORKER_ACTIVE.store(false, Ordering::Release);
        }
    }
    Ok((native_synced, pending_native_sync))
}

#[cfg(test)]
pub fn flush_native_sync_queue(
    root: &Path,
    connection: &mut Connection,
    limit: usize,
) -> Result<(usize, usize), String> {
    if !cfg!(target_os = "macos") {
        return Ok((0, 0));
    }
    let queued = select_sync_batch(connection, limit, false)?;
    if queued.is_empty() {
        return Ok((0, pending_native_sync_count(connection)?));
    }
    let outcomes = execute_sync_batch(root, queued);
    apply_sync_outcomes(connection, outcomes)
}

pub fn pending_native_sync_count(connection: &Connection) -> Result<usize, String> {
    connection
        .query_row("SELECT COUNT(*) FROM native_sync_queue", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|count| count.max(0) as usize)
        .map_err(|error| format!("無法統計 Finder 標籤同步佇列：{error}"))
}

pub fn read_native_sync_status(connection: &Connection) -> Result<NativeSyncStatus, String> {
    let pending = pending_native_sync_count(connection)?;
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, decision, queued_at, attempts, last_error FROM native_sync_queue ORDER BY queued_at DESC LIMIT 100",
        )
        .map_err(|error| format!("無法讀取原生同步狀態：{error}"))?;
    let issues = statement
        .query_map([], |row| {
            Ok(SyncIssue {
                relative_path: row.get(0)?,
                decision: row.get(1)?,
                queued_at: row.get(2)?,
                attempts: row.get(3)?,
                last_error: row.get(4)?,
            })
        })
        .map_err(|error| format!("無法讀取原生同步狀態：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("無法讀取原生同步狀態：{error}"))?;
    let has_shortcuts = cfg!(windows)
        && connection
            .table_exists(None, "explorer_links")
            .map_err(|e| e.to_string())?
        && connection
            .query_row("SELECT EXISTS(SELECT 1 FROM explorer_links)", [], |row| {
                row.get::<_, bool>(0)
            })
            .map_err(|e| e.to_string())?;
    Ok(NativeSyncStatus {
        has_shortcuts,
        has_finder_tags:cfg!(target_os="macos") && connection.query_row("SELECT EXISTS(SELECT 1 FROM finder_tracked JOIN portable_photos USING(photo_id) JOIN library_photos USING(relative_path))",[],|r|r.get(0)).map_err(|e|e.to_string())?,
        available: cfg!(target_os = "macos"),
        pending,
        issues,
    })
}

#[test]
fn finder_delivery_preserves_user_tags_and_replaces_only_managed_stars() {
    let existing = vec![
        "Family\n3".into(),
        "Cadris: Custom".into(),
        "Cadris: ★\n0".into(),
        "Cadris: Reject\n6".into(),
    ];
    let tags = merged_tags(existing, "keep", "blue", Some(4));
    assert_eq!(
        tags,
        [
            "Family\n3",
            "Cadris: Custom",
            "Cadris: Keep\n2",
            "Cadris: Blue\n4",
            "Cadris: ★★★★"
        ]
    );
    let tags = merged_tags(tags, "reject", "none", None);
    assert!(tags.contains(&"Cadris: ★★★★".to_owned()));
    assert_eq!(
        merged_tags(tags, "reject", "none", Some(0)),
        ["Family\n3", "Cadris: Custom", "Cadris: Reject\n6"]
    );
}

#[test]
fn stale_finder_completion_preserves_new_queue_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let mut db = crate::core::db::open_manifest(tmp.path()).unwrap();
    db.execute_batch(
        "INSERT INTO native_sync_queue(relative_path,decision,queued_at) VALUES('a.jpg','keep',1)",
    )
    .unwrap();
    let old = select_sync_batch(&db, 1, false).unwrap().pop().unwrap();
    db.execute_batch("UPDATE native_sync_queue SET decision='reject', queued_at=1")
        .unwrap();
    let (_, left) = apply_sync_outcomes(
        &mut db,
        vec![
            SyncOutcome::Failed(old.relative.clone(), old.revision, "old".into()),
            SyncOutcome::Synced(old.relative, old.revision, true),
        ],
    )
    .unwrap();
    assert_eq!(left, 1);
    assert_eq!(
        select_sync_batch(&db, 1, false).unwrap()[0].decision,
        "reject"
    );
}

#[test]
fn reopening_preserves_native_work_until_explicit_retry_or_new_decision() {
    let tmp = tempfile::tempdir().unwrap();
    let db = crate::core::db::open_manifest(tmp.path()).unwrap();
    db.execute_batch(
        "INSERT INTO native_sync_queue(relative_path,decision,queued_at) VALUES('a.jpg','keep',1)",
    )
    .unwrap();
    drop(db);
    let db = crate::core::db::open_manifest(tmp.path()).unwrap();
    assert!(select_sync_batch(&db, 1, false).unwrap().is_empty());
    assert_eq!(select_sync_batch(&db, 1, true).unwrap().len(), 1);
    db.execute_batch("UPDATE native_sync_queue SET decision='reject' WHERE relative_path='a.jpg'")
        .unwrap();
    assert_eq!(
        select_sync_batch(&db, 1, false).unwrap()[0].decision,
        "reject"
    );
}
