use crate::models::{DisplayInfo, DisplayScreensaverConfig, ScreensaverGlobalConfig, ScreensaverMode};
use crate::platform;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

#[derive(Debug, Clone)]
struct ActiveEntry {
    window_label: Option<String>,
    is_scr: bool,
    idle_triggered: bool,
    started_at: Instant,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreensaverPayload {
    pub display_id: String,
    pub display_name: String,
    pub config: DisplayScreensaverConfig,
    pub slideshow_images: Vec<String>,
    pub wake_on_mouse_move: bool,
}

pub struct ScreensaverManager {
    active: Mutex<HashMap<String, ActiveEntry>>,
}

impl ScreensaverManager {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(HashMap::new()),
        }
    }

    pub fn active_display_ids(&self) -> Vec<String> {
        self.active.lock().keys().cloned().collect()
    }

    pub fn has_idle_active(&self) -> bool {
        self.active.lock().values().any(|e| e.idle_triggered)
    }

    pub fn oldest_idle_age(&self) -> Option<Duration> {
        self.active
            .lock()
            .values()
            .filter(|e| e.idle_triggered)
            .map(|e| e.started_at.elapsed())
            .max()
    }

    pub fn start_for_display(
        &self,
        app: &AppHandle,
        display: &DisplayInfo,
        cfg: &DisplayScreensaverConfig,
        idle_triggered: bool,
    ) -> Result<(), String> {
        if cfg.mode == ScreensaverMode::Off {
            return Ok(());
        }

        // Clean any existing screensaver on this monitor first
        self.stop_for_display(app, &display.id);

        if cfg.mode == ScreensaverMode::Scr {
            let scr_path = cfg
                .scr_path
                .as_deref()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "请先选择 .scr 屏保文件".to_string())?;
            platform::launch_scr_on_rect(&display.id, scr_path, display.bounds)?;
            self.active.lock().insert(
                display.id.clone(),
                ActiveEntry {
                    window_label: None,
                    is_scr: true,
                    idle_triggered,
                    started_at: Instant::now(),
                },
            );
            let _ = app.emit("screensaver-state-changed", self.active_display_ids());
            return Ok(());
        }

        let label = format!("screensaver-{}", display.index);
        if let Some(existing) = app.get_webview_window(&label) {
            let _ = existing.destroy();
        }

        let encoded_id = percent_encode(&display.id);
        let url_str = format!(
            "index.html?screensaver={}&idle={}",
            encoded_id,
            if idle_triggered { "1" } else { "0" }
        );

        let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url_str.into()))
            .title("DisplayDeck Screensaver")
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false)
            .build()
            .map_err(|e| format!("Failed to create screensaver window: {}", e))?;

        let _ = win.show();
        let _ = platform::position_webview_on_rect(&win, display.bounds);
        let _ = win.set_always_on_top(true);
        // Second pass after initial DPI scale settlement on mixed-DPI displays
        let win_clone = win.clone();
        let bounds = display.bounds;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            let _ = platform::position_webview_on_rect(&win_clone, bounds);
        });

        self.active.lock().insert(
            display.id.clone(),
            ActiveEntry {
                window_label: Some(label),
                is_scr: false,
                idle_triggered,
                started_at: Instant::now(),
            },
        );
        let _ = app.emit("screensaver-state-changed", self.active_display_ids());
        Ok(())
    }

    pub fn stop_for_display(&self, app: &AppHandle, display_id: &str) {
        let entry = self.active.lock().remove(display_id);
        if let Some(e) = entry {
            if e.is_scr {
                platform::stop_scr_on_display(display_id);
            }
            if let Some(label) = e.window_label {
                if let Some(win) = app.get_webview_window(&label) {
                    let _ = win.destroy();
                }
            }
            let _ = app.emit("screensaver-state-changed", self.active_display_ids());
        }
    }

    pub fn stop_all(&self, app: &AppHandle) {
        let keys: Vec<String> = self.active.lock().keys().cloned().collect();
        for k in keys {
            self.stop_for_display(app, &k);
        }
        platform::stop_all_scr();
        let _ = app.emit("screensaver-state-changed", self.active_display_ids());
    }

    pub fn stop_idle_triggered(&self, app: &AppHandle) {
        let keys: Vec<String> = self
            .active
            .lock()
            .iter()
            .filter(|(_, e)| e.idle_triggered)
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys {
            self.stop_for_display(app, &k);
        }
    }

    pub fn start_all(
        &self,
        app: &AppHandle,
        displays: &[DisplayInfo],
        global_cfg: &ScreensaverGlobalConfig,
        idle_triggered: bool,
    ) -> Result<(), String> {
        for disp in displays {
            let dcfg = global_cfg
                .per_display
                .get(&disp.id)
                .cloned()
                .unwrap_or_default();
            if dcfg.mode == ScreensaverMode::Off {
                continue;
            }
            if idle_triggered && !dcfg.enabled_on_idle {
                continue;
            }
            let _ = self.start_for_display(app, disp, &dcfg, idle_triggered);
        }
        Ok(())
    }
}

pub fn list_folder_images(folder: &str) -> Vec<String> {
    let mut files = Vec::new();
    let exts = ["jpg", "jpeg", "png", "webp", "bmp", "gif", "avif"];
    if let Ok(entries) = std::fs::read_dir(Path::new(folder)) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let matched = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
                    .unwrap_or(false);
                if matched {
                    files.push(path.to_string_lossy().to_string());
                }
            }
        }
    }
    files.sort();
    files
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}
