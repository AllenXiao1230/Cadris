use crate::{
    commands::run_blocking,
    core::{
        db::{
            current_color_label, current_decision, history_batch_id, record_decision_history,
            DbState,
        },
        paths::{library_photo_path, unique_library_paths},
        sync::{flush_and_spawn_native_sync, flush_native_sync_queue_detached},
    },
    models::{BatchDecisionSaveResult, BurstBestFrame, DecisionHistoryEntry},
};
use rusqlite::params;
use std::path::{Path, PathBuf};
use tauri::State;

pub(crate) fn save_decisions_batch_impl(
    db: &DbState,
    root: &Path,
    relative_paths: Vec<String>,
    decision: &str,
) -> Result<BatchDecisionSaveResult, String> {
    if !matches!(decision, "unreviewed" | "keep" | "reject") {
        return Err("無效的旗標狀態".into());
    }
    let relative_paths = unique_library_paths(root, relative_paths)?;
    if relative_paths.is_empty() {
        return Ok(BatchDecisionSaveResult {
            native_synced: 0,
            pending_native_sync: 0,
        });
    }
    db.with_manifest(root, |connection, _| {
        let transaction = connection
            .transaction()
            .map_err(|error| format!("無法開始批次儲存旗標：{error}"))?;
        let batch_id = history_batch_id();
        {
            let mut upsert_decision = transaction
                .prepare_cached(
                    "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES (?1, ?2, 0, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, updated_at = unixepoch()",
                )
                .map_err(|error| format!("無法準備旗標寫入：{error}"))?;
            let mut enqueue_sync = transaction
                .prepare_cached(
                    "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                     VALUES (?1, ?2, ?3, unixepoch(), 0, NULL)
                     ON CONFLICT(relative_path) DO UPDATE SET
                        decision = excluded.decision, color_label = excluded.color_label,
                        queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                )
                .map_err(|error| format!("無法準備 Finder 標籤同步：{error}"))?;

            for relative_path in &relative_paths {
                let (previous_decision, previous_rating) =
                    current_decision(&transaction, relative_path)?;
                let color_label = current_color_label(&transaction, relative_path)?;
                upsert_decision
                    .execute(params![relative_path, decision])
                    .map_err(|error| format!("無法儲存旗標：{error}"))?;
                record_decision_history(
                    &transaction,
                    &batch_id,
                    relative_path,
                    &previous_decision,
                    decision,
                    previous_rating,
                    previous_rating,
                )?;
                if cfg!(target_os = "macos") {
                    enqueue_sync
                        .execute(params![relative_path, decision, color_label])
                        .map_err(|error| format!("無法排入 Finder 標籤同步：{error}"))?;
                }
            }
        }
        transaction
            .commit()
            .map_err(|error| format!("無法完成批次儲存旗標：{error}"))?;
        Ok(())
    })?;

    let (native_synced, pending_native_sync) = flush_and_spawn_native_sync(db, root)?;

    Ok(BatchDecisionSaveResult {
        native_synced,
        pending_native_sync,
    })
}

#[tauri::command]
pub async fn save_decisions_batch(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Vec<String>,
    decision: String,
) -> Result<BatchDecisionSaveResult, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        save_decisions_batch_impl(&db, Path::new(&root), relative_paths, &decision)
    })
    .await
}

pub(crate) fn save_ratings_batch_impl(
    db: &DbState,
    root: &Path,
    relative_paths: Vec<String>,
    rating: u8,
) -> Result<(), String> {
    if rating > 5 {
        return Err("星等必須介於 0 到 5".into());
    }
    let relative_paths = unique_library_paths(root, relative_paths)?;
    db.with_manifest(root, |connection, _| {
        let transaction = connection
            .transaction()
            .map_err(|error| format!("無法開始批次儲存星等：{error}"))?;
        let batch_id = history_batch_id();
        {
            let mut upsert_rating = transaction
                .prepare_cached(
                    "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES (?1, 'unreviewed', ?2, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET rating = excluded.rating, updated_at = unixepoch()",
                )
                .map_err(|error| format!("無法準備星等寫入：{error}"))?;
            for relative_path in &relative_paths {
                let (previous_decision, previous_rating) =
                    current_decision(&transaction, relative_path)?;
                upsert_rating
                    .execute(params![relative_path, rating])
                    .map_err(|error| format!("無法儲存星等：{error}"))?;
                record_decision_history(
                    &transaction,
                    &batch_id,
                    relative_path,
                    &previous_decision,
                    &previous_decision,
                    previous_rating,
                    rating,
                )?;
            }
        }
        transaction
            .commit()
            .map_err(|error| format!("無法完成批次儲存星等：{error}"))
    })
}

#[tauri::command]
pub async fn save_ratings_batch(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Vec<String>,
    rating: u8,
) -> Result<(), String> {
    let db = db.inner().clone();
    run_blocking(move || save_ratings_batch_impl(&db, Path::new(&root), relative_paths, rating))
        .await
}

pub(crate) fn save_color_labels_batch_impl(
    db: &DbState,
    root: &Path,
    relative_paths: Vec<String>,
    color_label: &str,
) -> Result<(), String> {
    if !matches!(color_label, "none" | "red" | "yellow" | "blue" | "purple") {
        return Err("無效的色彩標籤".into());
    }
    let relative_paths = unique_library_paths(root, relative_paths)?;
    if relative_paths.is_empty() {
        return Ok(());
    }
    db.with_manifest(root, |connection, _| {
        let transaction = connection
            .transaction()
            .map_err(|error| format!("無法開始批次儲存色彩標籤：{error}"))?;
        {
            let mut stmt = transaction
                .prepare_cached(
                    "INSERT INTO decisions(relative_path, decision, rating, color_label, note, updated_at)
                     VALUES (?1, 'unreviewed', 0, ?2, '', unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET color_label = excluded.color_label, updated_at = unixepoch()",
                )
                .map_err(|error| format!("無法準備色彩標籤寫入：{error}"))?;
            let mut enqueue_sync = transaction
                .prepare_cached(
                    "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                     VALUES (?1, ?2, ?3, unixepoch(), 0, NULL)
                     ON CONFLICT(relative_path) DO UPDATE SET
                        decision = excluded.decision, color_label = excluded.color_label,
                        queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                )
                .map_err(|error| format!("無法準備 Finder 標籤同步：{error}"))?;
            for relative_path in &relative_paths {
                let (decision, _) = current_decision(&transaction, relative_path)?;
                stmt.execute(params![relative_path, color_label])
                    .map_err(|error| format!("無法儲存色彩標籤：{error}"))?;
                if cfg!(target_os = "macos") {
                    enqueue_sync
                        .execute(params![relative_path, decision, color_label])
                        .map_err(|error| format!("無法排入 Finder 標籤同步：{error}"))?;
                }
            }
        }
        transaction
            .commit()
            .map_err(|error| format!("無法完成批次儲存色彩標籤：{error}"))
    })?;

    let _ = flush_and_spawn_native_sync(db, root)?;
    Ok(())
}

#[tauri::command]
pub async fn save_color_labels_batch(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Vec<String>,
    color_label: String,
) -> Result<(), String> {
    let db = db.inner().clone();
    run_blocking(move || {
        save_color_labels_batch_impl(&db, Path::new(&root), relative_paths, &color_label)
    })
    .await
}

pub(crate) fn save_photo_note_impl(
    db: &DbState,
    root: &Path,
    relative_path: &str,
    note: &str,
) -> Result<(), String> {
    const MAX_NOTE_CHARS: usize = 8_192;
    let _ = library_photo_path(root, relative_path)?;
    let trimmed: String = note.trim().chars().take(MAX_NOTE_CHARS).collect();
    db.with_manifest(root, |connection, _| {
        connection
            .execute(
                "INSERT INTO decisions(relative_path, decision, rating, color_label, note, updated_at)
                 VALUES (?1, 'unreviewed', 0, 'none', ?2, unixepoch())
                 ON CONFLICT(relative_path) DO UPDATE SET note = excluded.note, updated_at = unixepoch()",
                params![relative_path, trimmed],
            )
            .map_err(|error| format!("無法儲存單張備註：{error}"))?;
        Ok(())
    })
}

#[tauri::command]
pub async fn save_photo_note(
    db: State<'_, DbState>,
    root: String,
    relative_path: String,
    note: String,
) -> Result<(), String> {
    let db = db.inner().clone();
    run_blocking(move || save_photo_note_impl(&db, Path::new(&root), &relative_path, &note)).await
}

#[tauri::command]
pub async fn decision_history(
    db: State<'_, DbState>,
    root: String,
    relative_path: String,
) -> Result<Vec<DecisionHistoryEntry>, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root = PathBuf::from(root);
        library_photo_path(&root, &relative_path)?;
        db.with_manifest(&root, |connection, _| {
            let mut statement = connection
                .prepare_cached(
                    "SELECT id, batch_id, relative_path, previous_decision, next_decision, previous_rating, next_rating, changed_at
                     FROM decision_history WHERE relative_path = ?1 ORDER BY id DESC LIMIT 30",
                )
                .map_err(|error| format!("無法讀取決定歷程：{error}"))?;
            let history = statement
                .query_map([relative_path], |row| {
                    Ok(DecisionHistoryEntry {
                        id: row.get(0)?,
                        batch_id: row.get(1)?,
                        relative_path: row.get(2)?,
                        previous_decision: row.get(3)?,
                        next_decision: row.get(4)?,
                        previous_rating: row.get(5)?,
                        next_rating: row.get(6)?,
                        changed_at: row.get(7)?,
                    })
                })
                .map_err(|error| format!("無法讀取決定歷程：{error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("無法讀取決定歷程：{error}"))?;
            Ok(history)
        })
    })
    .await
}

#[tauri::command]
pub async fn restore_history_entry(
    db: State<'_, DbState>,
    root: String,
    id: i64,
) -> Result<(), String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root = PathBuf::from(root);
        db.with_manifest(&root, |connection, _| {
            let entry = connection
                .query_row(
                    "SELECT relative_path, previous_decision, previous_rating FROM decision_history WHERE id = ?1",
                    [id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, u8>(2)?)),
                )
                .map_err(|error| format!("找不到可還原的決定歷程：{error}"))?;
            library_photo_path(&root, &entry.0)?;
            let transaction = connection
                .transaction()
                .map_err(|error| format!("無法開始還原：{error}"))?;
            let (previous_decision, previous_rating) = current_decision(&transaction, &entry.0)?;
            transaction
                .execute(
                    "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES (?1, ?2, ?3, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, rating = excluded.rating, updated_at = unixepoch()",
                    params![entry.0, entry.1, entry.2],
                )
                .map_err(|error| format!("無法還原決定：{error}"))?;
            if cfg!(target_os = "macos") {
                let color_label = current_color_label(&transaction, &entry.0)?;
                transaction
                    .execute(
                        "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                         VALUES (?1, ?2, ?3, unixepoch(), 0, NULL)
                         ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, color_label = excluded.color_label, queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                        params![entry.0, entry.1, color_label],
                    )
                    .map_err(|error| format!("無法排入 Finder 標籤同步：{error}"))?;
            }
            record_decision_history(
                &transaction,
                &history_batch_id(),
                &entry.0,
                &previous_decision,
                &entry.1,
                previous_rating,
                entry.2,
            )?;
            transaction
                .commit()
                .map_err(|error| format!("無法完成還原：{error}"))?;
            Ok(())
        })?;
        let _ = flush_native_sync_queue_detached(&db, &root, 32, false);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn burst_best_frames(
    db: State<'_, DbState>,
    root: String,
) -> Result<Vec<BurstBestFrame>, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        db.with_manifest(Path::new(&root), |connection, _| {
            let mut statement = connection
                .prepare_cached("SELECT burst_id, relative_path FROM burst_best_frames")
                .map_err(|error| format!("無法讀取連拍最佳照片：{error}"))?;
            let frames = statement
                .query_map([], |row| {
                    Ok(BurstBestFrame {
                        burst_id: row.get(0)?,
                        relative_path: row.get(1)?,
                    })
                })
                .map_err(|error| format!("無法讀取連拍最佳照片：{error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("無法讀取連拍最佳照片：{error}"))?;
            Ok(frames)
        })
    })
    .await
}

#[tauri::command]
pub async fn save_burst_best_frame(
    db: State<'_, DbState>,
    root: String,
    burst_id: String,
    relative_path: String,
) -> Result<(), String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root = PathBuf::from(root);
        library_photo_path(&root, &relative_path)?;
        db.with_manifest(&root, |connection, _| {
            connection
                .execute(
                    "INSERT INTO burst_best_frames(burst_id, relative_path, updated_at) VALUES (?1, ?2, unixepoch())
                     ON CONFLICT(burst_id) DO UPDATE SET relative_path = excluded.relative_path, updated_at = excluded.updated_at",
                    params![burst_id, relative_path],
                )
                .map_err(|error| format!("無法設定連拍最佳照片：{error}"))?;
            Ok(())
        })
    })
    .await
}
