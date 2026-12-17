use crate::{core::paths::visible_library_path, models::LibraryChange};
use notify::{event::ModifyKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::Emitter;

const MAX_PENDING_WATCH_PATHS: usize = 4096;
const WATCH_DEBOUNCE: Duration = Duration::from_millis(700);
const WATCH_STABILITY_POLL: Duration = Duration::from_millis(220);
const WATCH_MAX_WAIT: Duration = Duration::from_millis(2500);

#[derive(Default)]
struct ActiveWatcher {
    root: Option<PathBuf>,
    watcher: Option<RecommendedWatcher>,
    worker: Option<thread::JoinHandle<()>>,
}

#[derive(Clone, Default)]
pub struct LibraryWatchState {
    inner: Arc<Mutex<ActiveWatcher>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StabilityStatus {
    Ready,
    Pending(Option<u64>),
}

/// Checks whether a newly created/modified file has finished writing (non-zero, unchanged size
/// across two consecutive checks, and readable without an OS exclusive write lock).
/// Deleted files are immediately reported as `Ready` so removals reflect promptly.
fn probe_file_stability(
    root: &Path,
    relative_path: &str,
    previous_size: Option<u64>,
    first_seen: Instant,
) -> StabilityStatus {
    if first_seen.elapsed() >= WATCH_MAX_WAIT {
        return StabilityStatus::Ready;
    }
    let full_path = root.join(relative_path);
    let Ok(meta) = fs::symlink_metadata(&full_path) else {
        // File removed or renamed away — flush immediately.
        return StabilityStatus::Ready;
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return StabilityStatus::Ready;
    }
    let size = meta.len();
    if size == 0 {
        return StabilityStatus::Pending(Some(0));
    }
    // Wait for at least two consecutive observations with identical size + successful open.
    if previous_size == Some(size) && fs::File::open(&full_path).is_ok() {
        StabilityStatus::Ready
    } else {
        StabilityStatus::Pending(Some(size))
    }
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

impl LibraryWatchState {
    pub fn stop(&self) -> Result<(), String> {
        let active = std::mem::take(&mut *self.inner.lock().map_err(|e| e.to_string())?);
        drop(active.watcher);
        if let Some(worker) = active.worker {
            worker.join().map_err(|_| "監看執行緒停止失敗")?;
        }
        Ok(())
    }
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
    active.root = Some(canonical.clone());
    active.watcher = Some(watcher);

    let event_root = root_path.to_string_lossy().into_owned();
    let probe_root = canonical;
    active.worker = Some(
        thread::Builder::new()
            .name("cadris-watcher".into())
            .spawn(move || {
                let mut pending: BTreeMap<String, (Option<u64>, Instant)> = BTreeMap::new();
                let mut first_pending: Option<Instant> = None;
                loop {
                    let wait_timeout = if pending.is_empty() {
                        WATCH_DEBOUNCE
                    } else {
                        WATCH_STABILITY_POLL
                    };
                    let should_check = match change_receiver.recv_timeout(wait_timeout) {
                        Ok(paths) => {
                            let now = Instant::now();
                            if first_pending.is_none() {
                                first_pending = Some(now);
                            }
                            for path in paths {
                                if pending.len() >= MAX_PENDING_WATCH_PATHS
                                    && !pending.contains_key(&path)
                                {
                                    break;
                                }
                                // Reset observed size on new write event while keeping original first_seen.
                                pending
                                    .entry(path)
                                    .and_modify(|entry| entry.0 = None)
                                    .or_insert((None, now));
                            }
                            pending.len() >= MAX_PENDING_WATCH_PATHS
                                || first_pending
                                    .is_some_and(|start| start.elapsed() >= WATCH_MAX_WAIT)
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => !pending.is_empty(),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    if should_check && !pending.is_empty() {
                        let mut ready_paths = Vec::new();
                        let mut still_pending = BTreeMap::new();
                        for (rel_path, (last_size, first_seen)) in std::mem::take(&mut pending) {
                            match probe_file_stability(
                                &probe_root,
                                &rel_path,
                                last_size,
                                first_seen,
                            ) {
                                StabilityStatus::Ready => ready_paths.push(rel_path),
                                StabilityStatus::Pending(next_size) => {
                                    still_pending.insert(rel_path, (next_size, first_seen));
                                }
                            }
                        }
                        pending = still_pending;
                        if pending.is_empty() {
                            first_pending = None;
                        }
                        if !ready_paths.is_empty() {
                            let _ = app.emit(
                                "cadris://library-changed",
                                LibraryChange {
                                    root: event_root.clone(),
                                    paths: ready_paths,
                                },
                            );
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stability_probe_requires_two_matching_observations_for_written_file() {
        let dir = std::env::temp_dir().join(format!(
            "cadris-watch-stability-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let file = dir.join("tethered.jpg");
        fs::write(&file, b"").expect("create empty file");

        let now = Instant::now();
        // Empty file still being allocated stays pending.
        assert_eq!(
            probe_file_stability(&dir, "tethered.jpg", None, now),
            StabilityStatus::Pending(Some(0))
        );

        // First observation with content records size and waits one settle tick.
        fs::write(&file, vec![0xFFu8; 2048]).expect("write bytes");
        assert_eq!(
            probe_file_stability(&dir, "tethered.jpg", Some(0), now),
            StabilityStatus::Pending(Some(2048))
        );

        // Second observation with unchanged size and readable handle marks file ready.
        assert_eq!(
            probe_file_stability(&dir, "tethered.jpg", Some(2048), now),
            StabilityStatus::Ready
        );

        // Removed files report ready immediately.
        let _ = fs::remove_file(&file);
        assert_eq!(
            probe_file_stability(&dir, "tethered.jpg", None, now),
            StabilityStatus::Ready
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
