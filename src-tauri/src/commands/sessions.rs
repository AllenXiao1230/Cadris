use crate::{
    commands::run_blocking,
    core::{
        db::{
            current_color_label, current_decision_with_updated_at, history_batch_id,
            record_decision_history, DbState,
        },
        paths::library_photo_path,
        sync::flush_native_sync_queue_detached,
    },
    models::{
        DecisionMigrationConflict, ReviewSession, ReviewSnapshot, SnapshotMergeResult,
        SnapshotState,
    },
};
use rusqlite::{params, Connection};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::State;

const SESSION_SELECT:&str="SELECT r.id,r.started_at,r.updated_at,r.paused_at,
    CASE WHEN p.photo_id IS NULL THEN r.active_path ELSE f.relative_path END,
    r.active_filter,r.reviewed_count,r.total_count,l.library_id,l.revision,p.photo_id,p.device,p.state_json
    FROM review_sessions r CROSS JOIN portable_library l
    LEFT JOIN portable_resume p ON p.session_id=r.id
    LEFT JOIN portable_photos f ON f.photo_id=p.photo_id";

fn session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReviewSession> {
    let json: Option<String> = row.get(12)?;
    Ok(ReviewSession {
        id: row.get(0)?,
        started_at: row.get(1)?,
        updated_at: row.get(2)?,
        paused_at: row.get(3)?,
        active_path: row.get(4)?,
        active_filter: row.get(5)?,
        reviewed_count: row.get::<_, i64>(6)?.max(0) as usize,
        total_count: row.get::<_, i64>(7)?.max(0) as usize,
        library_id: row.get(8)?,
        revision: row.get(9)?,
        photo_id: row.get(10)?,
        device: row.get(11)?,
        workspace: json.as_deref().and_then(|v| serde_json::from_str(v).ok()),
    })
}
fn read_latest_session(connection: &Connection) -> Result<Option<ReviewSession>, String> {
    use rusqlite::OptionalExtension;
    connection
        .query_row(
            &format!("{SESSION_SELECT} ORDER BY r.updated_at DESC,r.rowid DESC LIMIT 1"),
            [],
            session_row,
        )
        .optional()
        .map_err(|e| format!("無法讀取工作階段：{e}"))
}
pub(crate) fn read_session_by_id(
    connection: &Connection,
    id: &str,
) -> Result<Option<ReviewSession>, String> {
    use rusqlite::OptionalExtension;
    connection
        .query_row(
            &format!("{SESSION_SELECT} WHERE r.id=?1"),
            [id],
            session_row,
        )
        .optional()
        .map_err(|e| format!("無法讀取工作階段：{e}"))
}

#[tauri::command]
pub async fn resume_review_session(
    db: State<'_, DbState>,
    root: String,
) -> Result<Option<ReviewSession>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || resume_review_session_impl(&db, Path::new(&root))).await
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_review_session_impl(
    db: &DbState,
    root: &Path,
    id: Option<String>,
    active_path: Option<String>,
    active_filter: Option<String>,
    reviewed_count: usize,
    total_count: usize,
    paused: bool,
    workspace: Option<serde_json::Value>,
    device: Option<String>,
) -> Result<ReviewSession, String> {
    db.with_manifest(root, |connection, _| {
        let id = id.unwrap_or_else(history_batch_id);
        let tx = connection.transaction().map_err(|e| e.to_string())?;
        let sanitized_filter = active_filter.filter(|value| {
            matches!(value.as_str(), "all" | "unreviewed" | "keep" | "reject")
        });
        tx.execute(
                "INSERT INTO review_sessions(id, started_at, updated_at, paused_at, active_path, active_filter, reviewed_count, total_count)
                 VALUES (?1, unixepoch(), unixepoch(), CASE WHEN ?6 THEN unixepoch() ELSE NULL END, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET updated_at = unixepoch(), paused_at = CASE WHEN ?6 THEN unixepoch() ELSE NULL END,
                     active_path = excluded.active_path,
                     active_filter = COALESCE(excluded.active_filter, review_sessions.active_filter),
                     reviewed_count = excluded.reviewed_count,
                     total_count = excluded.total_count",
                params![id, active_path, sanitized_filter, reviewed_count as i64, total_count as i64, paused],
            )
            .map_err(|error| format!("無法更新工作階段：{error}"))?;
        if let Some(workspace) = workspace {
            let state = workspace.to_string();
            if !workspace.is_object() || state.len() > 512 * 1024 {
                return Err("審片畫面設定無效或過大".into());
            }
            let name = device.as_deref().map(str::trim)
                .filter(|s| !s.is_empty() && s.chars().count() <= 32 && !s.chars().any(char::is_control))
                .unwrap_or(std::env::consts::OS);
            tx.execute(
                "INSERT INTO portable_resume(session_id,photo_id,state_json,device)
                 VALUES(?1,(SELECT photo_id FROM portable_photos WHERE relative_path=?2),?3,?4)
                 ON CONFLICT(session_id) DO UPDATE SET photo_id=excluded.photo_id,
                 state_json=excluded.state_json, device=excluded.device",
                params![id, active_path, state, name],
            ).map_err(|e| e.to_string())?;
        } else {
            tx.execute("DELETE FROM portable_resume WHERE session_id=?1", [&id])
                .map_err(|e| e.to_string())?;
        }
        let result = read_session_by_id(&tx, &id)?.ok_or("無法讀取工作階段")?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    })
}

pub(crate) fn resume_review_session_impl(
    db: &DbState,
    root: &Path,
) -> Result<Option<ReviewSession>, String> {
    db.with_manifest(root, |connection, _| read_latest_session(connection))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn update_review_session(
    db: State<'_, DbState>,
    root: String,
    id: Option<String>,
    active_path: Option<String>,
    active_filter: Option<String>,
    reviewed_count: usize,
    total_count: usize,
    paused: bool,
    workspace: Option<serde_json::Value>,
    device: Option<String>,
) -> Result<ReviewSession, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        update_review_session_impl(
            &db,
            Path::new(&root),
            id,
            active_path,
            active_filter,
            reviewed_count,
            total_count,
            paused,
            workspace,
            device,
        )
    })
    .await
}

#[tauri::command]
pub async fn create_review_snapshot(
    db: State<'_, DbState>,
    root: String,
    label: String,
) -> Result<String, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root_path = PathBuf::from(root);
        let decisions = db.with_manifest(&root_path, |connection, _| {
            let mut statement = connection
                .prepare_cached(
                    "SELECT relative_path, decision, rating, updated_at FROM decisions ORDER BY relative_path",
                )
                .map_err(|error| format!("無法讀取決定：{error}"))?;
            let decisions = statement
                .query_map([], |row| {
                    Ok(serde_json::json!({
                        "relativePath": row.get::<_, String>(0)?,
                        "decision": row.get::<_, String>(1)?,
                        "rating": row.get::<_, u8>(2)?,
                        "updatedAt": row.get::<_, i64>(3)?
                    }))
                })
                .map_err(|error| format!("無法讀取決定：{error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("無法讀取決定：{error}"))?;
            Ok(decisions)
        })?;
        let id = format!("snapshot-{}", history_batch_id());
        let state = serde_json::json!({
            "schema": 1,
            "createdAt": SystemTime::now().duration_since(UNIX_EPOCH).map(|value| value.as_secs()).unwrap_or(0),
            "decisions": decisions
        });
        let content =
            serde_json::to_string_pretty(&state).map_err(|error| error.to_string())?;
        let canonical_root =
            fs::canonicalize(&root_path).map_err(|_| "找不到目前圖庫資料夾".to_string())?;
        let state_dir = root_path.join(".cadris");
        if let Ok(meta) = fs::symlink_metadata(&state_dir) {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err("拒絕使用符號連結或無效的 .cadris 目錄".into());
            }
        }
        let directory = state_dir.join("snapshots");
        if let Ok(meta) = fs::symlink_metadata(&directory) {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err("拒絕使用符號連結或無效的快照目錄".into());
            }
        }
        fs::create_dir_all(&directory)
            .map_err(|error| format!("無法建立快照資料夾：{error}"))?;
        let canonical_dir =
            fs::canonicalize(&directory).map_err(|_| "無法驗證快照目錄位置".to_string())?;
        if !canonical_dir.starts_with(&canonical_root) {
            return Err("拒絕存取圖庫外部的快照目錄".into());
        }
        let file_path = canonical_dir.join(format!("{id}.json"));
        fs::write(&file_path, &content).map_err(|error| format!("無法寫入快照：{error}"))?;
        if let Err(error) = db.with_manifest(&root_path, |connection, _| {
            connection
                .execute(
                    "INSERT INTO review_snapshots(id, label, created_at, state_json) VALUES (?1, ?2, unixepoch(), ?3)",
                    params![id, label, content],
                )
                .map_err(|error| format!("無法記錄快照：{error}"))?;
            Ok(())
        }) {
            let _ = fs::remove_file(&file_path);
            return Err(error);
        }
        Ok(id)
    })
    .await
}

#[tauri::command]
pub async fn review_snapshots(
    db: State<'_, DbState>,
    root: String,
) -> Result<Vec<ReviewSnapshot>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        db.with_manifest(Path::new(&root), |connection, _| {
            let mut statement = connection
                .prepare_cached(
                    "SELECT id, label, created_at FROM review_snapshots ORDER BY created_at DESC LIMIT 30",
                )
                .map_err(|error| format!("無法讀取決定快照：{error}"))?;
            let snapshots = statement
                .query_map([], |row| {
                    Ok(ReviewSnapshot {
                        id: row.get(0)?,
                        label: row.get(1)?,
                        created_at: row.get(2)?,
                    })
                })
                .map_err(|error| format!("無法讀取決定快照：{error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("無法讀取決定快照：{error}"))?;
            Ok(snapshots)
        })
    })
    .await
}

pub(crate) fn merge_review_snapshot_impl(
    db: &DbState,
    root_path: &Path,
    id: &str,
) -> Result<SnapshotMergeResult, String> {
    let result = db.with_manifest(root_path, |connection, _| {
        let (state_json, stored_created_at): (String, i64) = connection
            .query_row(
                "SELECT state_json, created_at FROM review_snapshots WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|error| format!("找不到決定快照：{error}"))?;
        let snapshot: SnapshotState = serde_json::from_str(&state_json)
            .map_err(|error| format!("決定快照格式無效：{error}"))?;
        let snapshot_created_at = snapshot.created_at.max(stored_created_at);
        let transaction = connection
            .transaction()
            .map_err(|error| format!("無法開始合併快照：{error}"))?;
        let batch_id = history_batch_id();
        let mut restored = 0;
        let mut skipped_newer = 0;
        for entry in snapshot.decisions {
            if !matches!(entry.decision.as_str(), "unreviewed" | "keep" | "reject")
                || entry.rating > 5
            {
                continue;
            }
            if library_photo_path(root_path, &entry.relative_path).is_err() {
                continue;
            }
            let current = current_decision_with_updated_at(&transaction, &entry.relative_path)?;
            let (previous_decision, previous_rating) = current
                .as_ref()
                .map(|(decision, rating, _)| (decision.clone(), *rating))
                .unwrap_or_else(|| ("unreviewed".into(), 0));
            if previous_decision == entry.decision && previous_rating == entry.rating {
                continue;
            }
            // A snapshot is a recovery point, never authority over a decision made since it was created.
            if current.is_some_and(|(_, _, updated_at)| updated_at >= snapshot_created_at) {
                skipped_newer += 1;
                continue;
            }
            transaction
                .execute(
                    "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES (?1, ?2, ?3, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, rating = excluded.rating, updated_at = unixepoch()",
                    params![&entry.relative_path, &entry.decision, entry.rating],
                )
                .map_err(|error| format!("無法合併決定快照：{error}"))?;
            if cfg!(target_os = "macos") {
                let color_label = current_color_label(&transaction, &entry.relative_path)?;
                transaction
                    .execute(
                        "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                         VALUES (?1, ?2, ?3, unixepoch(), 0, NULL)
                         ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, color_label = excluded.color_label, queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                        params![&entry.relative_path, &entry.decision, color_label],
                    )
                    .map_err(|error| format!("無法排入 Finder 標籤同步：{error}"))?;
            }
            record_decision_history(
                &transaction,
                &batch_id,
                &entry.relative_path,
                &previous_decision,
                &entry.decision,
                previous_rating,
                entry.rating,
            )?;
            restored += 1;
        }
        transaction
            .commit()
            .map_err(|error| format!("無法完成快照合併：{error}"))?;
        Ok(SnapshotMergeResult {
            restored,
            skipped_newer,
        })
    })?;
    let _ = flush_native_sync_queue_detached(db, root_path, 128, false);
    Ok(result)
}

#[tauri::command]
pub async fn merge_review_snapshot(
    db: State<'_, DbState>,
    root: String,
    id: String,
) -> Result<SnapshotMergeResult, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || merge_review_snapshot_impl(&db, Path::new(&root), &id)).await
}

#[tauri::command]
pub async fn decision_migration_conflicts(
    db: State<'_, DbState>,
    root: String,
) -> Result<Vec<DecisionMigrationConflict>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        db.with_manifest(Path::new(&root), |connection, _| {
            let mut statement = connection
                .prepare_cached(
                    "SELECT old_path, fingerprint, decision, rating, candidate_paths_json
                     FROM decision_migration_conflicts ORDER BY detected_at DESC, old_path",
                )
                .map_err(|error| format!("無法讀取待處理的路徑變更：{error}"))?;
            let conflicts = statement
                .query_map([], |row| {
                    let candidates: String = row.get(4)?;
                    Ok(DecisionMigrationConflict {
                        old_path: row.get(0)?,
                        fingerprint: row.get(1)?,
                        decision: row.get(2)?,
                        rating: row.get(3)?,
                        candidate_paths: serde_json::from_str(&candidates).unwrap_or_default(),
                    })
                })
                .map_err(|error| format!("無法讀取待處理的路徑變更：{error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("無法讀取待處理的路徑變更：{error}"))?;
            Ok(conflicts)
        })
    })
    .await
}

pub(crate) fn resolve_decision_migration_impl(
    db: &DbState,
    root_path: &Path,
    old_path: &str,
    action: &str,
    target_path: Option<String>,
) -> Result<(), String> {
    if !matches!(action, "keep" | "ignore" | "apply") {
        return Err("無效的路徑變更處理方式".into());
    }
    db.with_manifest(root_path, |connection, _| {
        let conflict = connection
            .query_row(
                "SELECT fingerprint, candidate_paths_json FROM decision_migration_conflicts WHERE old_path = ?1",
                [old_path],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .map_err(|_| "找不到這項待處理的路徑變更；請重新整理圖庫。".to_string())?;
        let candidates = serde_json::from_str::<Vec<String>>(&conflict.1)
            .map_err(|_| "這項路徑變更的候選資料無法讀取；請重新整理圖庫。".to_string())?;
        let transaction = connection
            .transaction()
            .map_err(|error| format!("無法開始處理路徑變更：{error}"))?;
        if action == "apply" {
            let target_path = target_path.ok_or_else(|| "請選擇要套用決定的照片。".to_string())?;
            if !candidates.contains(&target_path)
                || !library_photo_path(root_path, &target_path)?.is_file()
            {
                return Err("選取的照片已不在圖庫中；請重新整理圖庫。".into());
            }
            let moved = transaction
                .execute(
                    "UPDATE decisions SET relative_path = ?1, updated_at = unixepoch()
                     WHERE relative_path = ?2
                       AND NOT EXISTS (SELECT 1 FROM decisions WHERE relative_path = ?1)",
                    params![target_path, old_path],
                )
                .map_err(|error| format!("無法套用既有決定：{error}"))?;
            if moved == 0 {
                return Err("目標照片已有決定，為避免覆寫，Cadris 未做任何變更。".into());
            }
            crate::core::portable::move_identity(&transaction,old_path,&target_path)?;
            if cfg!(target_os = "macos") {
                let (applied_decision, applied_color): (String, String) = transaction
                    .query_row(
                        "SELECT decision, color_label FROM decisions WHERE relative_path = ?1",
                        [&target_path],
                        |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, Option<String>>(1)?
                                    .unwrap_or_else(|| "none".into()),
                            ))
                        },
                    )
                    .unwrap_or_else(|_| ("unreviewed".into(), "none".into()));
                transaction
                    .execute(
                        "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                         VALUES (?1, ?2, ?3, unixepoch(), 0, NULL)
                         ON CONFLICT(relative_path) DO UPDATE SET
                            decision = excluded.decision, color_label = excluded.color_label,
                            queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                        params![target_path, applied_decision, applied_color],
                    )
                    .map_err(|error| format!("無法排入 Finder 標籤同步：{error}"))?;
            }
            transaction
                .execute(
                    "DELETE FROM native_sync_queue WHERE relative_path = ?1",
                    [old_path],
                )
                .map_err(|error| format!("無法清理舊路徑同步項目：{error}"))?;
        } else if action == "ignore" {
            transaction
                .execute("DELETE FROM decisions WHERE relative_path = ?1", [old_path])
                .map_err(|error| format!("無法清除遺留決定：{error}"))?;
            transaction
                .execute(
                    "DELETE FROM native_sync_queue WHERE relative_path = ?1",
                    [old_path],
                )
                .map_err(|error| format!("無法清除遺留同步項目：{error}"))?;
        }
        transaction
            .execute(
                "INSERT INTO decision_migration_resolutions(old_path, fingerprint, action, resolved_at)
                 VALUES (?1, ?2, ?3, unixepoch())
                 ON CONFLICT(old_path, fingerprint) DO UPDATE SET action = excluded.action, resolved_at = excluded.resolved_at",
                params![old_path, conflict.0, action],
            )
            .map_err(|error| format!("無法記錄路徑變更處理方式：{error}"))?;
        transaction
            .execute(
                "DELETE FROM decision_migration_conflicts WHERE old_path = ?1",
                [old_path],
            )
            .map_err(|error| format!("無法完成路徑變更處理：{error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("無法完成路徑變更處理：{error}"))
    })?;
    if action == "apply" {
        let _ = flush_native_sync_queue_detached(db, root_path, 32, false);
    }
    Ok(())
}

#[tauri::command]
pub async fn resolve_decision_migration(
    db: State<'_, DbState>,
    root: String,
    old_path: String,
    action: String,
    target_path: Option<String>,
) -> Result<(), String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        resolve_decision_migration_impl(&db, Path::new(&root), &old_path, &action, target_path)
    })
    .await
}
