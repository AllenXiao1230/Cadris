use crate::core::ingest::types::IngestVolume;
use std::path::{Path, PathBuf};

fn has_camera_folder(root: &Path) -> bool {
    root.join("DCIM").is_dir()
        || root.join("PRIVATE").is_dir()
        || root.join("AVCHD").is_dir()
        || root.join("MP_ROOT").is_dir()
}

fn volume_space(path: &Path) -> (u64, u64) {
    let total = fs2::total_space(path).unwrap_or(0);
    let free = fs2::available_space(path).unwrap_or(0);
    (total, free)
}

#[cfg(target_os = "windows")]
pub fn list_removable_volumes() -> Vec<IngestVolume> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    let mask = unsafe { GetLogicalDrives() };
    let system_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_ascii_uppercase();
    let mut volumes = Vec::new();

    for bit in 0..26_u32 {
        if (mask & (1 << bit)) == 0 {
            continue;
        }
        let letter = (b'A' + bit as u8) as char;
        let drive_prefix = format!("{letter}:");
        let root_str = format!("{letter}:\\");
        let wide: Vec<u16> = OsStr::new(&root_str)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let drive_type = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        let is_removable = drive_type == DRIVE_REMOVABLE;
        let is_non_system_fixed = drive_type == DRIVE_FIXED && drive_prefix != system_drive;
        if !is_removable && !is_non_system_fixed {
            continue;
        }

        let root_path = PathBuf::from(&root_str);
        let has_dcim = has_camera_folder(&root_path);
        // Only surface fixed drives when they look like a camera card reader (e.g., CFexpress Thunderbolt reader with DCIM).
        if !is_removable && !has_dcim {
            continue;
        }

        let (total_bytes, free_bytes) = volume_space(&root_path);
        if total_bytes == 0 {
            continue;
        }

        let mut name_buf = [0u16; 261];
        let mut serial = 0;
        let label = unsafe {
            GetVolumeInformationW(
                PCWSTR(wide.as_ptr()),
                Some(&mut name_buf),
                Some(&mut serial),
                None,
                None,
                None,
            )
            .ok()
            .map(|_| {
                let len = name_buf
                    .iter()
                    .position(|&ch| ch == 0)
                    .unwrap_or(name_buf.len());
                String::from_utf16_lossy(&name_buf[..len])
                    .trim()
                    .to_string()
            })
            .filter(|text| !text.is_empty())
        };
        let display_name = match label {
            Some(vol_label) => format!("{vol_label} ({drive_prefix})"),
            None => format!("記憶卡 ({drive_prefix})"),
        };

        volumes.push(IngestVolume {
            id: format!("vol:{drive_prefix}:{serial}"),
            name: display_name,
            path: root_str,
            removable: is_removable && serial != 0,
            has_dcim,
            total_bytes,
            free_bytes,
        });
    }

    volumes.sort_by(|a, b| {
        b.has_dcim
            .cmp(&a.has_dcim)
            .then_with(|| b.removable.cmp(&a.removable))
            .then_with(|| a.path.cmp(&b.path))
    });
    volumes
}

#[cfg(target_os = "macos")]
pub fn list_removable_volumes() -> Vec<IngestVolume> {
    let volumes_dir = Path::new("/Volumes");
    let Ok(entries) = std::fs::read_dir(volumes_dir) else {
        return Vec::new();
    };
    let mut volumes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        // Skip symlinks (macOS puts a symlink to `/` inside `/Volumes/`).
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let (total_bytes, free_bytes) = volume_space(&path);
        if total_bytes == 0 {
            continue;
        }
        let has_dcim = has_camera_folder(&path);
        let path_str = path.to_string_lossy().into_owned();
        volumes.push(IngestVolume {
            id: format!(
                "vol:{path_str}:{}:{}",
                std::os::unix::fs::MetadataExt::dev(&meta),
                std::os::unix::fs::MetadataExt::ino(&meta)
            ),
            name,
            path: path_str,
            removable: true,
            has_dcim,
            total_bytes,
            free_bytes,
        });
    }
    volumes.sort_by(|a, b| {
        b.has_dcim
            .cmp(&a.has_dcim)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    volumes
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn list_removable_volumes() -> Vec<IngestVolume> {
    let mut roots = Vec::new();
    if let Ok(user) = std::env::var("USER") {
        roots.push(PathBuf::from(format!("/media/{user}")));
        roots.push(PathBuf::from(format!("/run/media/{user}")));
    }
    roots.push(PathBuf::from("/mnt"));

    let mut volumes = Vec::new();
    for base in roots {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            let (total_bytes, free_bytes) = volume_space(&path);
            if total_bytes == 0 {
                continue;
            }
            let has_dcim = has_camera_folder(&path);
            let name = entry.file_name().to_string_lossy().into_owned();
            let path_str = path.to_string_lossy().into_owned();
            volumes.push(IngestVolume {
                id: format!(
                    "vol:{path_str}:{}:{}",
                    std::os::unix::fs::MetadataExt::dev(&meta),
                    std::os::unix::fs::MetadataExt::ino(&meta)
                ),
                name,
                path: path_str,
                removable: true,
                has_dcim,
                total_bytes,
                free_bytes,
            });
        }
    }
    volumes.sort_by(|a, b| {
        b.has_dcim
            .cmp(&a.has_dcim)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    volumes
}

#[cfg(target_os = "windows")]
pub fn eject_volume(volume_path: &str) -> Result<String, String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, GetDriveTypeW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::Win32::System::Ioctl::{
        FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA,
        IOCTL_STORAGE_MEDIA_REMOVAL,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    const DRIVE_REMOVABLE: u32 = 2;
    const GENERIC_READ_FLAG: u32 = 0x8000_0000;
    const GENERIC_WRITE_FLAG: u32 = 0x4000_0000;

    let trimmed = volume_path.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return Err("僅支援退除有效的磁碟機代號（例如 E:\\）".into());
    }
    let letter = (bytes[0] as char).to_ascii_uppercase();
    let root_str = format!("{letter}:\\");
    let root_wide: Vec<u16> = OsStr::new(&root_str)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let drive_type = unsafe { GetDriveTypeW(PCWSTR(root_wide.as_ptr())) };
    if drive_type != DRIVE_REMOVABLE {
        return Err(format!(
            "磁碟 {letter}: 不是系統標記的可卸除記憶卡，請透過 Windows 工作列安全移除硬體"
        ));
    }

    let device_str = format!("\\\\.\\{letter}:");
    let device_wide: Vec<u16> = OsStr::new(&device_str)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let handle = unsafe {
        CreateFileW(
            PCWSTR(device_wide.as_ptr()),
            GENERIC_READ_FLAG | GENERIC_WRITE_FLAG,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .map_err(|error| format!("無法鎖定記憶卡 {letter}:（可能仍有其他程式佔用）：{error}"))?;

    let result = (|| -> Result<(), String> {
        let mut returned = 0u32;
        unsafe {
            DeviceIoControl(
                handle,
                FSCTL_LOCK_VOLUME,
                None,
                0,
                None,
                0,
                Some(&mut returned),
                None,
            )
            .map_err(|_| format!("記憶卡 {letter}: 正被其他程式使用，無法安全鎖定"))?;

            let _ = DeviceIoControl(
                handle,
                FSCTL_DISMOUNT_VOLUME,
                None,
                0,
                None,
                0,
                Some(&mut returned),
                None,
            );

            let prevent_removal: u8 = 0;
            let _ = DeviceIoControl(
                handle,
                IOCTL_STORAGE_MEDIA_REMOVAL,
                Some(&prevent_removal as *const u8 as *const core::ffi::c_void),
                1,
                None,
                0,
                Some(&mut returned),
                None,
            );

            DeviceIoControl(
                handle,
                IOCTL_STORAGE_EJECT_MEDIA,
                None,
                0,
                None,
                0,
                Some(&mut returned),
                None,
            )
            .map_err(|error| format!("送出安全退卡指令失敗（{error}）"))?;
        }
        Ok(())
    })();

    unsafe {
        let _ = CloseHandle(handle);
    }

    result?;
    Ok(format!("已安全退出記憶卡 {letter}:"))
}

#[cfg(target_os = "macos")]
pub fn eject_volume(volume_path: &str) -> Result<String, String> {
    let path = PathBuf::from(volume_path.trim());
    let canonical = std::fs::canonicalize(&path)
        .map_err(|_| "找不到指定的記憶卡掛載點，可能已退出".to_string())?;
    let volumes_root = Path::new("/Volumes");
    if canonical.parent() != Some(volumes_root) {
        return Err("為確保系統安全，僅允許退出位於 /Volumes/ 下的外接記憶卡".into());
    }
    let output = std::process::Command::new("/usr/sbin/diskutil")
        .arg("eject")
        .arg(&canonical)
        .output()
        .map_err(|error| format!("執行安全退出失敗：{error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "記憶卡可能正被其他程式佔用，無法安全退出".into()
        } else {
            format!("安全退出失敗：{stderr}")
        });
    }
    Ok(format!(
        "已安全退出 {}",
        canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("記憶卡")
    ))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn eject_volume(volume_path: &str) -> Result<String, String> {
    let path = PathBuf::from(volume_path.trim());
    let canonical = std::fs::canonicalize(&path)
        .map_err(|_| "找不到指定的記憶卡掛載點，可能已退出".to_string())?;
    let is_valid_mount = (canonical.starts_with("/media") && canonical.components().count() >= 3)
        || (canonical.starts_with("/run/media") && canonical.components().count() >= 4);
    if !is_valid_mount {
        return Err("僅允許卸載位於 /media 或 /run/media 下的外接記憶卡掛載點".into());
    }
    let output = std::process::Command::new("/usr/bin/umount")
        .arg(&canonical)
        .output()
        .map_err(|error| format!("執行安全卸載失敗：{error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("安全卸載失敗：{stderr}"));
    }
    Ok("已安全退出記憶卡".into())
}

pub fn check_volume(id: &str, path: &Path) -> Result<(), String> {
    if id.starts_with("vol:")
        && !list_removable_volumes()
            .iter()
            .any(|v| v.id == id && Path::new(&v.path) == path)
    {
        return Err("記憶卡已移除或更換，請重新掃描".into());
    }
    Ok(())
}
