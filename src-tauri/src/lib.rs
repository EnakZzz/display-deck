pub mod barrier;
pub mod config;
pub mod edid;
pub mod ehomewei;
pub mod models;
pub mod platform;
pub mod screensaver;

use crate::barrier::BarrierEngine;
use crate::models::{
    AppConfig, AppRoutingConfig, AppWindowRule, BarrierConfig, BarrierStatus, DdcExtras,
    DisplayInfo, EhomeweiStatus, MultiMonitorTaskbarAppMode, PerMonitorTaskbarVisibility,
    RunningAppInfo, ScrFileInfo, ScreensaverGlobalConfig, TaskbarPosition, TaskbarSystemState,
    WallpaperFit,
};
use crate::screensaver::{list_folder_images, ScreensaverManager, ScreensaverPayload};
use parking_lot::RwLock;
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub struct AppState {
    pub config: RwLock<AppConfig>,
    pub barrier: Arc<BarrierEngine>,
    pub displays_cache: RwLock<Vec<DisplayInfo>>,
    pub screensaver: Arc<ScreensaverManager>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub os: String,
    pub accessibility_granted: bool,
    pub supports_scr: bool,
}

#[tauri::command]
fn get_platform_info() -> PlatformInfo {
    let os = platform::platform_name().to_string();
    PlatformInfo {
        supports_scr: os == "windows",
        os,
        accessibility_granted: platform::accessibility_granted(),
    }
}

#[tauri::command]
fn get_displays(state: State<'_, Arc<AppState>>, force_refresh: Option<bool>) -> Vec<DisplayInfo> {
    if !force_refresh.unwrap_or(false) {
        let cached = state.displays_cache.read();
        if !cached.is_empty() {
            return cached.clone();
        }
    }
    refresh_displays_internal(&state)
}

fn refresh_displays_internal(state: &Arc<AppState>) -> Vec<DisplayInfo> {
    let displays = platform::get_displays();
    let rects = displays.iter().map(|d| (d.id.clone(), d.bounds)).collect();
    state.barrier.update_monitors(rects);
    *state.displays_cache.write() = displays.clone();
    displays
}

#[tauri::command]
fn get_app_config(state: State<'_, Arc<AppState>>) -> AppConfig {
    state.config.read().clone()
}

#[tauri::command]
fn set_display_mode(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    width: u32,
    height: u32,
    refresh_rate_hz: u32,
) -> Result<Vec<DisplayInfo>, String> {
    platform::set_display_mode(&display_id, width, height, refresh_rate_hz)?;
    std::thread::sleep(Duration::from_millis(180));
    Ok(refresh_displays_internal(&state))
}

#[tauri::command]
fn set_display_scale(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    scale_percent: u32,
) -> Result<Vec<DisplayInfo>, String> {
    platform::set_display_scale(&display_id, scale_percent)?;
    std::thread::sleep(Duration::from_millis(120));
    Ok(refresh_displays_internal(&state))
}

#[tauri::command]
fn set_brightness(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    value: u32,
) -> Result<(), String> {
    platform::set_brightness(&display_id, value)?;
    let mut cache = state.displays_cache.write();
    if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
        d.brightness.current = Some(value.min(100));
    }
    Ok(())
}

#[tauri::command]
fn set_contrast(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    value: u32,
) -> Result<(), String> {
    platform::set_contrast(&display_id, value)?;
    let mut cache = state.displays_cache.write();
    if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
        d.brightness.contrast_current = Some(value.min(100));
    }
    Ok(())
}

#[tauri::command]
fn set_audio_volume(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    endpoint_id: String,
    volume: u32,
    muted: Option<bool>,
) -> Result<(), String> {
    platform::set_audio_volume(&endpoint_id, volume, muted)?;
    let mut cache = state.displays_cache.write();
    if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
        d.audio.volume_percent = Some(volume.min(100));
        if let Some(m) = muted {
            d.audio.muted = Some(m);
        }
    }
    Ok(())
}

#[tauri::command]
fn set_wallpaper(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    path: String,
    fit: WallpaperFit,
) -> Result<(), String> {
    platform::set_wallpaper(&display_id, &path, fit)?;
    {
        let mut cfg = state.config.write();
        cfg.wallpaper_fit = fit;
        let _ = config::save_config(&cfg);
    }
    let mut cache = state.displays_cache.write();
    if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
        d.current_wallpaper = Some(path);
    }
    Ok(())
}

#[tauri::command]
fn update_barrier_config(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    barrier_config: BarrierConfig,
) -> Result<(), String> {
    state.barrier.update_config(barrier_config.clone());
    {
        let mut cfg = state.config.write();
        cfg.barrier = barrier_config.clone();
        config::save_config(&cfg)?;
    }
    sync_global_shortcuts(&app, &state);
    let _ = app.emit("barrier-config-changed", &barrier_config);
    Ok(())
}

#[tauri::command]
fn toggle_barrier(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    let new_enabled = {
        let mut cfg = state.config.write();
        cfg.barrier.enabled = !cfg.barrier.enabled;
        state.barrier.update_config(cfg.barrier.clone());
        let _ = config::save_config(&cfg);
        cfg.barrier.enabled
    };
    let _ = app.emit("barrier-toggled", new_enabled);
    Ok(new_enabled)
}

#[tauri::command]
fn get_barrier_status(state: State<'_, Arc<AppState>>) -> BarrierStatus {
    BarrierStatus {
        enabled: state.barrier.is_enabled(),
        active_display_id: state.barrier.active_display_id.read().clone(),
        active_group: *state.barrier.active_group.read(),
        unlock_held: state.barrier.unlock_held.load(Ordering::Relaxed),
        blocked_count: state.barrier.blocked_count.load(Ordering::Relaxed),
        accessibility_granted: platform::accessibility_granted(),
        platform: platform::platform_name().to_string(),
    }
}

#[tauri::command]
fn warp_to_display(state: State<'_, Arc<AppState>>, display_id: String) -> Result<(), String> {
    let (cx, cy) = state
        .barrier
        .get_monitor_center(&display_id)
        .ok_or_else(|| format!("Monitor not found: {}", display_id))?;
    platform::warp_cursor(cx, cy)
}

#[tauri::command]
fn update_screensaver_config(
    state: State<'_, Arc<AppState>>,
    screensaver_config: ScreensaverGlobalConfig,
) -> Result<(), String> {
    let mut cfg = state.config.write();
    cfg.screensaver = screensaver_config;
    config::save_config(&cfg)
}

#[tauri::command]
fn start_screensaver_display(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    display_id: String,
) -> Result<(), String> {
    let displays = {
        let c = state.displays_cache.read();
        if c.is_empty() {
            drop(c);
            refresh_displays_internal(&state)
        } else {
            c.clone()
        }
    };
    let disp = displays
        .iter()
        .find(|d| d.id == display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?;
    let dcfg = state
        .config
        .read()
        .screensaver
        .per_display
        .get(&display_id)
        .cloned()
        .unwrap_or_default();
    state
        .screensaver
        .start_for_display(&app, disp, &dcfg, false)
}

#[tauri::command]
fn stop_screensaver_display(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    display_id: String,
) {
    state.screensaver.stop_for_display(&app, &display_id);
}

#[tauri::command]
fn start_all_screensavers(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let displays = {
        let c = state.displays_cache.read();
        if c.is_empty() {
            drop(c);
            refresh_displays_internal(&state)
        } else {
            c.clone()
        }
    };
    let scfg = state.config.read().screensaver.clone();
    state.screensaver.start_all(&app, &displays, &scfg, false)
}

#[tauri::command]
fn stop_all_screensavers(app: AppHandle, state: State<'_, Arc<AppState>>) {
    state.screensaver.stop_all(&app);
}

#[tauri::command]
fn get_active_screensavers(state: State<'_, Arc<AppState>>) -> Vec<String> {
    state.screensaver.active_display_ids()
}

#[tauri::command]
fn get_screensaver_payload(
    state: State<'_, Arc<AppState>>,
    display_id: String,
) -> ScreensaverPayload {
    let cfg = state.config.read().screensaver.clone();
    let dcfg = cfg
        .per_display
        .get(&display_id)
        .cloned()
        .unwrap_or_default();
    let display_name = state
        .displays_cache
        .read()
        .iter()
        .find(|d| d.id == display_id)
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "Display".to_string());
    let slideshow_images = dcfg
        .folder_path
        .as_deref()
        .map(list_folder_images)
        .unwrap_or_default();

    ScreensaverPayload {
        display_id,
        display_name,
        config: dcfg,
        slideshow_images,
        wake_on_mouse_move: cfg.wake_on_mouse_move,
    }
}

#[tauri::command]
fn list_scr_files() -> Vec<ScrFileInfo> {
    platform::list_system_scr_files()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarApplyResult {
    pub state: TaskbarSystemState,
    pub needs_restart: bool,
}

#[tauri::command]
fn get_taskbar_state(state: State<'_, Arc<AppState>>) -> TaskbarSystemState {
    let displays = {
        let c = state.displays_cache.read();
        if c.is_empty() {
            drop(c);
            refresh_displays_internal(&state)
        } else {
            c.clone()
        }
    };
    platform::get_taskbar_state(&displays)
}

#[tauri::command]
fn set_taskbar_global(
    state: State<'_, Arc<AppState>>,
    auto_hide: Option<bool>,
    show_on_all_displays: Option<bool>,
    multi_monitor_app_mode: Option<MultiMonitorTaskbarAppMode>,
    share_any_window: Option<bool>,
    align_center: Option<bool>,
) -> Result<TaskbarApplyResult, String> {
    let needs_restart = platform::set_taskbar_global_options(
        auto_hide,
        show_on_all_displays,
        multi_monitor_app_mode,
        share_any_window,
        align_center,
    )?;
    let displays = state.displays_cache.read().clone();
    Ok(TaskbarApplyResult {
        state: platform::get_taskbar_state(&displays),
        needs_restart,
    })
}

#[tauri::command]
fn set_taskbar_position(
    state: State<'_, Arc<AppState>>,
    display_id: Option<String>,
    position: TaskbarPosition,
) -> Result<TaskbarApplyResult, String> {
    let displays = {
        let c = state.displays_cache.read();
        if c.is_empty() {
            drop(c);
            refresh_displays_internal(&state)
        } else {
            c.clone()
        }
    };
    let is_primary = display_id
        .as_deref()
        .and_then(|id| displays.iter().find(|d| d.id == id))
        .map(|d| d.is_primary)
        .unwrap_or(true);

    let needs_restart = platform::set_taskbar_position(
        display_id.as_deref(),
        is_primary,
        position,
        &displays,
    )?;

    // Mirror desired position into saved per-display taskbar config
    {
        let mut cfg = state.config.write();
        match display_id {
            Some(ref id) => {
                let entry = cfg.taskbar.per_display.entry(id.clone()).or_default();
                entry.position = position;
            }
            None => {
                for d in &displays {
                    let entry = cfg.taskbar.per_display.entry(d.id.clone()).or_default();
                    entry.position = position;
                }
            }
        }
        let _ = config::save_config(&cfg);
    }

    Ok(TaskbarApplyResult {
        state: platform::get_taskbar_state(&displays),
        needs_restart,
    })
}

#[tauri::command]
fn set_per_monitor_taskbar(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    visibility: PerMonitorTaskbarVisibility,
) -> Result<(), String> {
    let per_map = {
        let mut cfg = state.config.write();
        let entry = cfg.taskbar.per_display.entry(display_id).or_default();
        entry.visibility = visibility;
        config::save_config(&cfg)?;
        cfg.taskbar.per_display.clone()
    };
    let displays = state.displays_cache.read().clone();
    platform::tick_per_monitor_taskbar(&displays, &per_map);
    Ok(())
}

#[tauri::command]
fn restart_taskbar_shell(state: State<'_, Arc<AppState>>) -> Result<TaskbarSystemState, String> {
    platform::apply_taskbar_shell_restart()?;
    std::thread::sleep(Duration::from_millis(800));
    let displays = refresh_displays_internal(&state);
    Ok(platform::get_taskbar_state(&displays))
}

#[tauri::command]
fn list_running_apps(state: State<'_, Arc<AppState>>) -> Vec<RunningAppInfo> {
    let displays = {
        let c = state.displays_cache.read();
        if c.is_empty() {
            drop(c);
            refresh_displays_internal(&state)
        } else {
            c.clone()
        }
    };
    platform::list_running_apps(&displays)
}

#[tauri::command]
fn update_app_routing_config(
    state: State<'_, Arc<AppState>>,
    app_routing: AppRoutingConfig,
) -> Result<(), String> {
    let mut cfg = state.config.write();
    cfg.app_routing = app_routing;
    config::save_config(&cfg)
}

#[tauri::command]
fn apply_app_rule_now(
    state: State<'_, Arc<AppState>>,
    rule: AppWindowRule,
) -> Result<u32, String> {
    let displays = {
        let c = state.displays_cache.read();
        if c.is_empty() {
            drop(c);
            refresh_displays_internal(&state)
        } else {
            c.clone()
        }
    };
    platform::apply_app_rule_now(&displays, &rule)
}

#[tauri::command]
fn set_ddc_vcp(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    code: u8,
    value: u32,
) -> Result<DdcExtras, String> {
    let extras = platform::set_ddc_vcp(&display_id, code, value)?;
    let mut cache = state.displays_cache.write();
    if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
        d.ddc = extras.clone();
    }
    Ok(extras)
}

#[tauri::command]
fn get_ehomewei_status() -> EhomeweiStatus {
    ehomewei::query_status()
}

#[tauri::command]
fn set_ehomewei_item(
    page: u8,
    item: u8,
    value: u8,
    confirmed: Option<bool>,
) -> Result<EhomeweiStatus, String> {
    ehomewei::set_item(page, item, value, confirmed.unwrap_or(false))
}

fn sync_global_shortcuts(app: &AppHandle, state: &Arc<AppState>) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let barrier_cfg = state.config.read().barrier.clone();

    // 1. Toggle barrier shortcut
    if !barrier_cfg.toggle_shortcut.trim().is_empty() {
        if let Ok(sc) = barrier_cfg.toggle_shortcut.parse::<Shortcut>() {
            let st = state.clone();
            let app_h = app.clone();
            let _ = gs.on_shortcut(sc, move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    let new_val = {
                        let mut cfg = st.config.write();
                        cfg.barrier.enabled = !cfg.barrier.enabled;
                        st.barrier.update_config(cfg.barrier.clone());
                        let _ = config::save_config(&cfg);
                        cfg.barrier.enabled
                    };
                    let _ = app_h.emit("barrier-toggled", new_val);
                }
            });
        }
    }

    // 2. Per-display quick warp shortcuts
    for (disp_id, shortcut_str) in barrier_cfg.warp_shortcuts {
        if shortcut_str.trim().is_empty() {
            continue;
        }
        if let Ok(sc) = shortcut_str.parse::<Shortcut>() {
            let st = state.clone();
            let target_id = disp_id.clone();
            let _ = gs.on_shortcut(sc, move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    if let Some((cx, cy)) = st.barrier.get_monitor_center(&target_id) {
                        let _ = platform::warp_cursor(cx, cy);
                    }
                }
            });
        }
    }
}

fn spawn_background_watchers(app: AppHandle, state: Arc<AppState>) {
    // Dedicated adaptive loop for per-app launch display routing
    let route_state = state.clone();
    std::thread::Builder::new()
        .name("displaydeck-app-routing".into())
        .spawn(move || loop {
            let route_cfg = route_state.config.read().app_routing.clone();
            let active = route_cfg.enabled && route_cfg.rules.iter().any(|r| r.enabled);
            let displays = route_state.displays_cache.read().clone();
            if !displays.is_empty() {
                platform::tick_app_routing(&displays, &route_cfg);
            }
            std::thread::sleep(Duration::from_millis(if active { 180 } else { 800 }));
        })
        .ok();

    // Dedicated fast adaptive loop for per-monitor taskbar visibility / smart auto-hide
    let tb_state = state.clone();
    std::thread::Builder::new()
        .name("displaydeck-taskbar-watcher".into())
        .spawn(move || loop {
            let per_map = tb_state.config.read().taskbar.per_display.clone();
            let active = per_map
                .values()
                .any(|c| c.visibility != PerMonitorTaskbarVisibility::FollowSystem);

            let displays = tb_state.displays_cache.read().clone();
            if !displays.is_empty() {
                platform::tick_per_monitor_taskbar(&displays, &per_map);
            }

            std::thread::sleep(Duration::from_millis(if active { 60 } else { 500 }));
        })
        .ok();

    std::thread::Builder::new()
        .name("displaydeck-watchers".into())
        .spawn(move || {
            let mut ticks: u64 = 0;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                ticks += 1;

                // Refresh monitor rects periodically (every 5s) so display hotplug / layout edits sync to barrier
                if ticks % 5 == 0 {
                    #[cfg(target_os = "windows")]
                    let rects = platform::windows::display::get_monitor_rects_fast();
                    #[cfg(target_os = "macos")]
                    let rects = platform::macos::display::get_monitor_rects_fast();
                    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                    let rects = Vec::new();

                    if !rects.is_empty() {
                        state.barrier.update_monitors(rects);
                    }
                }

                // Idle screensaver monitor
                let scfg = state.config.read().screensaver.clone();
                if scfg.idle_enabled && scfg.idle_timeout_minutes > 0 {
                    let idle_secs = platform::get_idle_seconds();
                    let threshold = (scfg.idle_timeout_minutes as u64) * 60;

                    if idle_secs >= threshold && !state.screensaver.has_idle_active() {
                        let displays = {
                            let c = state.displays_cache.read();
                            if c.is_empty() {
                                drop(c);
                                refresh_displays_internal(&state)
                            } else {
                                c.clone()
                            }
                        };
                        let _ = state.screensaver.start_all(&app, &displays, &scfg, true);
                    } else if state.screensaver.has_idle_active() && idle_secs < 2 {
                        // Ignore first 3 seconds after launch so window creation doesn't self-dismiss
                        let old_enough = state
                            .screensaver
                            .oldest_idle_age()
                            .map(|d| d >= Duration::from_secs(3))
                            .unwrap_or(false);
                        if old_enough {
                            state.screensaver.stop_idle_triggered(&app);
                        }
                    }
                }
            }
        })
        .ok();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_cfg = config::load_config();
    let barrier_engine = Arc::new(BarrierEngine::new(initial_cfg.barrier.clone()));
    let state = Arc::new(AppState {
        config: RwLock::new(initial_cfg),
        barrier: barrier_engine.clone(),
        displays_cache: RwLock::new(Vec::new()),
        screensaver: Arc::new(ScreensaverManager::new()),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(state.clone())
        .setup(move |app| {
            // Initial display scan & barrier hook startup
            let displays = refresh_displays_internal(&state);

            // Auto-initialize sensible default groups if none saved yet (e.g., all group 1)
            {
                let mut cfg = state.config.write();
                let mut changed = false;
                for d in &displays {
                    if !cfg.barrier.groups.contains_key(&d.id) {
                        cfg.barrier.groups.insert(d.id.clone(), 1);
                        changed = true;
                    }
                }
                if changed {
                    state.barrier.update_config(cfg.barrier.clone());
                }
            }

            let _ = platform::start_mouse_barrier(state.barrier.clone());
            sync_global_shortcuts(app.handle(), &state);
            spawn_background_watchers(app.handle().clone(), state.clone());

            // Build System Tray
            let show_item = MenuItem::with_id(app, "show", "打开 DisplayDeck", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "toggle_barrier", "切换鼠标隔离", true, None::<&str>)?;
            let start_ss_item =
                MenuItem::with_id(app, "start_ss", "启动全部屏保", true, None::<&str>)?;
            let stop_ss_item =
                MenuItem::with_id(app, "stop_ss", "停止全部屏保", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &toggle_item,
                    &start_ss_item,
                    &stop_ss_item,
                    &quit_item,
                ],
            )?;

            let state_tray = state.clone();
            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip("DisplayDeck")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "toggle_barrier" => {
                        let new_val = {
                            let mut cfg = state_tray.config.write();
                            cfg.barrier.enabled = !cfg.barrier.enabled;
                            state_tray.barrier.update_config(cfg.barrier.clone());
                            let _ = config::save_config(&cfg);
                            cfg.barrier.enabled
                        };
                        let _ = app.emit("barrier-toggled", new_val);
                    }
                    "start_ss" => {
                        let displays = state_tray.displays_cache.read().clone();
                        let scfg = state_tray.config.read().screensaver.clone();
                        let _ = state_tray.screensaver.start_all(app, &displays, &scfg, false);
                    }
                    "stop_ss" => {
                        state_tray.screensaver.stop_all(app);
                    }
                    "quit" => {
                        state_tray.screensaver.stop_all(app);
                        platform::restore_all_taskbars();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    // Minimize to tray instead of quitting so mouse barrier & idle screensaver keep running
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_platform_info,
            get_displays,
            get_app_config,
            set_display_mode,
            set_display_scale,
            set_brightness,
            set_contrast,
            set_audio_volume,
            set_wallpaper,
            update_barrier_config,
            toggle_barrier,
            get_barrier_status,
            warp_to_display,
            update_screensaver_config,
            start_screensaver_display,
            stop_screensaver_display,
            start_all_screensavers,
            stop_all_screensavers,
            get_active_screensavers,
            get_screensaver_payload,
            list_scr_files,
            get_taskbar_state,
            set_taskbar_global,
            set_taskbar_position,
            set_per_monitor_taskbar,
            restart_taskbar_shell,
            list_running_apps,
            update_app_routing_config,
            apply_app_rule_now,
            set_ddc_vcp,
            get_ehomewei_status,
            set_ehomewei_item,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DisplayDeck");
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[test]
    #[ignore]
    fn live_probe_displays() {
        let displays = platform::get_displays();
        println!(
            "LIVE_DISPLAYS_JSON={}",
            serde_json::to_string_pretty(&displays).unwrap()
        );
        #[cfg(target_os = "windows")]
        {
            let eps = platform::windows::audio::enumerate_audio_endpoints();
            println!("AUDIO_ENDPOINTS={:#?}", eps);
        }
        let scrs = platform::list_system_scr_files();
        println!("SCR_COUNT={}", scrs.len());
        let tb = platform::get_taskbar_state(&displays);
        println!("TASKBAR_STATE={}", serde_json::to_string_pretty(&tb).unwrap());
        let ehw = ehomewei::query_status();
        println!("EHOMEWEI_STATUS={}", serde_json::to_string_pretty(&ehw).unwrap());
        assert!(!displays.is_empty());
    }

    #[test]
    #[ignore]
    fn live_ehw_roundtrip() {
        let before = ehomewei::query_status();
        assert!(before.connected, "EHOMEWEI private HID not connected");
        let s0 = before.state.expect("no state");
        let original = s0.dcr;
        let toggled = if original == 0 { 1 } else { 0 };
        println!("DCR before={} -> {}", original, toggled);
        let after = ehomewei::set_item(
            ehomewei::PAGE_MAIN,
            ehomewei::ITEM_DCR,
            toggled,
            false,
        )
        .expect("set DCR failed");
        assert_eq!(after.state.unwrap().dcr, toggled);
        println!("DCR toggled OK");
        let restored = ehomewei::set_item(
            ehomewei::PAGE_MAIN,
            ehomewei::ITEM_DCR,
            original,
            false,
        )
        .expect("restore DCR failed");
        assert_eq!(restored.state.unwrap().dcr, original);
        println!("DCR restored OK");
    }

    #[test]
    #[ignore]
    fn live_ddc_write_same_value() {        let displays = platform::get_displays();
        for d in &displays {
            if !d.ddc.available {
                continue;
            }
            if let Some(cur) = d.ddc.color_temp_current {
                println!("DDC 0x14 write same value {} on {}", cur, d.name);
                let res = platform::set_ddc_vcp(&d.id, 0x14, cur).expect("DDC write failed");
                println!("  colorTempCurrent={:?}", res.color_temp_current);
            }
            if let Some(cur) = d.ddc.sharpness_current {
                println!("DDC 0x87 write same value {} on {}", cur, d.name);
                let res = platform::set_ddc_vcp(&d.id, 0x87, cur).expect("DDC write failed");
                println!("  sharpnessCurrent={:?}", res.sharpness_current);
            }
        }
    }

    #[test]
    #[ignore]
    fn live_hdr_test() {
        #[cfg(target_os = "windows")]
        {
            let displays = platform::get_displays();
            let target = displays
                .iter()
                .find(|d| d.manufacturer_code == "RTK" || d.name.contains("Monitor"))
                .expect("EHOMEWEI monitor not found");
            println!(
                "TARGET name={} id={} hdrEnabled={} hdrSupported={}",
                target.name, target.id, target.hdr_enabled, target.hdr_supported
            );
            let dump = |tag: &str| {
                let st = ehomewei::query_status();
                let disp = platform::get_displays();
                let de = disp
                    .iter()
                    .find(|d| d.id == target.id)
                    .map(|d| (d.hdr_enabled, d.hdr_supported, d.connection_type.clone()));
                println!(
                    "[{}] ehw hdrSwitch={:?} hdrStatus={:?}; win={:?}",
                    tag,
                    st.state.as_ref().map(|s| s.hdr_switch),
                    st.state.as_ref().map(|s| s.hdr_status),
                    de
                );
            };
            dump("before");
            if !target.hdr_enabled {
                println!("enabling Windows HDR for target...");
                match platform::windows::display::set_hdr_state(&target.id, true) {
                    Ok(_) => println!("set_hdr_state(true) OK"),
                    Err(e) => println!("set_hdr_state(true) ERR: {}", e),
                }
                std::thread::sleep(Duration::from_millis(1500));
                dump("after win hdr on");
                if let Ok(st) = ehomewei::set_item(3, 2, 1, false) {
                    println!(
                        "after write hdrSwitch=1: switch={:?} status={:?}",
                        st.state.as_ref().map(|s| s.hdr_switch),
                        st.state.as_ref().map(|s| s.hdr_status)
                    );
                }
                dump("after write+on");
                println!("restoring Windows HDR off...");
                let _ = platform::windows::display::set_hdr_state(&target.id, false);
                std::thread::sleep(Duration::from_millis(1200));
                dump("after restore");
            }
        }
    }

    #[test]
    #[ignore]
    fn live_hdr_with_windows_hdr() {
        #[cfg(target_os = "windows")]
        {
            let displays = platform::get_displays();
            let target = displays
                .iter()
                .find(|d| d.manufacturer_code == "RTK" || d.name.contains("Monitor"))
                .expect("EHOMEWEI monitor not found");
            println!(
                "TARGET {} hdrEnabled={} hdrSupported={}",
                target.name, target.hdr_enabled, target.hdr_supported
            );
            let orig_win_hdr = target.hdr_enabled;
            if !target.hdr_enabled {
                match platform::windows::display::set_hdr_state(&target.id, true) {
                    Ok(_) => println!("win HDR ON"),
                    Err(e) => println!("win HDR ON err: {}", e),
                }
                std::thread::sleep(Duration::from_millis(2000));
            }
            let st = ehomewei::query_status();
            println!(
                "winhdr=on ehw switch={:?} status={:?}",
                st.state.as_ref().map(|s| s.hdr_switch),
                st.state.as_ref().map(|s| s.hdr_status)
            );
            for val in [2u8, 1u8] {
                match ehomewei::set_item(3, 2, val, false) {
                    Ok(st) => println!(
                        "after write {} -> switch={:?} status={:?}",
                        val,
                        st.state.as_ref().map(|s| s.hdr_switch),
                        st.state.as_ref().map(|s| s.hdr_status)
                    ),
                    Err(e) => println!("write {} err: {}", val, e),
                }
                for i in 0..4 {
                    std::thread::sleep(Duration::from_millis(800));
                    let st = ehomewei::query_status();
                    println!(
                        "  val {} poll {} switch={:?} status={:?} connected={}",
                        val,
                        i,
                        st.state.as_ref().map(|s| s.hdr_switch),
                        st.state.as_ref().map(|s| s.hdr_status),
                        st.connected
                    );
                }
            }
            // 还原现场
            if !orig_win_hdr {
                let _ = platform::windows::display::set_hdr_state(&target.id, false);
                std::thread::sleep(Duration::from_millis(1200));
            }
            let st = ehomewei::query_status();
            if st.state.map(|s| s.hdr_switch) != Some(1) {
                let _ = ehomewei::set_item(3, 2, 1, false);
                println!("restored hdrSwitch=1");
            }
        }
    }

    #[test]
    #[ignore]
    fn live_hdr_toggle() {
        let before = ehomewei::query_status();
        assert!(before.connected, "EHOMEWEI private HID not connected");
        let orig = before.state.expect("no state").hdr_switch;
        println!("HDR orig hdrSwitch={}", orig);
        if orig != 1 {
            let _ = ehomewei::set_item(3, 2, 1, false);
        }
        // 本机 Q3 Pro 实测：hdrSwitch 0 = 开（hdrStatus=1），1 = 关（hdrStatus=0）
        let on = ehomewei::set_item(3, 2, 0, false).expect("write hdrSwitch=0 failed");
        let st = on.state.expect("no state after on");
        println!("write 0 -> hdrSwitch={} hdrStatus={}", st.hdr_switch, st.hdr_status);
        assert_eq!(st.hdr_switch, 0);
        assert_eq!(st.hdr_status, 1);
        let off = ehomewei::set_item(3, 2, 1, false).expect("write hdrSwitch=1 failed");
        let st2 = off.state.expect("no state after off");
        println!("write 1 -> hdrSwitch={} hdrStatus={}", st2.hdr_switch, st2.hdr_status);
        assert_eq!(st2.hdr_switch, 1);
        assert_eq!(st2.hdr_status, 0);
    }
}

