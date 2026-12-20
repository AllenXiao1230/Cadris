use crate::{
    commands::run_blocking,
    core::{
        db::DbState,
        delivery,
        export::{
            import_external_decisions_impl, read_export_rows, read_xmp_rows,
            sync_inplace_xmp_sidecars, write_export_rows,
        },
        midi::MidiState,
        paths::{cache_directory, library_photo_path},
        proofing::export_proofing_pack_impl,
        protocol::{clear_preview_sources, evict_preview_paths, PreviewState},
        replies,
        secondary::{
            close_secondary_window, is_secondary_window_open, open_secondary_window,
            sync_secondary_window, SecondaryDisplayManager,
        },
        sync::{flush_native_sync_queue_detached, read_native_sync_status},
        thumbnails::{
            cache_status_from_disk, prune_thumbnail_cache_to_limit, scan_cache_directory,
        },
        updater::{check_latest_release, install_signed_update, validate_release_url},
    },
    models::{
        AppUpdateInfo, CacheStatus, CopyPicksRequest, CopyPicksResult, ExportRequest,
        ImportDecisionsResult, MidiPortInfo, NativeSyncStatus, ProofingPackRequest,
        ProofingPackResult, SecondaryDisplayState, XmpSyncResult,
    },
};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    process::Command,
};
use tauri::{AppHandle, State};

const MAX_REPORT_BYTES: usize = 16 * 1024 * 1024;

#[cfg(target_os = "windows")]
pub(crate) fn windows_display_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

#[cfg(target_os = "windows")]
fn windows_shell_open(target: &std::ffi::OsStr) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::{w, PCWSTR},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let wide: Vec<u16> = target.encode_wide().chain(std::iter::once(0)).collect();
    // ShellExecuteW bypasses cmd.exe entirely, preventing shell metacharacter injection (&, |, ^, %).
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR::from_raw(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (result.0 as isize) <= 32 {
        return Err(format!(
            "系統無法開啟目標項目（ShellExecuteW 錯誤碼 {}）",
            result.0 as isize
        ));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn windows_reveal_in_explorer(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::RPC_E_CHANGED_MODE,
            System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
        },
    };
    let display = windows_display_path(path);
    let wide: Vec<u16> = display
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let should_uninit = hr.is_ok();
    if hr.is_err() && hr != RPC_E_CHANGED_MODE {
        return Err(format!("無法初始化檔案總管介面（0x{:08x}）", hr.0 as u32));
    }
    let result = (|| -> Result<(), String> {
        let pidl = unsafe { ILCreateFromPathW(PCWSTR::from_raw(wide.as_ptr())) };
        if pidl.is_null() {
            return Err("無法定位檔案路徑".into());
        }
        let open_result = unsafe { SHOpenFolderAndSelectItems(pidl, None, 0) };
        unsafe { ILFree(Some(pidl)) };
        open_result.map_err(|error| format!("無法在檔案總管顯示檔案：{error}"))
    })();
    if should_uninit {
        unsafe { CoUninitialize() };
    }
    result
}

pub(crate) fn validate_external_editor(editor_path: &str) -> Result<PathBuf, String> {
    if editor_path.contains('\0') || editor_path.chars().any(char::is_control) {
        return Err("外部編輯器路徑無效，請在設定中重新選擇".into());
    }
    let raw = Path::new(editor_path);
    if !raw.is_absolute() {
        return Err("外部編輯器必須為完整路徑，請在設定中重新選擇".into());
    }
    let canonical = fs::canonicalize(raw)
        .map_err(|_| "找不到指定的外部編輯器，請在設定中重新選擇".to_string())?;
    let meta = fs::metadata(&canonical)
        .map_err(|_| "找不到指定的外部編輯器，請在設定中重新選擇".to_string())?;
    #[cfg(target_os = "macos")]
    {
        let is_app_bundle = meta.is_dir()
            && canonical
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
        if !meta.is_file() && !is_app_bundle {
            return Err("指定的外部編輯器不是可執行檔或 .app 應用程式".into());
        }
        Ok(canonical)
    }
    #[cfg(not(target_os = "macos"))]
    {
        if !meta.is_file() {
            return Err("指定的外部編輯器必須為可執行檔案".into());
        }
        #[cfg(target_os = "windows")]
        {
            Ok(windows_display_path(&canonical))
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(canonical)
        }
    }
}

pub(crate) fn export_report_file_impl(destination: &str, content: &str) -> Result<(), String> {
    let trimmed = destination.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("無效的報告檔案路徑".into());
    }
    if content.len() > MAX_REPORT_BYTES {
        return Err("報告內容超出上限（16 MB），無法匯出".into());
    }
    let dest = PathBuf::from(trimmed);
    if dest
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("報告檔案路徑不得包含上層目錄跳脫".into());
    }
    let ext = dest
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase());
    if !matches!(ext.as_deref(), Some("md" | "json" | "txt")) {
        return Err("報告檔案僅支援 .md、.json 或 .txt 格式".into());
    }
    if let Ok(meta) = fs::symlink_metadata(&dest) {
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err("拒絕覆寫符號連結或非一般檔案".into());
        }
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| format!("無法建立報告資料夾：{error}"))?;
        }
    }
    let file_name = dest
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "無效的報告檔案名稱".to_string())?;
    let temp = dest.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
    let _ = fs::remove_file(&temp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|error| format!("無法建立暫存報告檔：{error}"))?;
    if let Err(error) = file
        .write_all(content.as_bytes())
        .and_then(|_| file.flush())
    {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(format!("無法寫入審片報告：{error}"));
    }
    drop(file);
    fs::rename(&temp, &dest).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("無法儲存審片報告：{error}")
    })
}

#[tauri::command]
pub async fn export_decisions(
    db: State<'_, DbState>,
    root: String,
    request: ExportRequest,
) -> Result<(), String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let rows = db.with_manifest(Path::new(&root), |connection, _| {
            read_export_rows(connection, None)
        })?;
        write_export_rows(rows, request)
    })
    .await
}

#[tauri::command]
pub async fn copy_picks_to_folder(
    db: State<'_, DbState>,
    app: AppHandle,
    root: String,
    request: CopyPicksRequest,
) -> Result<CopyPicksResult, String> {
    let task = db.task(Path::new(&root))?;
    run_blocking(move || delivery::copy(&task, Path::new(&root), request, Some(&app))).await
}

#[tauri::command]
pub async fn sync_xmp_sidecars(
    db: State<'_, DbState>,
    root: String,
    relative_paths: Option<Vec<String>>,
    include_named_people: Option<bool>,
) -> Result<XmpSyncResult, String> {
    let db = db.task(std::path::Path::new(&root))?;
    let include_people = include_named_people.unwrap_or(false);
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        static XMP_WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _writer = XMP_WRITER.lock().map_err(|_| "XMP 寫入狀態無法使用")?;
        let rows = db.with_manifest(&root_path, |connection, _| {
            read_xmp_rows(connection, relative_paths.as_deref(), include_people)
        })?;
        crate::core::portable::verify_sources(
            &db,
            &root_path,
            rows.iter()
                .filter(|r| {
                    relative_paths.is_some()
                        || r.decision != "unreviewed"
                        || r.rating > 0
                        || r.color_label != "none"
                        || !r.note.is_empty()
                        || !r.keywords.is_empty()
                        || r.iptc != crate::models::PhotoIptc::default()
                })
                .map(|r| &r.relative_path),
        )?;
        sync_inplace_xmp_sidecars(&root_path, rows, relative_paths.is_some())
    })
    .await
}

#[tauri::command]
pub async fn list_midi_ports(
    midi_state: State<'_, MidiState>,
) -> Result<Vec<MidiPortInfo>, String> {
    let midi_state = midi_state.inner().clone();
    run_blocking(move || midi_state.list_ports()).await
}

#[tauri::command]
pub async fn connect_midi_port(
    app: AppHandle,
    midi_state: State<'_, MidiState>,
    port_name: String,
) -> Result<String, String> {
    let midi_state = midi_state.inner().clone();
    run_blocking(move || midi_state.connect(app, &port_name)).await
}

#[tauri::command]
pub async fn disconnect_midi_port(midi_state: State<'_, MidiState>) -> Result<(), String> {
    let midi_state = midi_state.inner().clone();
    run_blocking(move || {
        midi_state.disconnect();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn connected_midi_port(
    midi_state: State<'_, MidiState>,
) -> Result<Option<String>, String> {
    let midi_state = midi_state.inner().clone();
    run_blocking(move || Ok(midi_state.connected_port_name())).await
}

#[tauri::command]
pub async fn import_external_decisions(
    db: State<'_, DbState>,
    root: String,
    source: String,
    json_path: Option<String>,
    only_unreviewed: bool,
) -> Result<ImportDecisionsResult, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        let json_path_buf = json_path.map(PathBuf::from);
        db.with_manifest(&root_path, |connection, _| {
            import_external_decisions_impl(
                connection,
                &root_path,
                &source,
                json_path_buf.as_deref(),
                only_unreviewed,
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn reveal_in_file_manager(root: String, relative_path: String) -> Result<(), String> {
    run_blocking(move || {
        let path = library_photo_path(Path::new(&root), &relative_path)?;
        #[cfg(target_os = "macos")]
        {
            Command::new("/usr/bin/open")
                .arg("-R")
                .arg(&path)
                .status()
                .map_err(|error| format!("無法在 Finder 顯示檔案：{error}"))?;
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            windows_reveal_in_explorer(&path)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let parent = path.parent().unwrap_or(Path::new(&root));
            Command::new("xdg-open")
                .arg(parent)
                .status()
                .map_err(|error| format!("無法開啟檔案管理員：{error}"))?;
            Ok(())
        }
    })
    .await
}

#[tauri::command]
pub async fn open_in_external_editor(
    root: String,
    relative_path: String,
    editor_path: Option<String>,
) -> Result<(), String> {
    run_blocking(move || {
        let path = library_photo_path(Path::new(&root), &relative_path)?;
        let editor = match editor_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(raw) => Some(validate_external_editor(raw)?),
            None => None,
        };
        #[cfg(target_os = "macos")]
        {
            let mut cmd = Command::new("/usr/bin/open");
            if let Some(app_path) = editor {
                cmd.arg("-a").arg(app_path);
            }
            cmd.arg(&path)
                .status()
                .map_err(|error| format!("無法以外部編輯器開啟照片：{error}"))?;
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            let display_photo = windows_display_path(&path);
            if let Some(app_path) = editor {
                Command::new(app_path)
                    .arg(&display_photo)
                    .spawn()
                    .map_err(|error| format!("無法以外部編輯器開啟照片：{error}"))?;
                Ok(())
            } else {
                windows_shell_open(display_photo.as_os_str())
                    .map_err(|error| format!("無法以系統預設程式開啟照片：{error}"))
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            match editor {
                Some(program) => Command::new(program)
                    .arg(&path)
                    .spawn()
                    .map_err(|error| format!("無法以外部編輯器開啟照片：{error}"))?,
                None => Command::new("xdg-open")
                    .arg(&path)
                    .spawn()
                    .map_err(|error| format!("無法以外部編輯器開啟照片：{error}"))?,
            };
            Ok(())
        }
    })
    .await
}

#[tauri::command]
pub async fn sync_reviewed_items(
    db: State<'_, DbState>,
    root: String,
    keep: usize,
    reject: usize,
) -> Result<crate::core::review_delivery::DeliveryResult, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || crate::core::review_delivery::deliver(&db, Path::new(&root), keep, reject))
        .await
}

#[tauri::command]
pub fn open_reviewed_folder(db: State<'_, DbState>, root: String) -> Result<(), String> {
    let _task = db.task(Path::new(&root))?;
    #[cfg(windows)]
    {
        let folder = crate::core::review_delivery::explorer::output(&_task, Path::new(&root))?;
        windows_shell_open(windows_display_path(&folder).as_os_str())
    }
    #[cfg(not(windows))]
    Err("捷徑資料夾僅適用於 Windows。".into())
}

#[tauri::command]
pub async fn native_sync_status(
    db: State<'_, DbState>,
    root: String,
) -> Result<NativeSyncStatus, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        db.with_manifest(Path::new(&root), |connection, _| {
            read_native_sync_status(connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn retry_native_sync(
    db: State<'_, DbState>,
    root: String,
) -> Result<NativeSyncStatus, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        db.with_manifest(&root_path, |connection, _| {
            connection
                .execute(
                    "UPDATE native_sync_queue SET attempts = 0, last_error = NULL",
                    [],
                )
                .map_err(|error| format!("無法重設 Finder 同步佇列：{error}"))?;
            Ok(())
        })?;
        flush_native_sync_queue_detached(&db, &root_path, 512, true)?;
        db.with_manifest(&root_path, |connection, _| {
            read_native_sync_status(connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn repair_native_sync(
    db: State<'_, DbState>,
    root: String,
) -> Result<NativeSyncStatus, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root_path = PathBuf::from(&root);
        if cfg!(target_os = "macos") {
            db.with_manifest(&root_path, |connection, _| {
                connection
                    .execute(
                        "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                         SELECT relative_path, decision, color_label, unixepoch(), 0, NULL FROM decisions
                         ON CONFLICT(relative_path) DO UPDATE SET decision = excluded.decision, color_label = excluded.color_label, queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                        [],
                    )
                    .map_err(|error| format!("無法重建 Finder 同步佇列：{error}"))?;
                Ok(())
            })?;
            flush_native_sync_queue_detached(&db, &root_path, 512, true)?;
        }
        db.with_manifest(&root_path, |connection, _| {
            read_native_sync_status(connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn cache_status(db: State<'_, DbState>, root: String) -> Result<CacheStatus, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root_path = PathBuf::from(root);
        let (bytes, files, available_bytes) = scan_cache_directory(&root_path);
        db.with_manifest(&root_path, |connection, _| {
            cache_status_from_disk(bytes, files, available_bytes, connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn set_cache_limit(
    preview_state: State<'_, PreviewState>,
    db: State<'_, DbState>,
    root: String,
    limit_mb: u64,
) -> Result<CacheStatus, String> {
    let preview_state = preview_state.inner().clone();
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root_path = PathBuf::from(root);
        let limit_mb = limit_mb.clamp(256, 16_384);
        db.with_manifest(&root_path, |connection, _| {
            connection
                .execute(
                    "INSERT INTO library_settings(key, value) VALUES ('cache_limit_mb', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    [limit_mb.to_string()],
                )
                .map_err(|error| format!("無法更新快取上限：{error}"))?;
            Ok(())
        })?;
        let removed = prune_thumbnail_cache_to_limit(
            &cache_directory(&root_path),
            limit_mb * 1024 * 1024,
            None,
        );
        evict_preview_paths(&preview_state, &removed);
        let (bytes, files, available_bytes) = scan_cache_directory(&root_path);
        db.with_manifest(&root_path, |connection, _| {
            cache_status_from_disk(bytes, files, available_bytes, connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn clear_thumbnail_cache(
    preview_state: State<'_, PreviewState>,
    db: State<'_, DbState>,
    root: String,
) -> Result<CacheStatus, String> {
    let preview_state = preview_state.inner().clone();
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root_path = PathBuf::from(root);
        let state_dir = root_path.join(".cadris");
        let cache = cache_directory(&root_path);
        clear_preview_sources(&preview_state);
        if let Ok(state_meta) = fs::symlink_metadata(&state_dir) {
            if state_meta.file_type().is_symlink() {
                return Err("拒絕清除符號連結指向的快取目錄".into());
            }
        }
        if let Ok(cache_meta) = fs::symlink_metadata(&cache) {
            if cache_meta.file_type().is_symlink() {
                return Err("拒絕清除符號連結指向的快取目錄".into());
            }
            let canonical_root =
                fs::canonicalize(&root_path).map_err(|_| "找不到目前圖庫資料夾".to_string())?;
            let canonical_cache =
                fs::canonicalize(&cache).map_err(|_| "無法驗證快取資料夾位置".to_string())?;
            if !canonical_cache.starts_with(&canonical_root) {
                return Err("拒絕清除圖庫外部的快取目錄".into());
            }
            fs::remove_dir_all(&canonical_cache)
                .map_err(|error| format!("無法清除衍生預覽快取：{error}"))?;
        }
        let (bytes, files, available_bytes) = scan_cache_directory(&root_path);
        db.with_manifest(&root_path, |connection, _| {
            cache_status_from_disk(bytes, files, available_bytes, connection)
        })
    })
    .await
}

#[tauri::command]
pub async fn export_report_file(destination: String, content: String) -> Result<(), String> {
    run_blocking(move || export_report_file_impl(&destination, &content)).await
}

#[tauri::command]
pub async fn check_app_update() -> Result<AppUpdateInfo, String> {
    run_blocking(check_latest_release).await
}

#[tauri::command]
pub async fn open_release_url(url: String) -> Result<(), String> {
    run_blocking(move || {
        let safe_url = validate_release_url(&url)?.to_string();
        #[cfg(target_os = "macos")]
        {
            Command::new("/usr/bin/open")
                .arg(&safe_url)
                .spawn()
                .map_err(|error| format!("無法開啟發行頁面：{error}"))?;
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            windows_shell_open(std::ffi::OsStr::new(&safe_url))
                .map_err(|error| format!("無法開啟發行頁面：{error}"))
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Command::new("xdg-open")
                .arg(&safe_url)
                .spawn()
                .map_err(|error| format!("無法開啟發行頁面：{error}"))?;
            Ok(())
        }
    })
    .await
}

#[tauri::command]
pub fn open_secondary_display(
    app: AppHandle,
    secondary: State<'_, SecondaryDisplayManager>,
    initial_state: Option<SecondaryDisplayState>,
) -> Result<bool, String> {
    open_secondary_window(&app, secondary.inner(), initial_state)
}

#[tauri::command]
pub fn close_secondary_display(app: AppHandle) -> Result<(), String> {
    close_secondary_window(&app)
}

#[tauri::command]
pub fn sync_secondary_display(
    app: AppHandle,
    secondary: State<'_, SecondaryDisplayManager>,
    state: SecondaryDisplayState,
) -> Result<bool, String> {
    sync_secondary_window(&app, secondary.inner(), state)
}

#[tauri::command]
pub fn secondary_display_state(
    secondary: State<'_, SecondaryDisplayManager>,
) -> Option<SecondaryDisplayState> {
    secondary.inner().get_state()
}

#[tauri::command]
pub fn secondary_display_open(app: AppHandle) -> bool {
    is_secondary_window_open(&app)
}

#[tauri::command]
pub async fn export_proofing_pack(
    db: State<'_, DbState>,
    root: String,
    request: ProofingPackRequest,
) -> Result<ProofingPackResult, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || export_proofing_pack_impl(Path::new(&root), request, &db)).await
}

#[tauri::command]
pub async fn install_app_update(app: AppHandle) -> Result<String, String> {
    use tauri::Manager;
    let state = app.state::<crate::core::ingest::IngestState>();
    let _guard = state.begin_active_job()?;
    let _update = app.state::<DbState>().begin_update()?;
    install_signed_update(app.clone()).await
}

#[tauri::command]
pub async fn client_feedback(
    db: State<'_, DbState>,
    root: String,
    json_path: Option<String>,
    confirm: Option<String>,
) -> Result<Option<crate::core::export::FeedbackPreview>, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || {
        let data = json_path
            .map(|p| crate::core::export::read_reply_file(Path::new(&p)))
            .transpose()?;
        db.with_manifest(Path::new(&root), |conn, _| {
            crate::core::export::client_feedback(conn, data.as_deref(), confirm.as_deref())
        })
    })
    .await
}

#[tauri::command]
pub async fn client_comparison(
    db: State<'_, DbState>,
    root: String,
    pack: Option<String>,
) -> Result<replies::Comparison, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || {
        db.with_manifest(Path::new(&root), |c, _| {
            replies::comparison(c, pack.as_deref())
        })
    })
    .await
}
#[tauri::command]
pub async fn adopt_replies(
    db: State<'_, DbState>,
    root: String,
    request: replies::Request,
) -> Result<Vec<replies::Change>, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || replies::apply(&db, Path::new(&root), &request)).await
}
#[tauri::command]
pub async fn delivery_history(
    db: State<'_, DbState>,
    root: String,
) -> Result<Vec<delivery::Summary>, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || delivery::history(&db, Path::new(&root))).await
}
#[tauri::command]
pub async fn resume_delivery(
    db: State<'_, DbState>,
    app: AppHandle,
    root: String,
    id: String,
    destination: String,
    reissue: bool,
) -> Result<String, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || {
        delivery::retry(&db, Path::new(&root), id, destination, reissue, Some(&app))
    })
    .await
}
#[tauri::command]
pub fn pause_delivery(db: State<'_, DbState>, root: String) -> Result<(), String> {
    db.task(Path::new(&root))?.delivery.pause()
}
#[tauri::command]
pub async fn open_delivery_folder(
    db: State<'_, DbState>,
    root: String,
    id: String,
) -> Result<(), String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || {
        let (kind, path): (String, String) = db.with_manifest(Path::new(&root), |c, _| {
            c.query_row(
                "SELECT kind,output FROM delivery_batches WHERE id=?1 AND output IS NOT NULL",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| "找不到完成的交付位置".to_string())
        })?;
        let mut folder = PathBuf::from(path);
        if kind != "copy" {
            folder.pop();
        }
        if !folder.is_absolute()
            || !folder
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_dir())
        {
            return Err("輸出位置離線或已變更，請連接原磁碟".into());
        }
        #[cfg(windows)]
        {
            windows_shell_open(windows_display_path(&folder).as_os_str())
        }
        #[cfg(not(windows))]
        {
            let program = if cfg!(target_os = "macos") {
                "/usr/bin/open"
            } else {
                "xdg-open"
            };
            if !Command::new(program)
                .arg(folder)
                .status()
                .map_err(|e| e.to_string())?
                .success()
            {
                return Err("無法開啟交付資料夾".into());
            }
            Ok(())
        }
    })
    .await
}

#[tauri::command]
pub async fn delivery_progress(
    db: State<'_, DbState>,
    root: String,
) -> Result<delivery::Progress, String> {
    let db = db.task(Path::new(&root))?;
    run_blocking(move || delivery::progress(&db, Path::new(&root))).await
}
