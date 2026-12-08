use crate::{core::paths::visible_library_path, models::LibraryChange};
use notify::{event::ModifyKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::Emitter;

const MAX_PENDING_WATCH_PATHS: usize = 4096;
const WATCH_DEBOUNCE: Duration = Duration::from_millis(700);
const WATCH_MAX_WAIT: Duration = Duration::from_millis(2500);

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
            | EventKind::Modify(ModifyKind::Any)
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
    let mut active = watch_state
        .inner
        .lock()
        .map_err(|_| "無法讀取圖庫監看狀態".to_string())?;
    if active.watcher.is_some() && active.root.as_ref() == Some(&canonical) {
        return Ok(());
    }
    let (change_sender, change_receiver) = mpsc::channel::<Vec<String>>();
    let callback_root = canonical.clone();
    let fallback_root = root_path.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if let Ok(event) = event {
            let mut paths = watchable_change(&callback_root, &event);
            if paths.is_empty() && fallback_root != callback_root {
                paths = watchable_change(&fallback_root, &event);
            }
            if !paths.is_empty() {
                let _ = change_sender.send(paths);
            }
        }
    })
    .map_err(|error| format!("無法啟用圖庫監看：{error}"))?;
    watcher
        .watch(&canonical, RecursiveMode::Recursive)
        .map_err(|error| format!("無法監看圖庫資料夾：{error}"))?;
    active.root = Some(canonical);
    active.watcher = Some(watcher);
    drop(active);

    let event_root = root_path.to_string_lossy().into_owned();
    let _ = thread::Builder::new()
        .name("cadris-watcher".into())
        .spawn(move || {
            let mut pending = BTreeSet::new();
            let mut first_pending: Option<Instant> = None;
            loop {
                let should_flush = match change_receiver.recv_timeout(WATCH_DEBOUNCE) {
                    Ok(paths) => {
                        if first_pending.is_none() {
                            first_pending = Some(Instant::now());
                        }
                        for path in paths {
                            if pending.len() >= MAX_PENDING_WATCH_PATHS {
                                break;
                            }
                            pending.insert(path);
                        }
                        pending.len() >= MAX_PENDING_WATCH_PATHS
                            || first_pending.is_some_and(|start| start.elapsed() >= WATCH_MAX_WAIT)
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => !pending.is_empty(),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
                if should_flush && !pending.is_empty() {
                    let paths = std::mem::take(&mut pending).into_iter().collect();
                    first_pending = None;
                    let _ = app.emit(
                        "cadris://library-changed",
                        LibraryChange {
                            root: event_root.clone(),
                            paths,
                        },
                    );
                }
            }
        });
    Ok(())
}
