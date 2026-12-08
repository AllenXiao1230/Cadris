use crate::{
    core::paths::library_photo_path,
    models::{NativeSyncStatus, SyncIssue},
};
use rusqlite::{params, Connection};
use std::path::Path;

#[cfg(target_os = "macos")]
pub fn sync_native_decision(path: &Path, decision: &str) -> Result<bool, String> {
    const ATTRIBUTE: &str = "com.apple.metadata:_kMDItemUserTags";
    let existing = xattr::get(path, ATTRIBUTE)
        .map_err(|error| format!("無法讀取 Finder 標籤：{error}"))?
        .and_then(|bytes| plist::from_bytes::<Vec<String>>(&bytes).ok())
        .unwrap_or_default();
    let mut tags: Vec<String> = existing
        .into_iter()
        .filter(|tag| {
            let name = tag.split('\n').next().unwrap_or(tag);
            name != "Cadris: Keep" && name != "Cadris: Reject"
        })
        .collect();
    match decision {
        "keep" => tags.push("Cadris: Keep\n2".into()),
        "reject" => tags.push("Cadris: Reject\n6".into()),
        _ => {}
    }
    let mut bytes = Vec::new();
    plist::to_writer_binary(&mut bytes, &tags)
        .map_err(|error| format!("無法編碼 Finder 標籤：{error}"))?;
    xattr::set(path, ATTRIBUTE, &bytes)
        .map_err(|error| format!("無法寫入 Finder 標籤：{error}"))?;
    Ok(true)
}

#[cfg(not(target_os = "macos"))]
pub fn sync_native_decision(_: &Path, _: &str) -> Result<bool, String> {
    Ok(false)
}

pub fn flush_native_sync_queue(
    root: &Path,
    connection: &Connection,
    limit: usize,
) -> Result<(usize, usize), String> {
    if !cfg!(target_os = "macos") {
        return Ok((0, 0));
    }
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, decision FROM native_sync_queue ORDER BY queued_at LIMIT ?1",
        )
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?;
    let queued = statement
        .query_map([limit as i64], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("無法讀取 Finder 標籤同步佇列：{error}"))?;
    let mut synced = 0;
    for (relative_path, decision) in queued {
        match library_photo_path(root, &relative_path)
            .and_then(|path| sync_native_decision(&path, &decision))
        {
            Ok(true) => {
                connection
                    .execute(
                        "DELETE FROM native_sync_queue WHERE relative_path = ?1",
                        [&relative_path],
                    )
                    .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
                synced += 1;
            }
            Ok(false) => {}
            Err(error) => {
                connection
                    .execute(
                        "UPDATE native_sync_queue SET attempts = attempts + 1, last_error = ?2 WHERE relative_path = ?1",
                        params![relative_path, error],
                    )
                    .map_err(|error| format!("無法更新 Finder 標籤同步佇列：{error}"))?;
            }
        }
    }
    let pending = pending_native_sync_count(connection)?;
    Ok((synced, pending))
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
