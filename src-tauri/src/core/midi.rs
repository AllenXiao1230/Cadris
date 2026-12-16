#[cfg(any(test, target_os = "macos", target_os = "windows"))]
use crate::models::MidiInputEvent;
use crate::models::MidiPortInfo;

#[cfg(any(target_os = "macos", target_os = "windows"))]
use midir::{Ignore, MidiInput, MidiInputConnection};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use tauri::Emitter;

#[cfg(any(target_os = "macos", target_os = "windows"))]
const MIDI_CC_THROTTLE_MS: u64 = 35;

/// Parses a standard 2- or 3-byte MIDI message into a normalized event descriptor.
/// Pure function tested on all platforms (including Linux CI).
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
pub fn parse_midi_message(port_name: &str, message: &[u8]) -> Option<MidiInputEvent> {
    if message.len() < 2 {
        return None;
    }
    let status = message[0];
    let msg_type = status & 0xF0;
    let channel = (status & 0x0F) + 1;
    let data1 = message[1] & 0x7F;
    let data2 = message.get(2).copied().unwrap_or(0) & 0x7F;

    match msg_type {
        // Note On with velocity > 0 (velocity 0 is Note Off)
        0x90 if data2 > 0 => Some(MidiInputEvent {
            port_name: port_name.to_string(),
            kind: "note".into(),
            channel,
            control: data1,
            value: data2,
            key: format!("midi:ch{channel}:note:{data1}"),
        }),
        // Control Change (buttons, encoders, faders)
        0xB0 => {
            // Detect standard relative encoder direction (1..=63 CW / 65..=127 CCW) or button press (value >= 64)
            let suffix = if data2 == 0 {
                return None;
            } else if data2 == 127 {
                format!("midi:ch{channel}:cc:{data1}")
            } else if data2 <= 63 {
                format!("midi:ch{channel}:cc:{data1}:inc")
            } else {
                format!("midi:ch{channel}:cc:{data1}:dec")
            };
            Some(MidiInputEvent {
                port_name: port_name.to_string(),
                kind: "cc".into(),
                channel,
                control: data1,
                value: data2,
                key: suffix,
            })
        }
        // Program Change
        0xC0 => Some(MidiInputEvent {
            port_name: port_name.to_string(),
            kind: "program".into(),
            channel,
            control: data1,
            value: 127,
            key: format!("midi:ch{channel}:pc:{data1}"),
        }),
        _ => None,
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
struct ActiveMidiConnection {
    port_name: String,
    _connection: MidiInputConnection<()>,
}

#[derive(Clone, Default)]
pub struct MidiState {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    active: Arc<Mutex<Option<ActiveMidiConnection>>>,
}

impl MidiState {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fn list_ports(&self) -> Result<Vec<MidiPortInfo>, String> {
        let mut midi_in = MidiInput::new("Cadris MIDI List")
            .map_err(|error| format!("無法初始化系統 MIDI 介面：{error}"))?;
        midi_in.ignore(Ignore::All);
        let ports = midi_in.ports();
        let mut result = Vec::with_capacity(ports.len());
        for (idx, port) in ports.iter().enumerate() {
            let name = midi_in
                .port_name(port)
                .unwrap_or_else(|_| format!("MIDI Device {}", idx + 1));
            result.push(MidiPortInfo {
                id: format!("midi-{idx}-{name}"),
                name,
            });
        }
        Ok(result)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn list_ports(&self) -> Result<Vec<MidiPortInfo>, String> {
        Ok(Vec::new())
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fn connect(&self, app: tauri::AppHandle, port_name: &str) -> Result<String, String> {
        let target_name = port_name.trim();
        if target_name.is_empty() {
            return Err("請選擇要連線的 MIDI 裝置".into());
        }
        // Drop any prior active connection first so OS ports release cleanly.
        self.disconnect();

        let mut midi_in = MidiInput::new("Cadris MIDI Input")
            .map_err(|error| format!("無法初始化系統 MIDI 介面：{error}"))?;
        midi_in.ignore(Ignore::Sysex | Ignore::Time | Ignore::ActiveSense);

        let ports = midi_in.ports();
        let matched = ports.into_iter().find(|port| {
            midi_in
                .port_name(port)
                .is_ok_and(|name| name == target_name)
        });
        let Some(port) = matched else {
            return Err(format!("找不到 MIDI 裝置：{target_name}"));
        };

        let label = target_name.to_string();
        let emit_label = label.clone();
        let throttle = Arc::new(Mutex::new(HashMap::<String, Instant>::new()));

        let connection = midi_in
            .connect(
                &port,
                "cadris-midi",
                move |_stamp, message, _| {
                    let Some(event) = parse_midi_message(&emit_label, message) else {
                        return;
                    };
                    if event.kind == "cc" {
                        if let Ok(mut guard) = throttle.lock() {
                            let now = Instant::now();
                            if let Some(last) = guard.get(&event.key) {
                                if now.duration_since(*last)
                                    < Duration::from_millis(MIDI_CC_THROTTLE_MS)
                                {
                                    return;
                                }
                            }
                            guard.insert(event.key.clone(), now);
                        }
                    }
                    let _ = app.emit("cadris://midi-input", event);
                },
                (),
            )
            .map_err(|error| format!("無法開啟 MIDI 裝置 {label}：{error}"))?;

        if let Ok(mut guard) = self.active.lock() {
            *guard = Some(ActiveMidiConnection {
                port_name: label.clone(),
                _connection: connection,
            });
        }
        Ok(label)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn connect(&self, _app: tauri::AppHandle, _port_name: &str) -> Result<String, String> {
        Err("目前平台不支援原生 MIDI 連線".into())
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fn disconnect(&self) {
        if let Ok(mut guard) = self.active.lock() {
            *guard = None;
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn disconnect(&self) {}

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fn connected_port_name(&self) -> Option<String> {
        self.active
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|conn| conn.port_name.clone()))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn connected_port_name(&self) -> Option<String> {
        None
    }
}
