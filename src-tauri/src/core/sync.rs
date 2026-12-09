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

#[cfg(target_os = "macos")]
pub fn sync_native_metadata(
    path: &Path,
    decision: &str,
    color_label: &str,
) -> Result<bool, String> {
    const ATTRIBUTE: &str = "com.apple.metadata:_kMDItemUserTags";
    let existing = match xattr::get(path, ATTRIBUTE)
        .map_err(|error| format!("無法讀取 Finder 標籤：{error}"))?
    {
        Some(bytes) => plist::from_bytes::<Vec<String>>(&bytes).map_err(|error| {
            format!("既有的 Finder 標籤格式無法解析，為避免覆蓋已中止寫入：{error}")
        })?,
        None => Vec::new(),
    };
    let mut tags: Vec<String> = existing
        .into_iter()
        .filter(|tag| {
            let name = tag.split('\n').next().unwrap_or(tag);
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

enum SyncOutcome {
    Synced(String),
    Skipped,
    Failed(String, String),
}

fn select_sync_batch(
    connection: &Connection,
    limit: usize,
    include_exhausted: bool,
) -> Result<Vec<(String, String, String)>, String> {
    let max_attempts = if include_exhausted {
        i64::MAX
    } else {
        MAX_AUTO_SYNC_ATTEMPTS
    };
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, decision, color_label FROM native_sync_queue
             WHERE attempts < ?2
             ORDER BY attempts ASC, queued_at ASC LIMIT ?1",
        )
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?;
    let rows = statement
        .query_map(params![limit as i64, max_attempts], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?
                    .unwrap_or_else(|| "none".into()),
            ))
        })
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?;
    Ok(rows)
}

fn execute_sync_batch(root: &Path, queued: Vec<(String, String, String)>) -> Vec<SyncOutcome> {
    queued
        .into_iter()
        .map(|(relative_path, decision, color_label)| {
            match library_photo_path(root, &relative_path)
                .and_then(|path| sync_native_metadata(&path, &decision, &color_label))
            {
                Ok(true) => SyncOutcome::Synced(relative_path),
                Ok(false) => SyncOutcome::Skipped,
                Err(error) => SyncOutcome::Failed(relative_path, error),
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
            .prepare_cached("DELETE FROM native_sync_queue WHERE relative_path = ?1")
            .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
        let mut fail_stmt = transaction
            .prepare_cached(
                "UPDATE native_sync_queue
                 SET attempts = attempts + 1, last_error = ?2
                 WHERE relative_path = ?1",
            )
            .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
        for outcome in outcomes {
            match outcome {
                SyncOutcome::Synced(relative_path) => {
                    delete_stmt
                        .execute([&relative_path])
                        .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
                    synced += 1;
                }
                SyncOutcome::Skipped => {}
                SyncOutcome::Failed(relative_path, error) => {
                    fail_stmt
                        .execute(params![relative_path, error])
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
    Ok(NativeSyncStatus {
        available: cfg!(target_os = "macos"),
        pending,
        issues,
    })
}
