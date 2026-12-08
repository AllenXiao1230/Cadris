use crate::models::{IndexedPhoto, Photo};
use rusqlite::{params, Connection};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

const MANIFEST_SCHEMA_VERSION: u32 = 10;
static BATCH_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct CachedManifest {
    root: PathBuf,
    connection: Connection,
    failed_previews: HashSet<String>,
}

#[derive(Clone, Default)]
pub struct DbState {
    inner: Arc<Mutex<Option<CachedManifest>>>,
    failed_preview_count: Arc<AtomicUsize>,
}

impl DbState {
    pub fn with_manifest<T>(
        &self,
        root: &Path,
        operation: impl FnOnce(&mut Connection, &mut HashSet<String>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "無法存取圖庫資料庫狀態".to_string())?;
        let needs_open = guard.as_ref().is_none_or(|cached| cached.root != root);
        if needs_open {
            let connection = open_manifest(root)?;
            let failed_previews = read_preview_failure_paths(&connection);
            self.failed_preview_count
                .store(failed_previews.len(), Ordering::Relaxed);
            *guard = Some(CachedManifest {
                root: root.to_path_buf(),
                connection,
                failed_previews,
            });
        }
        let cached = guard
            .as_mut()
            .ok_or_else(|| "無法初始化圖庫資料庫".to_string())?;
        let result = operation(&mut cached.connection, &mut cached.failed_previews);
        self.failed_preview_count
            .store(cached.failed_previews.len(), Ordering::Relaxed);
        result
    }

    pub fn record_preview_failure(&self, root: &Path, relative_path: &str, error: &str) {
        let _ = self.with_manifest(root, |connection, failed_previews| {
            if connection
                .execute(
                    "INSERT INTO preview_failures(relative_path, error, updated_at) VALUES (?1, ?2, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET error = excluded.error, updated_at = excluded.updated_at",
                    params![relative_path, error],
                )
                .is_ok()
            {
                failed_previews.insert(relative_path.to_string());
            }
            Ok(())
        });
    }

    pub fn clear_preview_failure(&self, root: &Path, relative_path: &str) {
        if self.failed_preview_count.load(Ordering::Relaxed) == 0 {
            return;
        }
        let _ = self.with_manifest(root, |connection, failed_previews| {
            if !failed_previews.contains(relative_path) {
                return Ok(());
            }
            if connection
                .execute(
                    "DELETE FROM preview_failures WHERE relative_path = ?1",
                    [relative_path],
                )
                .is_ok()
            {
                failed_previews.remove(relative_path);
            }
            Ok(())
        });
    }
}

fn read_preview_failure_paths(connection: &Connection) -> HashSet<String> {
    connection
        .prepare("SELECT relative_path FROM preview_failures")
        .and_then(|mut statement| {
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            Ok(rows.filter_map(Result::ok).collect())
        })
        .unwrap_or_default()
}

pub fn open_manifest(root: &Path) -> Result<Connection, String> {
    let state_dir = root.join(".cadris");
    fs::create_dir_all(&state_dir).map_err(|error| format!("無法建立 Cadris 圖庫資料：{error}"))?;
    let connection = Connection::open(state_dir.join("manifest.sqlite"))
        .map_err(|error| format!("無法開啟 Cadris 圖庫資料：{error}"))?;
    connection
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 3000;",
        )
        .map_err(|error| format!("無法設定 Cadris 圖庫資料：{error}"))?;
    let current_version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|error| format!("無法讀取 Cadris 圖庫版本：{error}"))?;
    if current_version < MANIFEST_SCHEMA_VERSION {
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS decisions (
                    relative_path TEXT PRIMARY KEY NOT NULL,
                    decision TEXT NOT NULL DEFAULT 'unreviewed',
                    rating INTEGER NOT NULL DEFAULT 0 CHECK(rating BETWEEN 0 AND 5),
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS native_sync_queue (
                    relative_path TEXT PRIMARY KEY NOT NULL,
                    decision TEXT NOT NULL,
                    queued_at INTEGER NOT NULL,
                    attempts INTEGER NOT NULL DEFAULT 0,
                    last_error TEXT
                );
                CREATE TABLE IF NOT EXISTS library_photos (
                    relative_path TEXT PRIMARY KEY NOT NULL,
                    name TEXT NOT NULL,
                    extension TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    modified_at INTEGER NOT NULL,
                    camera TEXT,
                    lens TEXT,
                    captured_at TEXT,
                    exposure TEXT,
                    aperture TEXT,
                    iso TEXT,
                    focal_length TEXT,
                    exposure_compensation TEXT,
                    dimensions TEXT,
                    shooting TEXT,
                    orientation TEXT,
                    fingerprint TEXT,
                    indexed_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS library_photos_captured_at ON library_photos(captured_at);
                CREATE INDEX IF NOT EXISTS library_photos_modified_at ON library_photos(modified_at);
                CREATE TABLE IF NOT EXISTS decision_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    batch_id TEXT NOT NULL,
                    relative_path TEXT NOT NULL,
                    previous_decision TEXT NOT NULL,
                    next_decision TEXT NOT NULL,
                    previous_rating INTEGER NOT NULL,
                    next_rating INTEGER NOT NULL,
                    changed_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS decision_history_path ON decision_history(relative_path, id DESC);
                CREATE TABLE IF NOT EXISTS review_sessions (
                    id TEXT PRIMARY KEY NOT NULL,
                    started_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    paused_at INTEGER,
                    active_path TEXT,
                    active_filter TEXT,
                    reviewed_count INTEGER NOT NULL DEFAULT 0,
                    total_count INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE IF NOT EXISTS review_snapshots (
                    id TEXT PRIMARY KEY NOT NULL,
                    label TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    state_json TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS burst_best_frames (
                    burst_id TEXT PRIMARY KEY NOT NULL,
                    relative_path TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS preview_failures (
                    relative_path TEXT PRIMARY KEY NOT NULL,
                    error TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS library_settings (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS decision_migration_conflicts (
                    old_path TEXT PRIMARY KEY NOT NULL,
                    fingerprint TEXT NOT NULL,
                    decision TEXT NOT NULL,
                    rating INTEGER NOT NULL CHECK(rating BETWEEN 0 AND 5),
                    candidate_paths_json TEXT NOT NULL,
                    detected_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS decision_migration_resolutions (
                    old_path TEXT NOT NULL,
                    fingerprint TEXT NOT NULL,
                    action TEXT NOT NULL CHECK(action IN ('keep', 'ignore', 'apply')),
                    resolved_at INTEGER NOT NULL,
                    PRIMARY KEY(old_path, fingerprint)
                );
                CREATE VIRTUAL TABLE IF NOT EXISTS photo_search USING fts5(
                    relative_path UNINDEXED,
                    name,
                    camera,
                    lens,
                    tokenize = 'unicode61 remove_diacritics 2'
                );",
            )
            .map_err(|error| format!("無法初始化 Cadris 圖庫資料：{error}"))?;
        if current_version < 3 {
            for (column, definition) in [
                ("focal_length", "TEXT"),
                ("exposure_compensation", "TEXT"),
                ("dimensions", "TEXT"),
                ("shooting", "TEXT"),
                ("orientation", "TEXT"),
            ] {
                add_manifest_column(&connection, column, definition)?;
            }
        }
        if current_version < 4 {
            add_manifest_column(&connection, "fingerprint", "TEXT")?;
            connection
                .execute(
                    "CREATE INDEX IF NOT EXISTS library_photos_fingerprint ON library_photos(fingerprint)",
                    [],
                )
                .map_err(|error| format!("無法建立圖庫識別索引：{error}"))?;
        }
        if current_version < 5 {
            add_manifest_column(&connection, "aperture", "TEXT")?;
            add_manifest_column(&connection, "iso", "TEXT")?;
        }
        if current_version < 9 {
            add_table_column(&connection, "review_sessions", "active_filter", "TEXT")?;
        }
        if current_version < 10 {
            add_table_column(
                &connection,
                "decisions",
                "color_label",
                "TEXT NOT NULL DEFAULT 'none'",
            )?;
            add_table_column(&connection, "decisions", "note", "TEXT NOT NULL DEFAULT ''")?;
        }
        connection
            .execute_batch(&format!("PRAGMA user_version = {MANIFEST_SCHEMA_VERSION};"))
            .map_err(|error| format!("無法升級 Cadris 圖庫資料：{error}"))?;
    }
    Ok(connection)
}

fn add_table_column(
    connection: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), String> {
    let mut statement = connection
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|error| format!("無法檢查圖庫資料欄位：{error}"))?;
    let exists = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| format!("無法檢查圖庫資料欄位：{error}"))?
        .filter_map(Result::ok)
        .any(|name| name == column);
    if !exists {
        connection
            .execute(
                &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
                [],
            )
            .map_err(|error| format!("無法新增圖庫資料欄位：{error}"))?;
    }
    Ok(())
}

fn add_manifest_column(
    connection: &Connection,
    column: &str,
    definition: &str,
) -> Result<(), String> {
    let mut statement = connection
        .prepare("PRAGMA table_info(library_photos)")
        .map_err(|error| format!("無法檢查圖庫資料欄位：{error}"))?;
    let exists = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| format!("無法讀取圖庫資料欄位：{error}"))?
        .filter_map(Result::ok)
        .any(|name| name == column);
    if !exists {
        connection
            .execute_batch(&format!(
                "ALTER TABLE library_photos ADD COLUMN {column} {definition}"
            ))
            .map_err(|error| format!("無法升級圖庫資料欄位：{error}"))?;
    }
    Ok(())
}

pub fn read_decisions(connection: &Connection) -> Result<HashMap<String, (String, u8)>, String> {
    let mut statement = connection
        .prepare_cached("SELECT relative_path, decision, rating FROM decisions")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u8>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut decisions = HashMap::new();
    for row in rows {
        let (path, decision, rating) = row.map_err(|error| error.to_string())?;
        decisions.insert(path, (decision, rating));
    }
    Ok(decisions)
}

pub fn read_decision_extras(
    connection: &Connection,
) -> Result<HashMap<String, (String, String)>, String> {
    let mut statement = connection
        .prepare_cached("SELECT relative_path, color_label, note FROM decisions")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?
                    .unwrap_or_else(|| "none".into()),
                row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut extras = HashMap::new();
    for row in rows {
        let (path, color_label, note) = row.map_err(|error| error.to_string())?;
        extras.insert(path, (color_label, note));
    }
    Ok(extras)
}

pub fn read_indexed_photos(
    connection: &Connection,
) -> Result<HashMap<String, IndexedPhoto>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, name, extension, size, modified_at, camera, lens, captured_at,
                    exposure, aperture, iso, focal_length, exposure_compensation, dimensions, shooting, orientation, fingerprint
             FROM library_photos",
        )
        .map_err(|error| format!("無法讀取既有圖庫索引：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                IndexedPhoto {
                    name: row.get(1)?,
                    extension: row.get(2)?,
                    size: row.get::<_, i64>(3)? as u64,
                    modified_at: row.get::<_, i64>(4)? as u64,
                    camera: row.get(5)?,
                    lens: row.get(6)?,
                    captured_at: row.get(7)?,
                    exposure: row.get(8)?,
                    aperture: row.get(9)?,
                    iso: row.get(10)?,
                    focal_length: row.get(11)?,
                    exposure_compensation: row.get(12)?,
                    dimensions: row.get(13)?,
                    shooting: row.get(14)?,
                    orientation: row.get(15)?,
                    fingerprint: row.get(16)?,
                },
            ))
        })
        .map_err(|error| format!("無法讀取既有圖庫索引：{error}"))?;
    rows.map(|row| row.map_err(|error| format!("無法讀取既有圖庫索引：{error}")))
        .collect()
}

fn photo_matches_index(photo: &Photo, indexed: &IndexedPhoto, fingerprint: &str) -> bool {
    photo.name == indexed.name
        && photo.extension == indexed.extension
        && photo.size == indexed.size
        && photo.modified_at == indexed.modified_at
        && photo.camera == indexed.camera
        && photo.lens == indexed.lens
        && photo.captured_at == indexed.captured_at
        && photo.exposure == indexed.exposure
        && photo.aperture == indexed.aperture
        && photo.iso == indexed.iso
        && photo.focal_length == indexed.focal_length
        && photo.exposure_compensation == indexed.exposure_compensation
        && photo.dimensions == indexed.dimensions
        && photo.shooting == indexed.shooting
        && photo.orientation == indexed.orientation
        && indexed.fingerprint.as_deref() == Some(fingerprint)
}

pub fn index_photos(
    connection: &mut Connection,
    photos: &[Photo],
    fingerprints: &HashMap<String, String>,
    existing: &HashMap<String, IndexedPhoto>,
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| format!("無法開始圖庫索引更新：{error}"))?;
    let current_paths = photos
        .iter()
        .map(|photo| photo.relative_path.as_str())
        .collect::<HashSet<_>>();
    {
        let mut delete_search = transaction
            .prepare_cached("DELETE FROM photo_search WHERE relative_path = ?1")
            .map_err(|error| format!("無法準備搜尋索引清理：{error}"))?;
        let mut delete_photo = transaction
            .prepare_cached("DELETE FROM library_photos WHERE relative_path = ?1")
            .map_err(|error| format!("無法準備圖庫索引清理：{error}"))?;
        let mut upsert_photo = transaction
            .prepare_cached(
                "INSERT INTO library_photos(
                    relative_path, name, extension, size, modified_at, camera, lens, captured_at, exposure, aperture, iso,
                    focal_length, exposure_compensation, dimensions, shooting, orientation, fingerprint, indexed_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, unixepoch())
                ON CONFLICT(relative_path) DO UPDATE SET
                    name = excluded.name, extension = excluded.extension, size = excluded.size,
                    modified_at = excluded.modified_at, camera = excluded.camera, lens = excluded.lens,
                    captured_at = excluded.captured_at, exposure = excluded.exposure, aperture = excluded.aperture, iso = excluded.iso,
                    focal_length = excluded.focal_length, exposure_compensation = excluded.exposure_compensation,
                    dimensions = excluded.dimensions, shooting = excluded.shooting,
                    orientation = excluded.orientation, fingerprint = excluded.fingerprint,
                    indexed_at = excluded.indexed_at",
            )
            .map_err(|error| format!("無法準備圖庫索引寫入：{error}"))?;
        let mut insert_search = transaction
            .prepare_cached(
                "INSERT INTO photo_search(relative_path, name, camera, lens) VALUES (?1, ?2, ?3, ?4)",
            )
            .map_err(|error| format!("無法準備搜尋索引寫入：{error}"))?;

        let mut delete_sync = transaction
            .prepare_cached(
                "DELETE FROM native_sync_queue
                 WHERE relative_path = ?1
                   AND NOT EXISTS (SELECT 1 FROM decision_migration_conflicts WHERE old_path = ?1)",
            )
            .map_err(|error| format!("無法準備同步佇列清理：{error}"))?;
        for removed_path in existing
            .keys()
            .filter(|relative_path| !current_paths.contains(relative_path.as_str()))
        {
            delete_search
                .execute([removed_path])
                .map_err(|error| format!("無法移除過期搜尋索引：{error}"))?;
            delete_photo
                .execute([removed_path])
                .map_err(|error| format!("無法移除過期圖庫索引：{error}"))?;
            delete_sync
                .execute([removed_path])
                .map_err(|error| format!("無法移除過期同步佇列：{error}"))?;
        }
        for photo in photos {
            let fingerprint = fingerprints
                .get(&photo.relative_path)
                .ok_or_else(|| format!("缺少影像識別資料：{}", photo.relative_path))?;
            if existing
                .get(&photo.relative_path)
                .is_some_and(|indexed| photo_matches_index(photo, indexed, fingerprint))
            {
                continue;
            }
            upsert_photo
                .execute(params![
                    &photo.relative_path,
                    &photo.name,
                    &photo.extension,
                    photo.size as i64,
                    photo.modified_at as i64,
                    &photo.camera,
                    &photo.lens,
                    &photo.captured_at,
                    &photo.exposure,
                    &photo.aperture,
                    &photo.iso,
                    &photo.focal_length,
                    &photo.exposure_compensation,
                    &photo.dimensions,
                    &photo.shooting,
                    &photo.orientation,
                    fingerprint,
                ])
                .map_err(|error| format!("無法寫入圖庫索引：{error}"))?;
            delete_search
                .execute([&photo.relative_path])
                .map_err(|error| format!("無法更新搜尋索引：{error}"))?;
            insert_search
                .execute(params![
                    &photo.relative_path,
                    &photo.name,
                    &photo.camera,
                    &photo.lens
                ])
                .map_err(|error| format!("無法寫入搜尋索引：{error}"))?;
        }
    }
    transaction
        .commit()
        .map_err(|error| format!("無法完成圖庫索引更新：{error}"))
}

fn fts_query(value: &str) -> Option<String> {
    let sanitized = value.replace('\0', " ");
    let terms = sanitized
        .split_whitespace()
        .map(|term| term.trim_matches('"'))
        .filter(|term| !term.is_empty())
        .map(|term| format!("\"{}\"*", term.replace('"', "\"\"")))
        .collect::<Vec<_>>();
    (!terms.is_empty()).then(|| terms.join(" AND "))
}

pub fn search_index(connection: &Connection, query: &str) -> Result<Vec<String>, String> {
    let Some(query) = fts_query(query) else {
        return Ok(Vec::new());
    };
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path FROM photo_search
             WHERE photo_search MATCH ?1
             ORDER BY rank
             LIMIT 10000",
        )
        .map_err(|error| format!("無法準備搜尋索引：{error}"))?;
    let rows = statement
        .query_map([query], |row| row.get::<_, String>(0))
        .map_err(|error| format!("無法搜尋圖庫：{error}"))?;
    rows.map(|row| row.map_err(|error| format!("無法讀取搜尋結果：{error}")))
        .collect()
}

pub fn history_batch_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or_default();
    format!(
        "{millis}-{:x}",
        BATCH_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn record_decision_history(
    connection: &rusqlite::Transaction<'_>,
    batch_id: &str,
    relative_path: &str,
    previous_decision: &str,
    next_decision: &str,
    previous_rating: u8,
    next_rating: u8,
) -> Result<(), String> {
    if previous_decision == next_decision && previous_rating == next_rating {
        return Ok(());
    }
    let mut statement = connection
        .prepare_cached(
            "INSERT INTO decision_history(
                batch_id, relative_path, previous_decision, next_decision, previous_rating, next_rating, changed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, unixepoch())",
        )
        .map_err(|error| format!("無法記錄決定歷程：{error}"))?;
    statement
        .execute(params![
            batch_id,
            relative_path,
            previous_decision,
            next_decision,
            previous_rating,
            next_rating
        ])
        .map_err(|error| format!("無法記錄決定歷程：{error}"))?;
    Ok(())
}

pub fn current_decision(
    connection: &rusqlite::Transaction<'_>,
    relative_path: &str,
) -> Result<(String, u8), String> {
    let mut statement = connection
        .prepare_cached("SELECT decision, rating FROM decisions WHERE relative_path = ?1")
        .map_err(|error| format!("無法讀取既有決定：{error}"))?;
    match statement.query_row([relative_path], |row| Ok((row.get(0)?, row.get(1)?))) {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(("unreviewed".into(), 0)),
        Err(error) => Err(format!("無法讀取既有決定：{error}")),
    }
}

pub fn current_decision_with_updated_at(
    connection: &rusqlite::Transaction<'_>,
    relative_path: &str,
) -> Result<Option<(String, u8, i64)>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT decision, rating, updated_at FROM decisions WHERE relative_path = ?1",
        )
        .map_err(|error| format!("無法讀取既有決定：{error}"))?;
    match statement.query_row([relative_path], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    }) {
        Ok(value) => Ok(Some(value)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(format!("無法讀取既有決定：{error}")),
    }
}

pub fn configured_cache_limit_mb(connection: &Connection) -> u64 {
    connection
        .query_row(
            "SELECT value FROM library_settings WHERE key = 'cache_limit_mb'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(2048)
        .clamp(256, 16_384)
}
