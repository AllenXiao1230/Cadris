//! Portable collections have separate media and state locations. Only local SSDs
//! use the SQLite backend. A future remote media mount must keep its own binding.
use rusqlite::Connection;
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::Arc,
};
use unicode_normalization::UnicodeNormalization;

pub struct LibraryLocation {
    pub media: PathBuf,
    pub state: PathBuf,
}

impl LibraryLocation {
    pub fn local(root: &Path) -> Result<Self, String> {
        let media = root
            .canonicalize()
            .map_err(|e| format!("無法開啟圖庫資料夾：{e}"))?;
        if !media.is_dir() {
            return Err("請選擇圖庫資料夾".into());
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        require_local_volume(&media)?;
        #[cfg(windows)]
        {
            use std::path::{Component, Prefix};
            if let Some(Component::Prefix(p)) = media.components().next() {
                match p.kind() {
                    Prefix::UNC(..) | Prefix::VerbatimUNC(..) => {
                        return Err("請使用本機或外接磁碟圖庫，網路共享資料庫尚未支援".into())
                    }
                    Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                        use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetDriveTypeW};
                        let drive = [u16::from(d), 58, 92, 0];
                        // SAFETY: drive is a live null-terminated UTF-16 drive root.
                        if unsafe { GetDriveTypeW(PCWSTR(drive.as_ptr())) } == 4 {
                            return Err("請勿透過網路磁碟機直接開啟圖庫資料庫".into());
                        }
                    }
                    _ => {}
                }
            }
        }
        let state = media.join(".cadris");
        if let Err(e) = fs::create_dir(&state) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(format!("無法建立圖庫資料夾：{e}"));
            }
        }
        if !state
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_dir())
            || !state
                .canonicalize()
                .is_ok_and(|dir| dir.starts_with(&media))
        {
            return Err("拒絕使用連結或無效的圖庫資料夾".into());
        }
        Ok(Self { media, state })
    }

    pub fn lock(&self) -> Result<File, String> {
        let path = self.state.join("review.lock");
        if path
            .symlink_metadata()
            .is_ok_and(|m| !m.file_type().is_file())
        {
            return Err("圖庫鎖檔無效".into());
        }
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| format!("無法建立圖庫鎖：{e}"))?;
        fs2::FileExt::try_lock_exclusive(&f)
            .map_err(|e| format!("圖庫已由其他視窗使用或無法鎖定，請先關閉另一個圖庫視窗：{e}"))?;
        Ok(f)
    }
}

pub struct ActiveLibrary {
    pub root: PathBuf,
    pub jobs: Arc<()>,
    pub closing: bool,
}

pub fn backup_before_upgrade(db: &Connection, state: &Path, version: u32) -> Result<(), String> {
    let temp = tempfile::NamedTempFile::new_in(state).map_err(|e| e.to_string())?;
    db.backup(
        rusqlite::MAIN_DB,
        temp.path(),
        rusqlite::backup::NO_PROGRESS,
    )
    .map_err(|e| format!("升級前備份失敗，原圖庫未升級：{e}"))?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    let name = format!("before-v{version}-{}.sqlite", super::db::history_batch_id());
    super::paths::persist_named_temp_noclobber(temp, &state.join(name))
        .map_err(|e| format!("無法保存升級前備份：{e}"))
}

pub fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS portable_library(
        singleton INTEGER PRIMARY KEY CHECK(singleton=1),
        library_id TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 0, dirty INTEGER NOT NULL DEFAULT 0);
        INSERT OR IGNORE INTO portable_library(singleton,library_id) VALUES(1,lower(hex(randomblob(16))));
        CREATE TABLE IF NOT EXISTS portable_photos(
        relative_path TEXT PRIMARY KEY, photo_id TEXT NOT NULL UNIQUE, digest TEXT);
        INSERT OR IGNORE INTO portable_photos(relative_path,photo_id)
        SELECT relative_path,lower(hex(randomblob(16))) FROM library_photos;
        CREATE TABLE IF NOT EXISTS portable_resume(
        session_id TEXT PRIMARY KEY, photo_id TEXT, state_json TEXT NOT NULL, device TEXT NOT NULL);")
        .map_err(|e|format!("無法升級可攜式圖庫：{e}"))
}

pub fn mark_open(db: &Connection) -> Result<(), String> {
    let dirty: bool = db
        .query_row("SELECT dirty FROM portable_library", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if dirty {
        let check: String = db
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if check != "ok" {
            return Err("上次未正常關閉，圖庫檢查未通過。請保留原檔並從備份復原。".into());
        }
    }
    db.execute("UPDATE portable_library SET dirty=1", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn checkpoint(db: &Connection) -> Result<(), String> {
    let write_error = |e: rusqlite::Error| format!("無法寫回圖庫，請勿拔除磁碟：{e}");
    db.execute_batch("PRAGMA synchronous=FULL")
        .map_err(write_error)?;
    let tx = db.unchecked_transaction().map_err(write_error)?;
    tx.execute_batch(
        "UPDATE portable_library SET dirty=0, revision=revision+1;
         INSERT OR REPLACE INTO handoff_receipts
         SELECT revision,device,unixepoch() FROM portable_library CROSS JOIN session_options;",
    )
    .map_err(write_error)?;
    tx.commit().map_err(write_error)?;
    match db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
        r.get::<_, i64>(0)
    }) {
        Ok(0) => Ok(()),
        _ => Err("圖庫仍忙碌或寫回失敗，請勿拔除磁碟，稍後再試".into()),
    }
}

pub fn path_key(path: &str) -> String {
    path.nfc().collect::<String>().to_lowercase()
}

pub fn move_identity(db: &Connection, old: &str, new: &str) -> Result<(), String> {
    // An explicitly approved target can already have a provisional identity.
    db.execute("DELETE FROM portable_photos WHERE relative_path=?2 AND EXISTS(SELECT 1 FROM portable_photos WHERE relative_path=?1)",[old,new]).map_err(|e|e.to_string())?;
    db.execute(
        "UPDATE portable_photos SET relative_path=?2 WHERE relative_path=?1",
        [old, new],
    )
    .map_err(|e| e.to_string())?;
    db.execute(
        "UPDATE review_sessions SET active_path=?2 WHERE active_path=?1",
        [old, new],
    )
    .map_err(|e| e.to_string())?;
    db.execute(
        "UPDATE decision_history SET relative_path=?2 WHERE relative_path=?1",
        [old, new],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn photo_ids(db: &Connection) -> Result<std::collections::HashMap<String, String>, String> {
    let mut q = db
        .prepare("SELECT relative_path,photo_id FROM portable_photos")
        .map_err(|e| e.to_string())?;
    let rows = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<_>>()
        .map_err(|e| e.to_string())
}

pub fn validate_changed(
    db: &Connection,
    digests: &std::collections::HashMap<String, String>,
) -> Result<(), String> {
    let mut q = db
        .prepare(
            "SELECT EXISTS(SELECT 1 FROM portable_photos p JOIN decisions d USING(relative_path)
        WHERE p.relative_path=?1 AND p.digest IS NOT NULL AND p.digest!=?2)",
        )
        .map_err(|e| e.to_string())?;
    for (path, digest) in digests {
        if q.query_row([path, digest], |r| r.get::<_, bool>(0))
            .map_err(|e| e.to_string())?
        {
            return Err(format!(
                "同一路徑的照片內容已改變，為保留審片決定，請將新檔另行命名後重新掃描：{path}"
            ));
        }
    }
    Ok(())
}

// Never put the SQLite WAL on a known network share. NAS media will
// need a separate binding to a local or service-owned state directory.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn require_local_volume(path: &Path) -> Result<(), String> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let mut info = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: statfs initializes the entire output on success; path is NUL terminated.
    let info = unsafe {
        if libc::statfs(path.as_ptr(), info.as_mut_ptr()) != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        info.assume_init()
    };
    #[cfg(target_os = "macos")]
    let remote = info.f_flags & libc::MNT_LOCAL as u32 == 0;
    #[cfg(target_os = "linux")]
    // Linux magic.h: NFS, SMB, CIFS, SMB2.
    let remote = matches!(
        info.f_type as u32,
        0x6969 | 0x517b | 0xff534d42 | 0xfe534d42
    );
    if remote {
        return Err("網路共享圖庫尚未支援，請使用本機或外接磁碟".into());
    }
    Ok(())
}

/// Compare against the existing baseline; never learn a replacement on delivery.
pub fn verify_sources<'a>(
    db: &super::db::DbState,
    root: &Path,
    paths: impl IntoIterator<Item = &'a String>,
) -> Result<(), String> {
    let digests = db.with_manifest(root, |conn, _| {
        let mut q = conn
            .prepare("SELECT digest FROM portable_photos WHERE relative_path=?1")
            .map_err(|e| e.to_string())?;
        paths
            .into_iter()
            .map(|p| {
                q.query_row([p], |r| r.get::<_, String>(0))
                    .map(|d| (p, d))
                    .map_err(|_| format!("{p} 缺少來源摘要，請先重新掃描"))
            })
            .collect::<Result<Vec<_>, _>>()
    })?;
    for (path, expected) in digests {
        let source = super::paths::library_photo_path(root, path)?;
        if super::paths::file_blake3_hex(&source)? != expected {
            return Err(format!("{path} 來源已變更，請保留原檔並重新掃描"));
        }
    }
    Ok(())
}
