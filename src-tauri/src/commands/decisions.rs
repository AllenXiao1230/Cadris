use crate::{
    commands::run_blocking,
    core::{
        db::{
            current_color_label, current_decision, history_batch_id, read_photo_named_people,
            record_decision_history, DbState,
        },
        paths::{library_photo_path, unique_library_paths},
        sync::{flush_and_spawn_native_sync, flush_native_sync_queue_detached},
    },
    models::{BatchDecisionSaveResult, BurstBestFrame, DecisionHistoryEntry, PhotoIptc},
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
    let db = db.task(std::path::Path::new(&root))?;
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
                if cfg!(target_os="macos") && previous_decision!="unreviewed" {
                    transaction.execute("INSERT OR REPLACE INTO native_sync_queue(relative_path,decision,color_label,queued_at) SELECT relative_path,decision,color_label,unixepoch() FROM decisions WHERE relative_path=?1",[relative_path]).map_err(|e|e.to_string())?;
                }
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
    })?;
    let _ = flush_and_spawn_native_sync(db, root);
    Ok(())
}

#[tauri::command]
pub async fn save_ratings_batch(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Vec<String>,
    rating: u8,
) -> Result<(), String> {
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || save_photo_note_impl(&db, Path::new(&root), &relative_path, &note)).await
}

const MAX_KEYWORDS_PER_PHOTO: usize = 64;
const MAX_KEYWORD_CHARS: usize = 128;
const MAX_IPTC_FIELD_CHARS: usize = 256;

fn sanitize_keywords(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for item in raw {
        let cleaned: String = item
            .trim()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(MAX_KEYWORD_CHARS)
            .collect();
        if !cleaned.is_empty()
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&cleaned))
        {
            out.push(cleaned);
            if out.len() >= MAX_KEYWORDS_PER_PHOTO {
                break;
            }
        }
    }
    out
}

fn sanitize_opt_iptc(value: Option<String>) -> Option<String> {
    value.and_then(|raw| {
        let cleaned: String = raw
            .trim()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(MAX_IPTC_FIELD_CHARS)
            .collect();
        (!cleaned.is_empty()).then_some(cleaned)
    })
}

fn sanitize_iptc(iptc: PhotoIptc) -> PhotoIptc {
    PhotoIptc {
        creator: sanitize_opt_iptc(iptc.creator),
        copyright: sanitize_opt_iptc(iptc.copyright),
        city: sanitize_opt_iptc(iptc.city),
        country: sanitize_opt_iptc(iptc.country),
    }
}

pub(crate) fn save_keywords_batch_impl(
    db: &DbState,
    root: &Path,
    relative_paths: Vec<String>,
    keywords: Vec<String>,
    mode: &str,
) -> Result<(), String> {
    if !matches!(mode, "replace" | "add" | "remove") {
        return Err("無效的關鍵字更新模式".into());
    }
    let relative_paths = unique_library_paths(root, relative_paths)?;
    if relative_paths.is_empty() {
        return Ok(());
    }
    let clean_input = sanitize_keywords(&keywords);
    db.with_manifest(root, |connection, _| {
        let tx = connection
            .transaction()
            .map_err(|error| format!("無法開始儲存關鍵字：{error}"))?;
        {
            let mut read_stmt = tx
                .prepare_cached("SELECT keywords_json FROM decisions WHERE relative_path = ?1")
                .map_err(|error| format!("無法讀取既有關鍵字：{error}"))?;
            let mut upsert_stmt = tx
                .prepare_cached(
                    "INSERT INTO decisions(relative_path, decision, rating, color_label, note, keywords_json, updated_at)
                     VALUES (?1, 'unreviewed', 0, 'none', '', ?2, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET keywords_json = excluded.keywords_json, updated_at = unixepoch()",
                )
                .map_err(|error| format!("無法準備關鍵字寫入：{error}"))?;
            for rel in &relative_paths {
                let existing: Vec<String> = read_stmt
                    .query_row([rel], |row| row.get::<_, Option<String>>(0))
                    .ok()
                    .flatten()
                    .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
                    .unwrap_or_default();
                let next = match mode {
                    "replace" => clean_input.clone(),
                    "add" => {
                        let mut merged = existing;
                        for kw in &clean_input {
                            if merged.len() >= MAX_KEYWORDS_PER_PHOTO {
                                break;
                            }
                            if !merged.iter().any(|e| e.eq_ignore_ascii_case(kw)) {
                                merged.push(kw.clone());
                            }
                        }
                        merged
                    }
                    "remove" => existing
                        .into_iter()
                        .filter(|e| !clean_input.iter().any(|r| e.eq_ignore_ascii_case(r)))
                        .collect(),
                    _ => existing,
                };
                let json = serde_json::to_string(&next)
                    .map_err(|error| format!("無法序列化關鍵字：{error}"))?;
                upsert_stmt
                    .execute(params![rel, json])
                    .map_err(|error| format!("無法儲存關鍵字：{error}"))?;
            }
        }
        tx.commit()
            .map_err(|error| format!("無法完成關鍵字儲存：{error}"))
    })
}

#[tauri::command]
pub async fn save_keywords_batch(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Vec<String>,
    keywords: Vec<String>,
    mode: Option<String>,
) -> Result<(), String> {
    let db = db.task(std::path::Path::new(&root))?;
    let mode = mode.unwrap_or_else(|| "replace".into());
    run_blocking(move || {
        save_keywords_batch_impl(&db, Path::new(&root), relative_paths, keywords, &mode)
    })
    .await
}

pub(crate) fn save_iptc_batch_impl(
    db: &DbState,
    root: &Path,
    relative_paths: Vec<String>,
    iptc: PhotoIptc,
    keywords: Option<Vec<String>>,
    keyword_mode: &str,
    include_named_people: bool,
) -> Result<(), String> {
    if !matches!(keyword_mode, "replace" | "add" | "keep") {
        return Err("無效的關鍵字合併模式".into());
    }
    let relative_paths = unique_library_paths(root, relative_paths)?;
    if relative_paths.is_empty() {
        return Ok(());
    }
    let clean_iptc = sanitize_iptc(iptc);
    let clean_keywords = keywords.map(|list| sanitize_keywords(&list));
    db.with_manifest(root, |connection, _| {
        let named_people = if include_named_people {
            read_photo_named_people(connection)?
        } else {
            std::collections::HashMap::new()
        };
        let tx = connection
            .transaction()
            .map_err(|error| format!("無法開始套用 IPTC 範本：{error}"))?;
        {
            let mut read_stmt = tx
                .prepare_cached(
                    "SELECT keywords_json, iptc_json FROM decisions WHERE relative_path = ?1",
                )
                .map_err(|error| format!("無法讀取既有 IPTC 資料：{error}"))?;
            let mut upsert_stmt = tx
                .prepare_cached(
                    "INSERT INTO decisions(relative_path, decision, rating, color_label, note, keywords_json, iptc_json, updated_at)
                     VALUES (?1, 'unreviewed', 0, 'none', '', ?2, ?3, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET
                        keywords_json = excluded.keywords_json,
                        iptc_json = excluded.iptc_json,
                        updated_at = unixepoch()",
                )
                .map_err(|error| format!("無法準備 IPTC 寫入：{error}"))?;
            for rel in &relative_paths {
                let (existing_kw, existing_iptc) = read_stmt
                    .query_row([rel], |row| {
                        let kw_raw = row.get::<_, Option<String>>(0)?.unwrap_or_default();
                        let iptc_raw = row.get::<_, Option<String>>(1)?.unwrap_or_default();
                        Ok((
                            serde_json::from_str::<Vec<String>>(&kw_raw).unwrap_or_default(),
                            serde_json::from_str::<PhotoIptc>(&iptc_raw).unwrap_or_default(),
                        ))
                    })
                    .unwrap_or_default();

                let merged_iptc = PhotoIptc {
                    creator: clean_iptc.creator.clone().or(existing_iptc.creator),
                    copyright: clean_iptc.copyright.clone().or(existing_iptc.copyright),
                    city: clean_iptc.city.clone().or(existing_iptc.city),
                    country: clean_iptc.country.clone().or(existing_iptc.country),
                };

                let mut next_kw = match (keyword_mode, clean_keywords.as_ref()) {
                    ("replace", Some(list)) => list.clone(),
                    ("add", Some(list)) => {
                        let mut merged = existing_kw;
                        for kw in list {
                            if merged.len() >= MAX_KEYWORDS_PER_PHOTO {
                                break;
                            }
                            if !merged.iter().any(|e| e.eq_ignore_ascii_case(kw)) {
                                merged.push(kw.clone());
                            }
                        }
                        merged
                    }
                    _ => existing_kw,
                };
                if let Some(people) = named_people.get(rel) {
                    for person in people {
                        if next_kw.len() >= MAX_KEYWORDS_PER_PHOTO {
                            break;
                        }
                        if !next_kw.iter().any(|e| e.eq_ignore_ascii_case(person)) {
                            next_kw.push(person.clone());
                        }
                    }
                }
                let kw_json = serde_json::to_string(&next_kw)
                    .map_err(|error| format!("無法序列化關鍵字：{error}"))?;
                let iptc_json = serde_json::to_string(&merged_iptc)
                    .map_err(|error| format!("無法序列化 IPTC：{error}"))?;
                upsert_stmt
                    .execute(params![rel, kw_json, iptc_json])
                    .map_err(|error| format!("無法儲存 IPTC：{error}"))?;
            }
        }
        tx.commit()
            .map_err(|error| format!("無法完成 IPTC 寫入：{error}"))
    })
}

#[tauri::command]
pub async fn save_iptc_batch(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Vec<String>,
    iptc: PhotoIptc,
    keywords: Option<Vec<String>>,
    keyword_mode: Option<String>,
    include_named_people: Option<bool>,
) -> Result<(), String> {
    let db = db.task(std::path::Path::new(&root))?;
    let keyword_mode = keyword_mode.unwrap_or_else(|| "add".into());
    let include_named_people = include_named_people.unwrap_or(false);
    run_blocking(move || {
        save_iptc_batch_impl(
            &db,
            Path::new(&root),
            relative_paths,
            iptc,
            keywords,
            &keyword_mode,
            include_named_people,
        )
    })
    .await
}

#[tauri::command]
pub async fn decision_history(
    db: State<'_, DbState>,
    root: String,
    relative_path: String,
) -> Result<Vec<DecisionHistoryEntry>, String> {
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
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

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewEdit {
    pub(crate) relative_path: String,
    pub(crate) decision: Option<String>,
    pub(crate) rating: Option<u8>,
    pub(crate) color_label: Option<String>,
    pub(crate) note: Option<String>,
}

pub(crate) fn write_edits(
    tx: &rusqlite::Transaction<'_>,
    edits: &[ReviewEdit],
) -> Result<(), String> {
    let batch = history_batch_id();
    for edit in edits {
        let path = &edit.relative_path;
        let (before, stars) = current_decision(tx, path)?;
        let decision = edit.decision.as_deref().unwrap_or(&before);
        let rating = edit.rating.unwrap_or(stars);
        let color = match &edit.color_label {
            Some(s) => s.clone(),
            None => current_color_label(tx, path)?,
        };
        tx.execute(
            "INSERT INTO decisions(relative_path,decision,rating,color_label,note,updated_at)
        VALUES(?1,?2,?3,?4,COALESCE(?5,''),unixepoch())
        ON CONFLICT(relative_path) DO UPDATE SET decision=excluded.decision,rating=excluded.rating,
        color_label=excluded.color_label,note=COALESCE(?5,decisions.note),updated_at=unixepoch()",
            params![path, decision, rating, color, edit.note],
        )
        .map_err(|e| e.to_string())?;
        if decision != before || stars != rating {
            record_decision_history(tx, &batch, path, &before, decision, stars, rating)?;
        }
        if cfg!(target_os = "macos")
            && (edit.decision.is_some() || edit.color_label.is_some() || edit.rating.is_some())
        {
            tx.execute("INSERT OR REPLACE INTO native_sync_queue(relative_path,decision,color_label,queued_at)
            VALUES(?1,?2,?3,unixepoch())",params![path,decision,color]).map_err(|e|e.to_string())?;
        }
    }
    Ok(())
}

// One UI action always crosses the commit boundary as one unit.
fn commit_review(db: &DbState, root: &Path, edits: Vec<ReviewEdit>) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for edit in &edits {
        library_photo_path(root, &edit.relative_path)?;
        if !seen.insert(&edit.relative_path)
            || edit.rating.is_some_and(|v| v > 5)
            || edit
                .decision
                .as_deref()
                .is_some_and(|v| !matches!(v, "keep" | "reject" | "unreviewed"))
            || edit
                .color_label
                .as_deref()
                .is_some_and(|v| !matches!(v, "none" | "red" | "yellow" | "blue" | "purple"))
            || edit
                .note
                .as_ref()
                .is_some_and(|v| v.chars().count() > 8192 || v.contains('\0'))
        {
            return Err("批次包含重複路徑或無效的審片資料".into());
        }
    }
    db.with_manifest(root, |conn, _| {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        write_edits(&tx, &edits)?;
        tx.commit().map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub async fn save_review_batch(
    db: State<'_, DbState>,
    root: String,
    edits: Vec<ReviewEdit>,
) -> Result<BatchDecisionSaveResult, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || {
        let root = Path::new(&root);
        commit_review(&db, root, edits)?;
        let (native_synced, pending_native_sync) =
            flush_and_spawn_native_sync(&db, root).unwrap_or((0, 1));
        Ok(BatchDecisionSaveResult {
            native_synced,
            pending_native_sync,
        })
    })
    .await
}

#[test]
fn mixed_edits_roll_back_decisions_and_history_on_second_failure() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let db = DbState::default().begin_scan(root).unwrap();
    for name in ["a.jpg", "b.jpg"] {
        std::fs::write(root.join(name), b"demo").unwrap();
    }
    db.with_manifest(root,|c,_|{c.execute_batch("CREATE TRIGGER fail_second BEFORE INSERT ON decisions WHEN NEW.relative_path='b.jpg' BEGIN SELECT RAISE(ABORT,'mock'); END;").unwrap();Ok(())}).unwrap();
    let edits=serde_json::from_str(r#"[{"relativePath":"a.jpg","decision":"keep"},{"relativePath":"b.jpg","decision":"reject"}]"#).unwrap();
    assert!(commit_review(&db, root, edits).is_err());
    db.with_manifest(root, |c, _| {
        for table in ["decisions", "decision_history", "native_sync_queue"] {
            assert_eq!(
                c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
        Ok(())
    })
    .unwrap();
}
