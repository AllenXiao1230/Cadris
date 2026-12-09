use crate::models::SecondaryDisplayState;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const SECONDARY_WINDOW_LABEL: &str = "secondary-loupe";

#[derive(Clone, Default)]
pub struct SecondaryDisplayManager {
    state: Arc<Mutex<Option<SecondaryDisplayState>>>,
}

impl SecondaryDisplayManager {
    pub fn set_state(&self, payload: SecondaryDisplayState) {
        if let Ok(mut guard) = self.state.lock() {
            *guard = Some(payload);
        }
    }

    pub fn get_state(&self) -> Option<SecondaryDisplayState> {
        self.state.lock().ok().and_then(|guard| guard.clone())
    }
}

pub fn is_secondary_window_open(app: &AppHandle) -> bool {
    app.get_webview_window(SECONDARY_WINDOW_LABEL).is_some()
}

pub fn open_secondary_window(
    app: &AppHandle,
    manager: &SecondaryDisplayManager,
    initial_state: Option<SecondaryDisplayState>,
) -> Result<bool, String> {
    if let Some(payload) = initial_state {
        manager.set_state(payload.clone());
        let _ = app.emit_to(SECONDARY_WINDOW_LABEL, "cadris://secondary-sync", &payload);
    }

    if let Some(existing) = app.get_webview_window(SECONDARY_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(true);
    }

    let mut builder = WebviewWindowBuilder::new(
        app,
        SECONDARY_WINDOW_LABEL,
        WebviewUrl::App("index.html?window=secondary".into()),
    )
    .title("Cadris — 雙螢幕預覽")
    .inner_size(1180.0, 800.0)
    .min_inner_size(640.0, 440.0);

    // If a second monitor is connected, open the preview window directly on that monitor.
    if let (Ok(monitors), Some(main_window)) =
        (app.available_monitors(), app.get_webview_window("main"))
    {
        let main_monitor_pos = main_window
            .current_monitor()
            .ok()
            .flatten()
            .map(|monitor| (monitor.position().x, monitor.position().y));
        if let Some(target_monitor) = monitors.into_iter().find(|monitor| {
            let pos = (monitor.position().x, monitor.position().y);
            main_monitor_pos.is_some_and(|main_pos| pos != main_pos)
        }) {
            let scale = target_monitor.scale_factor().max(1.0);
            let width = (target_monitor.size().width as f64 / scale).clamp(800.0, 2560.0);
            let height = (target_monitor.size().height as f64 / scale).clamp(600.0, 1600.0);
            let x = target_monitor.position().x as f64 / scale;
            let y = target_monitor.position().y as f64 / scale;
            builder = builder.inner_size(width, height).position(x, y);
        }
    }

    builder
        .build()
        .map_err(|error| format!("無法開啟雙螢幕預覽視窗：{error}"))?;
    Ok(true)
}

pub fn close_secondary_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(SECONDARY_WINDOW_LABEL) {
        window
            .close()
            .map_err(|error| format!("無法關閉雙螢幕預覽視窗：{error}"))?;
    }
    Ok(())
}

pub fn sync_secondary_window(
    app: &AppHandle,
    manager: &SecondaryDisplayManager,
    payload: SecondaryDisplayState,
) -> Result<bool, String> {
    manager.set_state(payload.clone());
    if app.get_webview_window(SECONDARY_WINDOW_LABEL).is_some() {
        let _ = app.emit_to(SECONDARY_WINDOW_LABEL, "cadris://secondary-sync", &payload);
        return Ok(true);
    }
    Ok(false)
}
