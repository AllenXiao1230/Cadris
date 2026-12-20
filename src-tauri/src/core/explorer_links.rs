use super::{DbState, DeliveryResult, Entry};
use crate::core::paths::{ensure_destination_parent, file_blake3_hex};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
};

const DIRECTORY: &str = "Cadris 已審";
const KEEP: &str = "保留";
const REJECT: &str = "淘汰";
type Links = BTreeMap<(String, String), String>;

struct Apartment {
    initialized_here: bool,
}
impl Apartment {
    fn enter() -> Result<Self, String> {
        // SAFETY: a Tauri worker may already have initialized a different COM
        // apartment. Balance only our own successful initialization in Drop.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr != RPC_E_CHANGED_MODE {
            hr.ok().map_err(|e| e.to_string())?;
        }
        Ok(Self {
            initialized_here: hr.is_ok(),
        })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the apartment stays on the thread which initialized it.
        if self.initialized_here {
            unsafe { CoUninitialize() }
        }
    }
}

pub fn output(db: &DbState, root: &Path) -> Result<PathBuf, String> {
    db.with_manifest(root, |_, _| Ok(()))?;
    if !root
        .join(DIRECTORY)
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_dir())
    {
        return Err("找不到捷徑資料夾，請重新同步。".into());
    }
    prepare_output(root)
}

fn prepare_output(root: &Path) -> Result<PathBuf, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    ensure_destination_parent(&root, Path::new(DIRECTORY))
}

fn shortcut_name(entry: &Entry, target: &Path) -> String {
    let color = match entry.color.as_str() {
        "red" => "紅色",
        "yellow" => "黃色",
        "blue" => "藍色",
        "purple" => "紫色",
        _ => "無色標",
    };
    let stars = if entry.rating == 0 {
        "未評星".to_string()
    } else {
        format!("{}星", entry.rating)
    };
    let filename = target.file_name().unwrap_or_default().to_string_lossy();
    let display = filename.chars().take(90).collect::<String>();
    let key = blake3::hash(target.to_string_lossy().as_bytes()).to_hex();
    format!("{display} · {stars} · {color} · {}.lnk", &key[..12])
}

fn prepare_link(target: &Path, link: &Path) -> Result<(tempfile::TempPath, String), String> {
    let tmp = tempfile::Builder::new()
        .prefix(".cadris-")
        .suffix(".lnk")
        .tempfile_in(link.parent().ok_or("捷徑位置無效")?)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    let wide =
        |p: &Path| HSTRING::from(crate::commands::tools::windows_display_path(p).as_os_str());
    let create = || -> windows::core::Result<()> {
        // SAFETY: COM is initialized on this worker. Only the checked library media
        // is used as a target. No arguments or shell command are supplied.
        unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell.SetPath(&wide(target))?;
            shell.SetRelativePath(&wide(link), 0)?;
            let persist: IPersistFile = shell.cast()?;
            persist.Save(&wide(&tmp), true)?;
        }
        Ok(())
    };
    create().map_err(|e| format!("無法建立捷徑：{e}"))?;
    let digest = file_blake3_hex(&tmp)?;
    Ok((tmp, digest))
}

fn load_links(db: &DbState, root: &Path) -> Result<Links, String> {
    db.with_manifest(root, |conn, _| {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS explorer_links(
            folder TEXT NOT NULL, name TEXT NOT NULL, digest TEXT NOT NULL,
            PRIMARY KEY(folder,name))",
        )
        .map_err(|e| e.to_string())?;
        let mut query = conn
            .prepare("SELECT folder,name,digest FROM explorer_links")
            .map_err(|e| e.to_string())?;
        let rows = query
            .query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())
    })
}

// Return false for a missing shortcut. A foreign or edited file is never replaced.
fn owned(path: &Path, known: Option<&String>) -> Result<bool, String> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Ok(meta) if meta.file_type().is_file() && meta.len() <= 1024 * 1024 => {
            if let Some(expected) = known {
                if &file_blake3_hex(path)? == expected {
                    return Ok(true);
                }
            }
            Err("同名捷徑非本程式建立或已被修改，已保留".into())
        }
        _ => Err("無法驗證捷徑，已保留".into()),
    }
}

fn group_dir(base: &Path, group: &str) -> Result<PathBuf, String> {
    if !matches!(group, KEEP | REJECT) {
        return Err("無效的捷徑分類".into());
    }
    ensure_destination_parent(base, Path::new(group))
}

fn validate_name(name: &str) -> Result<(), String> {
    let valid_suffix = name
        .strip_suffix(".lnk")
        .and_then(|s| s.rsplit_once(" · "))
        .is_some_and(|(_, key)| key.len() == 12 && key.bytes().all(|b| b.is_ascii_hexdigit()));
    if !valid_suffix || name.contains(['/', '\\', ':', '\0']) {
        return Err("捷徑名稱無效".into());
    }
    Ok(())
}

pub(super) fn differences(
    db: &DbState,
    root: &Path,
    entries: &[Entry],
) -> Result<Vec<super::Diff>, String> {
    use super::Diff;
    let mut previous = load_links(db, root)?;
    let mut rows = Vec::new();
    let inspect = |group: &str, name: &str, known: Option<&String>| -> Result<bool, String> {
        if !matches!(group, KEEP | REJECT) {
            return Err("無效捷徑分類".into());
        }
        validate_name(name)?;
        let mut path = root.canonicalize().map_err(|e| e.to_string())?;
        for part in [DIRECTORY, group] {
            path.push(part);
            match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Ok(meta)
                    if meta.file_type().is_dir()
                        && path.canonicalize().is_ok_and(|p| p == path) => {}
                _ => return Err("無法核對捷徑資料夾".into()),
            }
        }
        owned(&path.join(name), known)
    };
    let mut additions = BTreeMap::new();
    let mut incomplete = false;
    for item in entries {
        let target = match item.source(root) {
            Ok(v) => v,
            Err(detail) => {
                incomplete = true;
                rows.push(Diff {
                    path: item.relative.clone(),
                    action: "不可用",
                    detail,
                });
                continue;
            }
        };
        let group = if item.decision == "keep" {
            KEEP
        } else {
            REJECT
        };
        let name = shortcut_name(item, &target);
        let old = previous.remove(&(group.to_owned(), name.clone()));
        let mut detail = format!("{group}/{name}");
        let action = match inspect(group, &name, old.as_ref()) {
            Ok(true) => "無需更新",
            Ok(false) => {
                if let Some((_, key)) = name.rsplit_once(" · ") {
                    additions.insert(key.to_string(), rows.len());
                }
                "新增"
            }
            Err(e) => {
                incomplete = true;
                detail.push_str(&e);
                "衝突"
            }
        };
        rows.push(Diff {
            path: item.relative.clone(),
            action,
            detail,
        });
    }
    for ((group, name), hash) in previous {
        let path = format!("{group}/{name}");
        let (action, detail) = match inspect(&group, &name, Some(&hash)) {
            Err(e) => ("衝突", e),
            Ok(false) => ("無需更新", "舊捷徑已不存在".into()),
            Ok(true) if incomplete => ("不可用", "部分項目無法核對，暫不清除".into()),
            Ok(true) => {
                if let Some(index) = name
                    .rsplit_once(" · ")
                    .and_then(|(_, k)| additions.remove(k))
                {
                    let row = &mut rows[index];
                    row.action = "變更";
                    row.detail = format!("{path} → {}", row.detail);
                    continue;
                }
                ("移除", "舊捷徑".into())
            }
        };
        rows.push(Diff {
            path,
            action,
            detail,
        });
    }
    Ok(rows)
}

pub(super) fn publish(
    db: &DbState,
    root: &Path,
    entries: &[Entry],
) -> Result<DeliveryResult, String> {
    let _apartment = Apartment::enter()?;
    let mut previous = load_links(db, root)?;
    let mut result = DeliveryResult::default();
    if entries.is_empty() && previous.is_empty() {
        return Ok(result);
    }
    let base = prepare_output(root)?;
    for group in [KEEP, REJECT] {
        group_dir(&base, group)?;
    }
    for item in entries {
        // Check the active manifest identity before writing to a removable drive.
        db.with_manifest(root, |_, _| Ok(()))?;
        let mut sync = || -> Result<bool, String> {
            let target = item.source(root)?;
            let group = if item.decision == "keep" {
                KEEP
            } else {
                REJECT
            };
            let name = shortcut_name(item, &target);
            let old = previous.remove(&(group.to_owned(), name.clone()));
            let link = group_dir(&base, group)?.join(&name);
            if owned(&link, old.as_ref())? {
                return Ok(false);
            }
            let (tmp, hash) = prepare_link(&target, &link)?;
            // Journal the expected digest first. Missing links are safe to retry.

            db.with_manifest(root, |conn, _| {
                conn.execute(
                    "INSERT OR REPLACE INTO explorer_links(folder,name,digest) VALUES(?1,?2,?3)",
                    [group, &name, &hash],
                )
                .map_err(|e| e.to_string())?;
                Ok(())
            })?;
            crate::core::paths::persist_temp_path_noclobber(tmp, &link)
                .map(|_| true)
                .map_err(|e| format!("未覆寫既有檔案：{e}"))
        };
        match sync() {
            Ok(true) => result.synced += 1,
            Ok(false) => {}
            Err(e) => result.failure(&item.relative, e),
        }
    }
    // Never prune the previous selection after an incomplete pass.
    if result.failed > 0 {
        return Ok(result);
    }
    for ((group, name), hash) in previous {
        db.with_manifest(root, |_, _| Ok(()))?;
        let cleanup = || -> Result<bool, String> {
            validate_name(&name)?;
            let path = group_dir(&base, &group)?.join(&name);
            let exists = owned(&path, Some(&hash))?;
            if exists {
                fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
            db.with_manifest(root, |conn, _| {
                conn.execute(
                    "DELETE FROM explorer_links WHERE folder=?1 AND name=?2",
                    [&group, &name],
                )
                .map_err(|e| e.to_string())?;
                Ok(())
            })?;
            Ok(exists)
        };
        match cleanup() {
            Ok(true) => result.removed += 1,
            Ok(false) => {}
            Err(e) => result.failure(&name, e),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::STGM_READ;
    fn target(link: &Path) -> PathBuf {
        let _com = Apartment::enter().unwrap();
        let mut buf = [0; 1024];
        // SAFETY: the link is generated in this test, COM is live and GetPath
        // receives a writable buffer. Reading the link never executes it.
        unsafe {
            let shell: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let persist: IPersistFile = shell.cast().unwrap();
            persist
                .Load(
                    &HSTRING::from(crate::commands::tools::windows_display_path(link).as_os_str()),
                    STGM_READ,
                )
                .unwrap();
            shell.GetPath(&mut buf, std::ptr::null_mut(), 0).unwrap();
        }
        let end = buf.iter().position(|v| *v == 0).unwrap();
        PathBuf::from(String::from_utf16(&buf[..end]).unwrap())
            .canonicalize()
            .unwrap()
    }

    #[test]
    fn explorer_delivery_round_trip() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let db = DbState::default().begin_scan(root).unwrap();
        let mut items = vec![];
        for dir in ["甲", "乙"] {
            fs::create_dir(root.join(dir)).unwrap();
            let relative = format!("{dir}/照片 & 01.ARW");
            let path = root.join(&relative);
            fs::write(&path, b"raw").unwrap();
            items.push(Entry {
                digest: Some(file_blake3_hex(&path).unwrap()),
                relative,
                decision: "keep".into(),
                rating: 5,
                color: "red".into(),
                size: 3,
                modified: crate::core::paths::modified_at(&path.metadata().unwrap()),
            });
        }
        let result = publish(&db, root, &items).unwrap();
        assert_eq!(result.synced, 2, "{:?}", result.issues);
        let keep = root.join(DIRECTORY).join(KEEP);
        let reject = root.join(DIRECTORY).join(REJECT);
        assert!(reject.is_dir());
        for item in &items {
            let path = item.source(root).unwrap();
            let link = keep.join(shortcut_name(item, &path));
            assert!(link.to_string_lossy().contains("5星 · 紅色"));
            assert_eq!(target(&link), path);
        }
        assert_eq!(publish(&db, root, &items).unwrap().synced, 0);
        assert_eq!(fs::read_dir(&keep).unwrap().count(), 2);
        // A missing target should leave even the obsolete shortcuts untouched.
        let original = items[0].relative.clone();
        items[0].relative = "missing.ARW".into();
        let partial = publish(&db, root, &items[..1]).unwrap();
        assert_eq!((partial.failed, partial.removed), (1, 0));
        assert_eq!(fs::read_dir(&keep).unwrap().count(), 2);
        items[0].relative = original;
        let foreign = keep.join("自己加入.lnk");
        fs::write(&foreign, b"mine").unwrap();
        items[0].decision = "reject".into();
        items[0].rating = 1;
        items[0].color = "purple".into();
        let result = publish(&db, root, &items).unwrap();
        assert_eq!((result.synced, result.removed), (1, 1));
        let path = items[0].source(root).unwrap();
        let edited = reject.join(shortcut_name(&items[0], &path));
        assert!(edited.to_string_lossy().contains("1星 · 紫色"));
        assert_eq!(target(&edited), path);
        fs::write(&edited, b"custom").unwrap();
        assert_eq!(publish(&db, root, &items).unwrap().failed, 1);
        let result = publish(&db, root, &[]).unwrap();
        assert_eq!((result.removed, result.failed), (1, 1));
        assert_eq!(fs::read(&foreign).unwrap(), b"mine");
        assert_eq!(fs::read(&edited).unwrap(), b"custom");
        assert_eq!(fs::read(path).unwrap(), b"raw");
    }
}
