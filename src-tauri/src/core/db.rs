use crate::models::{AfFocusPoint, FaceFocusMetric, IndexedPhoto, Photo, PhotoIptc};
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

const MANIFEST_SCHEMA_VERSION: u32 = 16;
pub const MAX_FACE_EMBEDDINGS: usize = 200_000;
static BATCH_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct DecisionMetadata {
    pub color_label: String,
    pub note: String,
    pub keywords: Vec<String>,
    pub iptc: PhotoIptc,
}

impl Default for DecisionMetadata {
    fn default() -> Self {
        Self {
            color_label: "none".into(),
            note: String::new(),
            keywords: Vec::new(),
            iptc: PhotoIptc::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CachedFaceEmbedding {
    pub relative_path: String,
    pub face_index: usize,
    pub size: u64,
    pub modified_at: u64,
    pub model_signature: String,
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub embedding: Vec<f32>,
    pub person_id: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct StoredPersonCluster {
    pub id: i64,
    pub name: String,
    pub is_vip: bool,
    pub cover_path: Option<String>,
    pub cover_face_index: usize,
}

#[derive(Clone, Debug)]
pub struct CachedSemanticEmbedding {
    pub relative_path: String,
    pub size: u64,
    pub modified_at: u64,
    pub model_signature: String,
    pub embedding: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct CachedAssistanceFrame {
    pub relative_path: String,
    pub size: u64,
    pub modified_at: u64,
    pub engine: String,
    pub model_signature: String,
    pub hash: u64,
    pub blur_hint: bool,
    pub blink_hint: bool,
    pub exposure_hint: Option<String>,
    pub eye_hint: Option<String>,
    pub sharpness_score: u8,
    pub aesthetic_score: Option<u8>,
    pub quality_score: u8,
    pub face_count: u8,
    pub faces: Vec<FaceFocusMetric>,
    pub focus_note: Option<String>,
}

struct CachedManifest {
    root: PathBuf,
    connection: Connection,
    _writer: fs::File,
    identity: super::paths::DirectoryId,
    failed_previews: HashSet<String>,
}

impl CachedManifest {
    fn check_identity(&self) -> Result<(), String> {
        let dir = self.root.join(".cadris");
        if !dir.symlink_metadata().is_ok_and(|m| m.file_type().is_dir())
            || super::paths::directory_id(&dir)? != self.identity
        {
            return Err("圖庫已移除或更換，請重新連接原磁碟".into());
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct DbState {
    access: Arc<Mutex<Option<super::portable::ActiveLibrary>>>,
    updating: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) first_scan: bool,
    pub(crate) delivery: super::delivery::Worker,
    // A task and its detached workers share a ticket until their last clone exits.
    ticket: Option<Arc<()>>,
    inner: Arc<Mutex<Option<CachedManifest>>>,
    failed_preview_count: Arc<AtomicUsize>,
}

pub struct UpdatePermit(Arc<std::sync::atomic::AtomicBool>);
impl Drop for UpdatePermit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl DbState {
    pub fn begin_update(&self) -> Result<UpdatePermit, String> {
        let access = self.access.lock().map_err(|e| e.to_string())?;
        if access.is_some() || self.updating.swap(true, Ordering::AcqRel) {
            return Err("請先完成交接並關閉圖庫，再安裝更新".into());
        }
        Ok(UpdatePermit(self.updating.clone()))
    }

    pub fn begin_scan(&self, root: &Path) -> Result<Self, String> {
        let mut access = self.access.lock().map_err(|e| e.to_string())?;
        if self.updating.load(Ordering::Acquire) {
            return Err("正在安裝更新，暫停開啟圖庫".into());
        }
        let first_scan = access.is_none();
        if first_scan {
            self.with_manifest(root, |_, _| Ok(()))?;
            *access = Some(super::portable::ActiveLibrary {
                root: root.into(),
                jobs: Arc::new(()),
                closing: false,
            });
        }
        drop(access);
        let mut task = self.task(root)?;
        task.first_scan = first_scan;
        Ok(task)
    }

    pub fn task(&self, root: &Path) -> Result<Self, String> {
        let access = self.access.lock().map_err(|e| e.to_string())?;
        let lib = access
            .as_ref()
            .filter(|l| !l.closing && l.root == root)
            .ok_or("圖庫未開啟或正在交接，請重新開啟圖庫")?;
        Ok(Self {
            ticket: Some(lib.jobs.clone()),
            ..self.clone()
        })
    }

    pub fn preview_ticket(&self) -> Result<Option<Arc<()>>, String> {
        let access = self.access.lock().map_err(|e| e.to_string())?;
        match access.as_ref() {
            Some(l) if l.closing => Err("圖庫交接中".into()),
            Some(l) => Ok(Some(l.jobs.clone())),
            None => Ok(None),
        }
    }

    pub fn close_library(
        &self,
        root: &Path,
        stop: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let jobs = {
            let mut access = self.access.lock().map_err(|e| e.to_string())?;
            let lib = access
                .as_mut()
                .filter(|l| l.root == root && !l.closing)
                .ok_or("圖庫已關閉或正在交接")?;
            lib.closing = true;
            lib.jobs.clone()
        };
        super::scan::stop_warmup();
        let result = (|| {
            let start = std::time::Instant::now();
            while Arc::strong_count(&jobs) > 2 {
                if start.elapsed() > std::time::Duration::from_secs(20) {
                    return Err("圖庫仍有背景工作，請稍後再試。請勿拔除磁碟。".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
            let cached = guard
                .as_ref()
                .filter(|c| c.root == root)
                .ok_or("圖庫已變更")?;
            cached.check_identity()?;
            super::portable::checkpoint(&cached.connection)?;
            stop()?;
            let mut cached = guard.take().ok_or("圖庫已關閉")?;
            if let Err((connection, e)) = cached.connection.close() {
                cached.connection = connection;
                *guard = Some(cached);
                return Err(format!("圖庫連線仍在使用，請勿拔除磁碟：{e}"));
            }
            self.failed_preview_count.store(0, Ordering::Relaxed);
            Ok(())
        })();
        let mut access = self.access.lock().map_err(|e| e.to_string())?;
        if result.is_ok() {
            *access = None;
        } else if let Some(l) = access.as_mut() {
            if let Ok(guard) = self.inner.lock() {
                if let Some(cached) = guard.as_ref().filter(|c| c.check_identity().is_ok()) {
                    let _ = cached.connection.execute(
                        "UPDATE portable_library SET dirty=1,revision=revision-1 WHERE dirty=0",
                        [],
                    );
                }
            }
            l.closing = false;
        }
        result
    }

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
            if self.ticket.is_some() || guard.is_some() {
                return Err("圖庫已切換，拒絕過期工作".into());
            }
            let location = super::portable::LibraryLocation::local(root)?;
            let writer = location.lock()?;
            let connection = open_local_manifest(&location)?;
            super::portable::mark_open(&connection)?;
            let failed_previews = read_preview_failure_paths(&connection);
            self.failed_preview_count
                .store(failed_previews.len(), Ordering::Relaxed);
            *guard = Some(CachedManifest {
                _writer: writer,
                identity: super::paths::directory_id(&location.state)?,
                root: root.to_path_buf(),
                connection,
                failed_previews,
            });
        }
        let cached = guard
            .as_mut()
            .ok_or_else(|| "無法初始化圖庫資料庫".to_string())?;
        cached.check_identity()?;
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

#[cfg(test)]
pub fn open_manifest(root: &Path) -> Result<Connection, String> {
    open_local_manifest(&super::portable::LibraryLocation::local(root)?)
}

fn open_local_manifest(location: &super::portable::LibraryLocation) -> Result<Connection, String> {
    let canonical_state = &location.state;
    if !canonical_state.starts_with(&location.media) {
        return Err("圖庫資料位置無效".into());
    }
    let db_path = canonical_state.join("manifest.sqlite");
    for companion in [
        "manifest.sqlite",
        "manifest.sqlite-wal",
        "manifest.sqlite-shm",
        "manifest.sqlite-journal",
    ] {
        let candidate = canonical_state.join(companion);
        if let Ok(meta) = fs::symlink_metadata(&candidate) {
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                return Err(format!("拒絕開啟符號連結或無效的 {companion}"));
            }
        }
    }
    let connection =
        Connection::open(&db_path).map_err(|error| format!("無法開啟 Cadris 圖庫資料：{error}"))?;
    connection
        .busy_timeout(std::time::Duration::from_millis(3000))
        .map_err(|error| format!("無法設定 Cadris 圖庫等待逾時：{error}"))?;
    let current_version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|error| format!("無法讀取 Cadris 圖庫版本：{error}"))?;
    if current_version > MANIFEST_SCHEMA_VERSION {
        return Err("此圖庫由較新版本建立，請先更新 Cadris".into());
    }
    connection
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(|error| format!("無法設定 Cadris 圖庫資料：{error}"))?;
    if current_version < MANIFEST_SCHEMA_VERSION {
        if current_version > 0 {
            super::portable::backup_before_upgrade(&connection, canonical_state, current_version)?;
        }
        let migration = connection
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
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
                    color_label TEXT NOT NULL DEFAULT 'none',
                    queued_at INTEGER NOT NULL,
                    attempts INTEGER NOT NULL DEFAULT 0,
                    last_error TEXT
                );
                CREATE TABLE IF NOT EXISTS ai_assistance_cache (
                    relative_path TEXT PRIMARY KEY NOT NULL,
                    size INTEGER NOT NULL,
                    modified_at INTEGER NOT NULL,
                    engine TEXT NOT NULL,
                    model_signature TEXT NOT NULL,
                    hash INTEGER NOT NULL,
                    blur_hint INTEGER NOT NULL,
                    blink_hint INTEGER NOT NULL,
                    exposure_hint TEXT,
                    eye_hint TEXT,
                    sharpness_score INTEGER NOT NULL,
                    aesthetic_score INTEGER,
                    quality_score INTEGER NOT NULL,
                    face_count INTEGER NOT NULL,
                    faces_json TEXT NOT NULL,
                    focus_note TEXT,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS ai_semantic_embeddings (
                    relative_path TEXT PRIMARY KEY NOT NULL,
                    size INTEGER NOT NULL,
                    modified_at INTEGER NOT NULL,
                    model_signature TEXT NOT NULL,
                    embedding BLOB NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS person_clusters (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    is_vip INTEGER NOT NULL DEFAULT 0,
                    cover_path TEXT,
                    cover_face_index INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS face_embeddings (
                    relative_path TEXT NOT NULL,
                    face_index INTEGER NOT NULL,
                    size INTEGER NOT NULL,
                    modified_at INTEGER NOT NULL,
                    model_signature TEXT NOT NULL,
                    x1 REAL NOT NULL,
                    y1 REAL NOT NULL,
                    x2 REAL NOT NULL,
                    y2 REAL NOT NULL,
                    embedding BLOB NOT NULL,
                    person_id INTEGER REFERENCES person_clusters(id) ON DELETE SET NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY(relative_path, face_index)
                );
                CREATE INDEX IF NOT EXISTS face_embeddings_person ON face_embeddings(person_id);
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
                    color_space TEXT,
                    af_points_json TEXT,
                    focus_mode TEXT,
                    shutter_count INTEGER,
                    film_simulation TEXT,
                    gps_lat REAL,
                    gps_lon REAL,
                    gps_place TEXT,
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
        if current_version < 11 {
            add_table_column(
                &connection,
                "native_sync_queue",
                "color_label",
                "TEXT NOT NULL DEFAULT 'none'",
            )?;
        }
        if current_version < 12 {
            add_manifest_column(&connection, "color_space", "TEXT")?;
        }
        if current_version < 14 {
            for (column, definition) in [
                ("af_points_json", "TEXT"),
                ("focus_mode", "TEXT"),
                ("shutter_count", "INTEGER"),
                ("film_simulation", "TEXT"),
            ] {
                add_manifest_column(&connection, column, definition)?;
            }
            add_table_column(
                &connection,
                "decisions",
                "keywords_json",
                "TEXT NOT NULL DEFAULT '[]'",
            )?;
            add_table_column(
                &connection,
                "decisions",
                "iptc_json",
                "TEXT NOT NULL DEFAULT '{}'",
            )?;
        }
        if current_version < 15 {
            for (column, definition) in [
                ("gps_lat", "REAL"),
                ("gps_lon", "REAL"),
                ("gps_place", "TEXT"),
            ] {
                add_manifest_column(&connection, column, definition)?;
            }
        }
        super::portable::migrate(&connection)?;
        connection
            .execute_batch(&format!("PRAGMA user_version = {MANIFEST_SCHEMA_VERSION};"))
            .map_err(|error| format!("無法升級 Cadris 圖庫資料：{error}"))?;
        migration
            .commit()
            .map_err(|e| format!("無法提交圖庫升級：{e}"))?;
    }
    // Additive, backwards-compatible bookkeeping. Older clients can still use v16.
    add_table_column(
        &connection,
        "native_sync_queue",
        "revision",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    connection.execute_batch("
    CREATE TRIGGER IF NOT EXISTS sync_revision_insert AFTER INSERT ON native_sync_queue
      BEGIN UPDATE native_sync_queue SET revision=random() WHERE relative_path=NEW.relative_path; END;
    CREATE TRIGGER IF NOT EXISTS sync_revision_update AFTER UPDATE OF decision,color_label,queued_at ON native_sync_queue
      BEGIN UPDATE native_sync_queue SET revision=random() WHERE relative_path=NEW.relative_path; END;
    CREATE TABLE IF NOT EXISTS finder_tracked(photo_id TEXT PRIMARY KEY);
    CREATE TABLE IF NOT EXISTS proof_items(pack TEXT,item TEXT,photo_id TEXT NOT NULL,digest TEXT NOT NULL,PRIMARY KEY(pack,item));
    CREATE TABLE IF NOT EXISTS client_replies(pack TEXT,item TEXT,decision TEXT,rating INTEGER,note TEXT,PRIMARY KEY(pack,item));
    CREATE TABLE IF NOT EXISTS client_reply_undo(batch TEXT NOT NULL,pack TEXT,item TEXT,decision TEXT,rating INTEGER,note TEXT,PRIMARY KEY(pack,item));
    CREATE TABLE IF NOT EXISTS adoption_undo(pack TEXT PRIMARY KEY, revision TEXT NOT NULL, changes TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS delivery_batches(
        id TEXT PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, options TEXT NOT NULL,
        destination TEXT NOT NULL, output TEXT, state TEXT NOT NULL, problem TEXT,
        started INTEGER NOT NULL, updated INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 1);
    CREATE TABLE IF NOT EXISTS delivery_items(
        batch TEXT NOT NULL, seq INTEGER NOT NULL, photo_id TEXT NOT NULL, digest TEXT NOT NULL,
        original TEXT NOT NULL, group_key TEXT NOT NULL, target TEXT, checkpoint TEXT, state TEXT NOT NULL, problem TEXT,
        PRIMARY KEY(batch,seq), UNIQUE(batch,photo_id));
    CREATE TEMP TABLE vector_revision(token INTEGER);
    INSERT INTO vector_revision VALUES(random());").map_err(|e|e.to_string())?;
    for action in ["INSERT", "UPDATE", "DELETE"] {
        connection.execute_batch(&format!("CREATE TEMP TRIGGER embeddings_{action} AFTER {action} ON main.ai_semantic_embeddings
        BEGIN UPDATE vector_revision SET token=token+1; END;")).map_err(|e|e.to_string())?;
    }
    super::handoff::init(&connection)?;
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
) -> Result<HashMap<String, DecisionMetadata>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, color_label, note, keywords_json, iptc_json FROM decisions",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            let keywords_raw = row.get::<_, Option<String>>(3)?.unwrap_or_default();
            let iptc_raw = row.get::<_, Option<String>>(4)?.unwrap_or_default();
            Ok((
                row.get::<_, String>(0)?,
                DecisionMetadata {
                    color_label: row
                        .get::<_, Option<String>>(1)?
                        .unwrap_or_else(|| "none".into()),
                    note: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    keywords: serde_json::from_str::<Vec<String>>(&keywords_raw)
                        .unwrap_or_default(),
                    iptc: serde_json::from_str::<PhotoIptc>(&iptc_raw).unwrap_or_default(),
                },
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut extras = HashMap::new();
    for row in rows {
        let (path, meta) = row.map_err(|error| error.to_string())?;
        extras.insert(path, meta);
    }
    Ok(extras)
}

pub fn read_indexed_photos(
    connection: &Connection,
) -> Result<HashMap<String, IndexedPhoto>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, name, extension, size, modified_at, camera, lens, captured_at,
                    exposure, aperture, iso, focal_length, exposure_compensation, dimensions, shooting,
                    orientation, color_space, af_points_json, focus_mode, shutter_count, film_simulation,
                    gps_lat, gps_lon, gps_place, fingerprint
             FROM library_photos",
        )
        .map_err(|error| format!("無法讀取既有圖庫索引：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            let af_raw = row.get::<_, Option<String>>(17)?.unwrap_or_default();
            let af_points = if af_raw.is_empty() {
                Vec::new()
            } else {
                serde_json::from_str::<Vec<AfFocusPoint>>(&af_raw).unwrap_or_default()
            };
            let shutter_count = row
                .get::<_, Option<i64>>(19)?
                .and_then(|value| u32::try_from(value).ok());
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
                    color_space: row.get(16)?,
                    af_points,
                    focus_mode: row.get(18)?,
                    shutter_count,
                    film_simulation: row.get(20)?,
                    gps_lat: row.get(21)?,
                    gps_lon: row.get(22)?,
                    gps_place: row.get(23)?,
                    fingerprint: row.get(24)?,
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
        && photo.color_space == indexed.color_space
        && photo.af_points == indexed.af_points
        && photo.focus_mode == indexed.focus_mode
        && photo.shutter_count == indexed.shutter_count
        && photo.film_simulation == indexed.film_simulation
        && photo.gps_lat == indexed.gps_lat
        && photo.gps_lon == indexed.gps_lon
        && photo.gps_place == indexed.gps_place
        && indexed.fingerprint.as_deref() == Some(fingerprint)
}

#[cfg(test)]
pub fn index_photos(
    connection: &mut Connection,
    photos: &[Photo],
    fingerprints: &HashMap<String, String>,
    existing: &HashMap<String, IndexedPhoto>,
) -> Result<(), String> {
    index_photos_with_digests(connection, photos, fingerprints, existing, &HashMap::new())
}

pub fn index_photos_with_digests(
    connection: &mut Connection,
    photos: &[Photo],
    fingerprints: &HashMap<String, String>,
    existing: &HashMap<String, IndexedPhoto>,
    digests: &HashMap<String, String>,
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|error| format!("無法開始圖庫索引更新：{error}"))?;
    let current_paths = photos
        .iter()
        .map(|photo| photo.relative_path.as_str())
        .collect::<HashSet<_>>();
    {
        let mut identity=transaction.prepare_cached("INSERT INTO portable_photos(relative_path,photo_id,digest)
            VALUES(?1,lower(hex(randomblob(16))),?2)
            ON CONFLICT(relative_path) DO UPDATE SET
            photo_id=CASE WHEN digest IS NOT NULL AND digest<>excluded.digest THEN excluded.photo_id ELSE photo_id END,
            digest=COALESCE(excluded.digest,digest)").map_err(|e|e.to_string())?;
        for (path, digest) in digests {
            identity
                .execute([path, digest])
                .map_err(|e| e.to_string())?;
        }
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
                    focal_length, exposure_compensation, dimensions, shooting, orientation, color_space,
                    af_points_json, focus_mode, shutter_count, film_simulation, gps_lat, gps_lon, gps_place, fingerprint, indexed_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, unixepoch())
                ON CONFLICT(relative_path) DO UPDATE SET
                    name = excluded.name, extension = excluded.extension, size = excluded.size,
                    modified_at = excluded.modified_at, camera = excluded.camera, lens = excluded.lens,
                    captured_at = excluded.captured_at, exposure = excluded.exposure, aperture = excluded.aperture, iso = excluded.iso,
                    focal_length = excluded.focal_length, exposure_compensation = excluded.exposure_compensation,
                    dimensions = excluded.dimensions, shooting = excluded.shooting,
                    orientation = excluded.orientation, color_space = excluded.color_space,
                    af_points_json = excluded.af_points_json, focus_mode = excluded.focus_mode,
                    shutter_count = excluded.shutter_count, film_simulation = excluded.film_simulation,
                    gps_lat = excluded.gps_lat, gps_lon = excluded.gps_lon, gps_place = excluded.gps_place,
                    fingerprint = excluded.fingerprint, indexed_at = excluded.indexed_at",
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
        let mut delete_ai_cache = transaction
            .prepare_cached("DELETE FROM ai_assistance_cache WHERE relative_path = ?1")
            .map_err(|error| format!("無法準備 AI 快取清理：{error}"))?;
        let mut delete_semantic_cache = transaction
            .prepare_cached("DELETE FROM ai_semantic_embeddings WHERE relative_path = ?1")
            .map_err(|error| format!("無法準備語意索引清理：{error}"))?;
        let mut delete_face_cache = transaction
            .prepare_cached("DELETE FROM face_embeddings WHERE relative_path = ?1")
            .map_err(|error| format!("無法準備人臉索引清理：{error}"))?;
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
            delete_ai_cache
                .execute([removed_path])
                .map_err(|error| format!("無法移除過期 AI 快取：{error}"))?;
            delete_semantic_cache
                .execute([removed_path])
                .map_err(|error| format!("無法移除過期語意索引：{error}"))?;
            delete_face_cache
                .execute([removed_path])
                .map_err(|error| format!("無法移除過期人臉索引：{error}"))?;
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
            let af_points_json = if photo.af_points.is_empty() {
                None
            } else {
                serde_json::to_string(&photo.af_points).ok()
            };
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
                    &photo.color_space,
                    af_points_json,
                    &photo.focus_mode,
                    photo.shutter_count.map(i64::from),
                    &photo.film_simulation,
                    photo.gps_lat,
                    photo.gps_lon,
                    &photo.gps_place,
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

pub fn current_color_label(
    connection: &rusqlite::Transaction<'_>,
    relative_path: &str,
) -> Result<String, String> {
    let mut statement = connection
        .prepare_cached("SELECT color_label FROM decisions WHERE relative_path = ?1")
        .map_err(|error| format!("無法讀取既有色彩標籤：{error}"))?;
    match statement.query_row([relative_path], |row| {
        Ok(row
            .get::<_, Option<String>>(0)?
            .unwrap_or_else(|| "none".into()))
    }) {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok("none".into()),
        Err(error) => Err(format!("無法讀取既有色彩標籤：{error}")),
    }
}

pub fn read_ai_assistance_cache(
    connection: &Connection,
) -> Result<HashMap<String, CachedAssistanceFrame>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, size, modified_at, engine, model_signature, hash,
                    blur_hint, blink_hint, exposure_hint, eye_hint, sharpness_score,
                    aesthetic_score, quality_score, face_count, faces_json, focus_note
             FROM ai_assistance_cache",
        )
        .map_err(|error| format!("無法讀取 AI 分析快取：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            let faces_json: String = row.get(14)?;
            let faces =
                serde_json::from_str::<Vec<FaceFocusMetric>>(&faces_json).unwrap_or_default();
            Ok((
                row.get::<_, String>(0)?,
                CachedAssistanceFrame {
                    relative_path: row.get(0)?,
                    size: row.get::<_, i64>(1)? as u64,
                    modified_at: row.get::<_, i64>(2)? as u64,
                    engine: row.get(3)?,
                    model_signature: row.get(4)?,
                    hash: row.get::<_, i64>(5)? as u64,
                    blur_hint: row.get::<_, i64>(6)? != 0,
                    blink_hint: row.get::<_, i64>(7)? != 0,
                    exposure_hint: row.get(8)?,
                    eye_hint: row.get(9)?,
                    sharpness_score: row.get::<_, u8>(10)?,
                    aesthetic_score: row.get::<_, Option<u8>>(11)?,
                    quality_score: row.get::<_, u8>(12)?,
                    face_count: row.get::<_, u8>(13)?,
                    faces,
                    focus_note: row.get(15)?,
                },
            ))
        })
        .map_err(|error| format!("無法讀取 AI 分析快取：{error}"))?;
    rows.map(|row| row.map_err(|error| format!("無法讀取 AI 分析快取：{error}")))
        .collect()
}

pub fn upsert_ai_assistance_cache(
    connection: &mut Connection,
    entries: &[CachedAssistanceFrame],
) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }
    let transaction = connection
        .transaction()
        .map_err(|error| format!("無法開始寫入 AI 分析快取：{error}"))?;
    {
        let mut stmt = transaction
            .prepare_cached(
                "INSERT INTO ai_assistance_cache(
                    relative_path, size, modified_at, engine, model_signature, hash,
                    blur_hint, blink_hint, exposure_hint, eye_hint, sharpness_score,
                    aesthetic_score, quality_score, face_count, faces_json, focus_note, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, unixepoch())
                 ON CONFLICT(relative_path) DO UPDATE SET
                    size = excluded.size,
                    modified_at = excluded.modified_at,
                    engine = excluded.engine,
                    model_signature = excluded.model_signature,
                    hash = excluded.hash,
                    blur_hint = excluded.blur_hint,
                    blink_hint = excluded.blink_hint,
                    exposure_hint = excluded.exposure_hint,
                    eye_hint = excluded.eye_hint,
                    sharpness_score = excluded.sharpness_score,
                    aesthetic_score = excluded.aesthetic_score,
                    quality_score = excluded.quality_score,
                    face_count = excluded.face_count,
                    faces_json = excluded.faces_json,
                    focus_note = excluded.focus_note,
                    updated_at = unixepoch()",
            )
            .map_err(|error| format!("無法準備 AI 分析快取寫入：{error}"))?;
        for entry in entries {
            let faces_json = serde_json::to_string(&entry.faces)
                .map_err(|error| format!("無法序列化人臉資訊：{error}"))?;
            stmt.execute(params![
                &entry.relative_path,
                entry.size as i64,
                entry.modified_at as i64,
                &entry.engine,
                &entry.model_signature,
                entry.hash as i64,
                i64::from(entry.blur_hint),
                i64::from(entry.blink_hint),
                &entry.exposure_hint,
                &entry.eye_hint,
                entry.sharpness_score,
                entry.aesthetic_score,
                entry.quality_score,
                entry.face_count,
                faces_json,
                &entry.focus_note,
            ])
            .map_err(|error| format!("無法儲存 AI 分析快取：{error}"))?;
        }
    }
    transaction
        .commit()
        .map_err(|error| format!("無法完成寫入 AI 分析快取：{error}"))
}

/// Re-indexing needs only file identities, not all the image vectors.
/// Supports both compact f16 (`dimensions * 2`) and legacy f32 (`dimensions * 4`) blobs.
pub fn semantic_file_versions(
    connection: &Connection,
    signature: &str,
    dimensions: usize,
) -> Result<HashMap<String, (u64, u64)>, String> {
    let f16_bytes = (dimensions * 2) as i64;
    let f32_bytes = (dimensions * 4) as i64;
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, size, modified_at FROM ai_semantic_embeddings
         WHERE model_signature = ?1 AND (length(embedding) = ?2 OR length(embedding) = ?3)",
        )
        .map_err(|error| format!("無法讀取語意索引：{error}"))?;
    let rows = statement
        .query_map(params![signature, f16_bytes, f32_bytes], |row| {
            Ok((
                row.get(0)?,
                (row.get::<_, i64>(1)? as u64, row.get::<_, i64>(2)? as u64),
            ))
        })
        .map_err(|error| format!("無法讀取語意索引：{error}"))?;
    rows.collect::<rusqlite::Result<_>>()
        .map_err(|error| format!("無法讀取語意索引：{error}"))
}

fn decode_embedding_blob(blob: &[u8], dimensions: usize, out: &mut Vec<f32>) -> bool {
    out.clear();
    if blob.len() == dimensions * 2 {
        for chunk in blob.as_chunks::<2>().0 {
            let value = half::f16::from_le_bytes(*chunk).to_f32();
            if !value.is_finite() {
                out.clear();
                return false;
            }
            out.push(value);
        }
        true
    } else if blob.len() == dimensions * 4 {
        for chunk in blob.as_chunks::<4>().0 {
            let value = f32::from_le_bytes(*chunk);
            if !value.is_finite() {
                out.clear();
                return false;
            }
            out.push(value);
        }
        true
    } else {
        false
    }
}

/// Reuse a single row buffer and discard each embedding after scoring.
pub fn visit_semantic_embeddings(
    connection: &Connection,
    signature: &str,
    dimensions: usize,
    mut visit: impl FnMut(String, &[f32]),
) -> Result<(), String> {
    let db_error = |error| format!("無法讀取語意向量快取：{error}");
    let f16_bytes = (dimensions * 2) as i64;
    let f32_bytes = (dimensions * 4) as i64;
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, embedding FROM ai_semantic_embeddings
         WHERE model_signature = ?1 AND (length(embedding) = ?2 OR length(embedding) = ?3)",
        )
        .map_err(db_error)?;
    let mut rows = statement
        .query(params![signature, f16_bytes, f32_bytes])
        .map_err(db_error)?;
    let mut values = Vec::with_capacity(dimensions);
    while let Some(row) = rows.next().map_err(db_error)? {
        let rusqlite::types::ValueRef::Blob(blob) = row.get_ref(1).map_err(db_error)? else {
            continue;
        };
        if !decode_embedding_blob(blob, dimensions, &mut values) {
            continue;
        }
        visit(row.get(0).map_err(db_error)?, &values);
    }
    Ok(())
}

pub const MAX_VECTOR_INDEX_ENTRIES: usize = 100_000;

/// Loads all semantic embeddings for the active signature into a flat contiguous f32 matrix
/// (`paths.len() * dimensions`) suitable for Rayon parallel cosine search and visual clustering.
/// Capped at `MAX_VECTOR_INDEX_ENTRIES` to prevent unbounded RAM allocation on crafted databases.
pub fn load_semantic_embeddings(
    connection: &Connection,
    signature: &str,
    dimensions: usize,
) -> Result<(Vec<String>, Vec<f32>), String> {
    let db_error = |error| format!("無法載入語意向量快取：{error}");
    let f16_bytes = (dimensions * 2) as i64;
    let f32_bytes = (dimensions * 4) as i64;
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, embedding FROM ai_semantic_embeddings
         WHERE model_signature = ?1 AND (length(embedding) = ?2 OR length(embedding) = ?3)
         ORDER BY relative_path ASC
         LIMIT ?4",
        )
        .map_err(db_error)?;
    let mut rows = statement
        .query(params![
            signature,
            f16_bytes,
            f32_bytes,
            MAX_VECTOR_INDEX_ENTRIES as i64
        ])
        .map_err(db_error)?;
    let mut paths = Vec::new();
    let mut matrix = Vec::new();
    let mut row_buf = Vec::with_capacity(dimensions);
    while let Some(row) = rows.next().map_err(db_error)? {
        let rusqlite::types::ValueRef::Blob(blob) = row.get_ref(1).map_err(db_error)? else {
            continue;
        };
        if !decode_embedding_blob(blob, dimensions, &mut row_buf) {
            continue;
        }
        paths.push(row.get(0).map_err(db_error)?);
        matrix.extend_from_slice(&row_buf);
    }
    Ok((paths, matrix))
}

pub fn upsert_semantic_embeddings(
    connection: &mut Connection,
    entries: &[CachedSemanticEmbedding],
) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }
    let transaction = connection
        .transaction()
        .map_err(|error| format!("無法開始寫入語意向量快取：{error}"))?;
    {
        let mut stmt = transaction
            .prepare_cached(
                "INSERT INTO ai_semantic_embeddings(
                    relative_path, size, modified_at, model_signature, embedding, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, unixepoch())
                 ON CONFLICT(relative_path) DO UPDATE SET
                    size = excluded.size,
                    modified_at = excluded.modified_at,
                    model_signature = excluded.model_signature,
                    embedding = excluded.embedding,
                    updated_at = unixepoch()",
            )
            .map_err(|error| format!("無法準備語意向量快取寫入：{error}"))?;
        for entry in entries {
            let mut blob = Vec::with_capacity(entry.embedding.len() * 2);
            for &value in &entry.embedding {
                blob.extend_from_slice(&half::f16::from_f32(value).to_le_bytes());
            }
            stmt.execute(params![
                &entry.relative_path,
                entry.size as i64,
                entry.modified_at as i64,
                &entry.model_signature,
                blob,
            ])
            .map_err(|error| format!("無法儲存語意向量快取：{error}"))?;
        }
    }
    transaction
        .commit()
        .map_err(|error| format!("無法完成寫入語意向量快取：{error}"))
}

pub fn count_semantic_embeddings(
    connection: &Connection,
    model_signature: &str,
) -> Result<usize, String> {
    connection
        .query_row(
            "SELECT COUNT(*) FROM ai_semantic_embeddings WHERE model_signature = ?1",
            [model_signature],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count.max(0) as usize)
        .map_err(|error| format!("無法查詢語意索引數量：{error}"))
}

pub fn count_legacy_semantic_embeddings(
    connection: &Connection,
    current_signature: &str,
) -> Result<usize, String> {
    connection
        .query_row(
            "SELECT COUNT(*) FROM ai_semantic_embeddings WHERE model_signature != ?1",
            [current_signature],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count.max(0) as usize)
        .map_err(|error| format!("無法查詢舊版語意索引數量：{error}"))
}

pub fn upsert_face_embeddings(
    connection: &mut Connection,
    entries: &[CachedFaceEmbedding],
) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }
    let transaction = connection
        .transaction()
        .map_err(|error| format!("無法開始寫入人臉向量：{error}"))?;
    {
        let mut delete_path = transaction
            .prepare_cached("DELETE FROM face_embeddings WHERE relative_path = ?1")
            .map_err(|error| format!("無法準備清理舊人臉向量：{error}"))?;
        let mut insert_stmt = transaction
            .prepare_cached(
                "INSERT INTO face_embeddings(
                    relative_path, face_index, size, modified_at, model_signature,
                    x1, y1, x2, y2, embedding, person_id, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, unixepoch())",
            )
            .map_err(|error| format!("無法準備寫入人臉向量：{error}"))?;
        let mut seen_paths = HashSet::new();
        for entry in entries {
            if seen_paths.insert(entry.relative_path.as_str()) {
                delete_path
                    .execute([&entry.relative_path])
                    .map_err(|error| format!("無法清理舊人臉向量：{error}"))?;
            }
        }
        for entry in entries {
            let mut blob = Vec::with_capacity(entry.embedding.len() * 2);
            for &value in &entry.embedding {
                blob.extend_from_slice(&half::f16::from_f32(value).to_le_bytes());
            }
            insert_stmt
                .execute(params![
                    &entry.relative_path,
                    entry.face_index as i64,
                    entry.size as i64,
                    entry.modified_at as i64,
                    &entry.model_signature,
                    f64::from(entry.x1),
                    f64::from(entry.y1),
                    f64::from(entry.x2),
                    f64::from(entry.y2),
                    blob,
                    entry.person_id,
                ])
                .map_err(|error| format!("無法儲存人臉向量：{error}"))?;
        }
    }
    transaction
        .commit()
        .map_err(|error| format!("無法完成寫入人臉向量：{error}"))
}

pub fn load_face_embeddings(
    connection: &Connection,
    signature: &str,
    dimensions: usize,
) -> Result<Vec<CachedFaceEmbedding>, String> {
    let db_error = |error| format!("無法載入人臉向量：{error}");
    let f16_bytes = (dimensions * 2) as i64;
    let f32_bytes = (dimensions * 4) as i64;
    let mut statement = connection
        .prepare_cached(
            "SELECT relative_path, face_index, size, modified_at, model_signature,
                    x1, y1, x2, y2, embedding, person_id
             FROM face_embeddings
             WHERE model_signature = ?1 AND (length(embedding) = ?2 OR length(embedding) = ?3)
             ORDER BY relative_path ASC, face_index ASC
             LIMIT ?4",
        )
        .map_err(db_error)?;
    let mut rows = statement
        .query(params![
            signature,
            f16_bytes,
            f32_bytes,
            MAX_FACE_EMBEDDINGS as i64
        ])
        .map_err(db_error)?;
    let mut entries = Vec::new();
    let mut vec_buf = Vec::with_capacity(dimensions);
    while let Some(row) = rows.next().map_err(db_error)? {
        let rusqlite::types::ValueRef::Blob(blob) = row.get_ref(9).map_err(db_error)? else {
            continue;
        };
        if !decode_embedding_blob(blob, dimensions, &mut vec_buf) {
            continue;
        }
        entries.push(CachedFaceEmbedding {
            relative_path: row.get(0).map_err(db_error)?,
            face_index: row.get::<_, i64>(1).map_err(db_error)?.max(0) as usize,
            size: row.get::<_, i64>(2).map_err(db_error)?.max(0) as u64,
            modified_at: row.get::<_, i64>(3).map_err(db_error)?.max(0) as u64,
            model_signature: row.get(4).map_err(db_error)?,
            x1: row.get::<_, f64>(5).map_err(db_error)? as f32,
            y1: row.get::<_, f64>(6).map_err(db_error)? as f32,
            x2: row.get::<_, f64>(7).map_err(db_error)? as f32,
            y2: row.get::<_, f64>(8).map_err(db_error)? as f32,
            embedding: vec_buf.clone(),
            person_id: row.get(10).map_err(db_error)?,
        });
    }
    Ok(entries)
}

pub fn read_person_clusters(connection: &Connection) -> Result<Vec<StoredPersonCluster>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT id, name, is_vip, cover_path, cover_face_index
             FROM person_clusters
             ORDER BY is_vip DESC, id ASC",
        )
        .map_err(|error| format!("無法讀取人物群組：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok(StoredPersonCluster {
                id: row.get(0)?,
                name: row.get(1)?,
                is_vip: row.get::<_, i64>(2)? != 0,
                cover_path: row.get(3)?,
                cover_face_index: row.get::<_, i64>(4)?.max(0) as usize,
            })
        })
        .map_err(|error| format!("無法讀取人物群組：{error}"))?;
    rows.map(|row| row.map_err(|error| format!("無法讀取人物群組：{error}")))
        .collect()
}

pub type FacePersonMap = HashMap<(String, usize), (i64, String, bool)>;

pub fn read_face_person_map(connection: &Connection) -> Result<FacePersonMap, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT f.relative_path, f.face_index, p.id, p.name, p.is_vip
             FROM face_embeddings f
             INNER JOIN person_clusters p ON p.id = f.person_id",
        )
        .map_err(|error| format!("無法讀取人臉人物對應：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                (
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?.max(0) as usize,
                ),
                (
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)? != 0,
                ),
            ))
        })
        .map_err(|error| format!("無法讀取人臉人物對應：{error}"))?;
    let mut map = HashMap::new();
    for row in rows {
        let (key, value) = row.map_err(|error| format!("無法讀取人臉人物對應：{error}"))?;
        map.insert(key, value);
    }
    Ok(map)
}

pub fn read_photo_named_people(
    connection: &Connection,
) -> Result<HashMap<String, Vec<String>>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT DISTINCT f.relative_path, p.name
             FROM face_embeddings f
             INNER JOIN person_clusters p ON p.id = f.person_id
             WHERE TRIM(p.name) != '' AND p.name NOT GLOB '人物 [0-9]*'
             ORDER BY p.is_vip DESC, p.name ASC",
        )
        .map_err(|error| format!("無法讀取照片人物名稱：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| format!("無法讀取照片人物名稱：{error}"))?;
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (path, name) = row.map_err(|error| format!("無法讀取照片人物名稱：{error}"))?;
        let list = map.entry(path).or_default();
        if !list.contains(&name) {
            list.push(name);
        }
    }
    Ok(map)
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
