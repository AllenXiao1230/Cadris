use crate::{core::paths::visible_library_path, models::LibraryChange};
use notify::{event::ModifyKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};
use tauri::Emitter;

#[derive(Default)]
struct ActiveWatcher {
    root: Option<PathBuf>,
    watcher: Option<RecommendedWatcher>,
}

#[derive(Clone, Default)]
pub struct LibraryWatchState {
    inner: Arc<Mutex<ActiveWatcher>>,
}

pub fn watchable_change(root: &Path, event: &Event) -> Vec<String> {
    let changes_photo_content = matches!(
        event.kind,
        EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(ModifyKind::Data(_))
            | EventKind::Modify(ModifyKind::Name(_))
    );
    if !changes_photo_content {
        return Vec::new();
    }
    event
        .paths
        .iter()
        .filter_map(|path| visible_library_path(root, path))
        .collect()
}

pub fn start_watching(
    app: tauri::AppHandle,
    watch_state: &LibraryWatchState,
    root: &str,
) -> Result<(), String> {
    let root_path = PathBuf::from(root);
    if !root_path.is_dir() {
        return Err("選取的位置不是資料夾".into());
    }
    let canonical = std::fs::canonicalize(&root_path).unwrap_or_else(|_| root_path.clone());
    {
        let active = watch_state
            .inner
            .lock()
            .map_err(|_| "無法讀取圖庫監看狀態".to_string())?;
        if active.watcher.is_some() && active.root.as_ref() == Some(&canonical) {
            return Ok(());
        }
    }
    let (change_sender, change_receiver) = mpsc::channel::<Vec<String>>();
    let callback_root = root_path.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if let Ok(event) = event {
            let paths = watchable_change(&callback_root, &event);
            if !paths.is_empty() {
                let _ = change_sender.send(paths);
            }
        }
    })
    .map_err(|error| format!("無法啟用圖庫監看：{error}"))?;
    watcher
        .watch(&root_path, RecursiveMode::Recursive)
        .map_err(|error| format!("無法監看圖庫資料夾：{error}"))?;
    {
        let mut active = watch_state
            .inner
            .lock()
            .map_err(|_| "無法更新圖庫監看狀態".to_string())?;
        active.root = Some(canonical);
        active.watcher = Some(watcher);
    }
    let event_root = root_path.to_string_lossy().into_owned();
    thread::spawn(move || {
        let mut pending = BTreeSet::new();
        loop {
            match change_receiver.recv_timeout(Duration::from_millis(700)) {
                Ok(paths) => pending.extend(paths),
                Err(mpsc::RecvTimeoutError::Timeout) if !pending.is_empty() => {
                    let paths = std::mem::take(&mut pending).into_iter().collect();
                    let _ = app.emit(
                        "cadris://library-changed",
                        LibraryChange {
                            root: event_root.clone(),
                            paths,
                        },
                    );
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    Ok(())
}
