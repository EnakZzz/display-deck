pub mod barrier;
pub mod config;
pub mod edid;
pub mod ehomewei;
pub mod gesture;
pub mod models;
pub mod platform;
pub mod screensaver;
pub mod wallpaper_engine;

use crate::barrier::BarrierEngine;
use crate::models::{
    AppConfig, AppRoutingConfig, AppWindowRule, BarrierConfig, BarrierStatus, DdcExtras,
    DisplayInfo, DockAppItem, EhomeweiStatus, GestureConfig, HostHardwareInfo,
    MultiMonitorTaskbarAppMode, PerMonitorTaskbarVisibility, RunningAppInfo, ScrFileInfo,
    ScreensaverGlobalConfig, SplitZone, TaskbarPosition, TaskbarSystemState,
    WallpaperEngineStatus, WallpaperFit,
};
use crate::screensaver::{list_folder_images, ScreensaverManager, ScreensaverPayload};
use parking_lot::RwLock;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

static ALLOW_EXIT: AtomicBool = AtomicBool::new(false);

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_skip_taskbar(false);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[cfg(target_os = "windows")]
fn ensure_single_instance() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    let mutex_name: Vec<u16> = "Local\\DisplayDeck_SingleInstance_Mutex"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        if let Ok(h) = CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) {
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let title: Vec<u16> = "DisplayDeck".encode_utf16().chain(Some(0)).collect();
                if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
                    if !hwnd.0.is_null() {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
                return false;
            }
            // Intentionally keep mutex handle alive for the lifetime of the process
            let _ = h;
        }
    }
    true
}

#[cfg(not(target_os = "windows"))]
fn ensure_single_instance() -> bool {
    true
}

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
async fn get_displays(
    state: State<'_, Arc<AppState>>,
    force_refresh: Option<bool>,
) -> Result<Vec<DisplayInfo>, String> {
    if !force_refresh.unwrap_or(false) {
        let cached = state.displays_cache.read();
        if !cached.is_empty() {
            return Ok(cached.clone());
        }
    }
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || refresh_displays_internal(&st))
        .await
        .map_err(|e| format!("读取显示器任务异常: {}", e))
}

fn refresh_displays_internal(state: &Arc<AppState>) -> Vec<DisplayInfo> {
    let displays = platform::get_displays();
    let rects = displays.iter().map(|d| (d.id.clone(), d.bounds)).collect();
    state.barrier.update_monitors(rects);
    *state.displays_cache.write() = displays.clone();
    sync_gesture_target(state, &displays);
    displays
}

fn resolve_gesture_target_display(
    state: &Arc<AppState>,
    displays: &[DisplayInfo],
) -> Option<DisplayInfo> {
    let gcfg = state.config.read().gesture.clone();
    if let Some(ref tid) = gcfg.target_display_id {
        if let Some(d) = displays.iter().find(|d| &d.id == tid) {
            return Some(d.clone());
        }
    }
    // Default to first touch-capable display (e.g. portable touchscreen #3), else last non-primary display
    displays
        .iter()
        .find(|d| d.touch.supported)
        .or_else(|| displays.iter().rev().find(|d| !d.is_primary))
        .or_else(|| displays.first())
        .cloned()
}

fn sync_gesture_target(state: &Arc<AppState>, displays: &[DisplayInfo]) {
    let gcfg = state.config.read().gesture.clone();
    let rect = resolve_gesture_target_display(state, displays).map(|d| d.bounds);
    gesture::update_state(gcfg, rect);
}

fn open_arc_dock_overlay(app: &AppHandle, state: &Arc<AppState>) -> Result<(), String> {
    let displays = state.displays_cache.read().clone();
    let target = resolve_gesture_target_display(state, &displays)
        .ok_or_else(|| "未找到目标显示器".to_string())?;
    let bounds = target.work_area;

    if let Some(win) = app.get_webview_window("arc-dock") {
        let _ = win.show();
        let _ = platform::position_webview_on_rect(&win, bounds);
        let _ = win.set_always_on_top(true);
        let _ = win.set_focus();
        let _ = app.emit("arc-dock-opened", &target.id);
        return Ok(());
    }

    let url = format!("index.html?dock=1");
    let win = tauri::WebviewWindowBuilder::new(app, "arc-dock", tauri::WebviewUrl::App(url.into()))
        .title("DisplayDeck Arc Dock")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()
        .map_err(|e| format!("创建弧形 Dock 窗口失败: {}", e))?;

    let _ = win.show();
    let _ = platform::position_webview_on_rect(&win, bounds);
    let _ = win.set_always_on_top(true);
    let _ = win.set_focus();
    let win_c = win.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(90));
        let _ = platform::position_webview_on_rect(&win_c, bounds);
    });
    let _ = app.emit("arc-dock-opened", &target.id);
    Ok(())
}

fn close_arc_dock_overlay(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("arc-dock") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn get_app_config(state: State<'_, Arc<AppState>>) -> AppConfig {
    state.config.read().clone()
}

#[tauri::command]
async fn set_display_mode(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    width: u32,
    height: u32,
    refresh_rate_hz: u32,
) -> Result<Vec<DisplayInfo>, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        platform::set_display_mode(&display_id, width, height, refresh_rate_hz)?;
        std::thread::sleep(Duration::from_millis(180));
        Ok(refresh_displays_internal(&st))
    })
    .await
    .map_err(|e| format!("切换显示模式任务异常: {}", e))?
}

#[tauri::command]
async fn set_display_scale(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    scale_percent: u32,
) -> Result<Vec<DisplayInfo>, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        platform::set_display_scale(&display_id, scale_percent)?;
        std::thread::sleep(Duration::from_millis(120));
        Ok(refresh_displays_internal(&st))
    })
    .await
    .map_err(|e| format!("设置缩放任务异常: {}", e))?
}

#[tauri::command]
async fn set_display_hdr(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    enabled: bool,
) -> Result<Vec<DisplayInfo>, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        platform::set_display_hdr(&display_id, enabled)?;
        std::thread::sleep(Duration::from_millis(350));
        Ok(refresh_displays_internal(&st))
    })
    .await
    .map_err(|e| format!("切换 HDR 任务异常: {}", e))?
}

#[tauri::command]
async fn set_brightness(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    value: u32,
) -> Result<(), String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        platform::set_brightness(&display_id, value)?;
        let mut cache = st.displays_cache.write();
        if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
            d.brightness.current = Some(value.min(100));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("设置亮度任务异常: {}", e))?
}

#[tauri::command]
async fn set_contrast(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    value: u32,
) -> Result<(), String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        platform::set_contrast(&display_id, value)?;
        let mut cache = st.displays_cache.write();
        if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
            d.brightness.contrast_current = Some(value.min(100));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("设置对比度任务异常: {}", e))?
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
async fn start_screensaver_display(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    display_id: String,
) -> Result<(), String> {
    let cached = state.displays_cache.read().clone();
    let displays = if cached.is_empty() {
        let st = state.inner().clone();
        tauri::async_runtime::spawn_blocking(move || refresh_displays_internal(&st))
            .await
            .map_err(|e| format!("读取显示器失败: {}", e))?
    } else {
        cached
    };
    let disp = displays
        .iter()
        .find(|d| d.id == display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?
        .clone();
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
        .start_for_display(&app, &disp, &dcfg, false)
}

#[tauri::command]
async fn stop_screensaver_display(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    display_id: String,
) -> Result<(), String> {
    state.screensaver.stop_for_display(&app, &display_id);
    Ok(())
}

#[tauri::command]
async fn start_all_screensavers(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let cached = state.displays_cache.read().clone();
    let displays = if cached.is_empty() {
        let st = state.inner().clone();
        tauri::async_runtime::spawn_blocking(move || refresh_displays_internal(&st))
            .await
            .map_err(|e| format!("读取显示器失败: {}", e))?
    } else {
        cached
    };
    let scfg = state.config.read().screensaver.clone();
    state.screensaver.start_all(&app, &displays, &scfg, false)
}

#[tauri::command]
async fn stop_all_screensavers(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    state.screensaver.stop_all(&app);
    Ok(())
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
async fn restart_taskbar_shell(
    state: State<'_, Arc<AppState>>,
) -> Result<TaskbarSystemState, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        platform::apply_taskbar_shell_restart()?;
        std::thread::sleep(Duration::from_millis(800));
        let displays = refresh_displays_internal(&st);
        Ok(platform::get_taskbar_state(&displays))
    })
    .await
    .map_err(|e| format!("重启资源管理器任务异常: {}", e))?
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
async fn set_ddc_vcp(
    state: State<'_, Arc<AppState>>,
    display_id: String,
    code: u8,
    value: u32,
) -> Result<DdcExtras, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let extras = platform::set_ddc_vcp(&display_id, code, value)?;
        let mut cache = st.displays_cache.write();
        if let Some(d) = cache.iter_mut().find(|d| d.id == display_id) {
            d.ddc = extras.clone();
        }
        Ok(extras)
    })
    .await
    .map_err(|e| format!("DDC 控制任务异常: {}", e))?
}

#[tauri::command]
async fn get_host_hardware_info() -> Result<HostHardwareInfo, String> {
    tauri::async_runtime::spawn_blocking(platform::get_host_hardware_info)
        .await
        .map_err(|e| format!("读取主机硬件与接口信息异常: {}", e))
}

#[tauri::command]
fn update_gesture_config(
    state: State<'_, Arc<AppState>>,
    gesture_config: GestureConfig,
) -> Result<(), String> {
    {
        let mut cfg = state.config.write();
        cfg.gesture = gesture_config;
        config::save_config(&cfg)?;
    }
    let displays = state.displays_cache.read().clone();
    sync_gesture_target(state.inner(), &displays);
    Ok(())
}

#[tauri::command]
async fn show_arc_dock(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    open_arc_dock_overlay(&app, state.inner())
}

#[tauri::command]
async fn hide_arc_dock(app: AppHandle) -> Result<(), String> {
    close_arc_dock_overlay(&app);
    Ok(())
}

#[tauri::command]
async fn get_dock_apps(state: State<'_, Arc<AppState>>) -> Result<Vec<DockAppItem>, String> {
    let displays = state.displays_cache.read().clone();
    let target = resolve_gesture_target_display(state.inner(), &displays)
        .ok_or_else(|| "未找到目标显示器".to_string())?;
    tauri::async_runtime::spawn_blocking(move || platform::list_dock_apps(&target))
        .await
        .map_err(|e| format!("读取运行中应用失败: {}", e))
}

#[tauri::command]
async fn activate_dock_app(app: AppHandle, hwnd: isize) -> Result<(), String> {
    close_arc_dock_overlay(&app);
    tauri::async_runtime::spawn_blocking(move || platform::activate_window(hwnd))
        .await
        .map_err(|e| format!("激活窗口失败: {}", e))?
}

#[tauri::command]
async fn snap_dock_app(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    hwnd: isize,
    zone: SplitZone,
) -> Result<(), String> {
    close_arc_dock_overlay(&app);
    let displays = state.displays_cache.read().clone();
    let target = resolve_gesture_target_display(state.inner(), &displays)
        .ok_or_else(|| "未找到目标显示器".to_string())?;
    tauri::async_runtime::spawn_blocking(move || platform::snap_window_to_zone(hwnd, &target, zone))
        .await
        .map_err(|e| format!("窗口分屏失败: {}", e))?
}

#[tauri::command]
async fn minimize_gesture_display(state: State<'_, Arc<AppState>>) -> Result<u32, String> {
    let displays = state.displays_cache.read().clone();
    let target = resolve_gesture_target_display(state.inner(), &displays)
        .ok_or_else(|| "未找到目标显示器".to_string())?;
    tauri::async_runtime::spawn_blocking(move || platform::minimize_display_windows(&target))
        .await
        .map_err(|e| format!("最小化目标屏窗口失败: {}", e))
}

#[tauri::command]
fn get_system_edge_swipe_disabled() -> bool {
    platform::is_system_edge_swipe_disabled()
}

#[tauri::command]
async fn set_system_edge_swipe_disabled(disable: bool) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || platform::set_system_edge_swipe_disabled(disable))
        .await
        .map_err(|e| format!("修改系统边缘滑动策略异常: {}", e))?
}

#[tauri::command]
async fn get_wallpaper_engine_status() -> Result<WallpaperEngineStatus, String> {
    tauri::async_runtime::spawn_blocking(wallpaper_engine::query_status)
        .await
        .map_err(|e| format!("读取 Wallpaper Engine 状态失败: {}", e))
}

#[tauri::command]
async fn apply_we_wallpaper(
    display_index: u32,
    project_json_path: String,
) -> Result<WallpaperEngineStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        wallpaper_engine::apply_wallpaper(display_index, &project_json_path)?;
        std::thread::sleep(Duration::from_millis(400));
        Ok(wallpaper_engine::query_status())
    })
    .await
    .map_err(|e| format!("应用 Wallpaper Engine 壁纸异常: {}", e))?
}

#[tauri::command]
async fn close_we_wallpaper(display_index: u32) -> Result<WallpaperEngineStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        wallpaper_engine::close_wallpaper(display_index)?;
        std::thread::sleep(Duration::from_millis(350));
        Ok(wallpaper_engine::query_status())
    })
    .await
    .map_err(|e| format!("移除 Wallpaper Engine 壁纸异常: {}", e))?
}

#[tauri::command]
async fn control_we_playback(action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || wallpaper_engine::control_playback(&action))
        .await
        .map_err(|e| format!("控制 Wallpaper Engine 播放异常: {}", e))?
}

#[tauri::command]
async fn get_ehomewei_status() -> Result<EhomeweiStatus, String> {
    tauri::async_runtime::spawn_blocking(ehomewei::query_status)
        .await
        .map_err(|e| format!("读取 EHOMEWEI 状态任务异常: {}", e))
}

#[tauri::command]
async fn set_ehomewei_item(
    state: State<'_, Arc<AppState>>,
    page: u8,
    item: u8,
    value: u8,
    confirmed: Option<bool>,
) -> Result<EhomeweiStatus, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        // UltraHDR (page 3, item 2):
        // - 写 1（关）时：先关闭对应屏幕的 Windows HDR，再关闭面板 UltraHDR
        // - 写 0（开）时：先开启面板 UltraHDR（面板会切换带 HDR 的 EDID），再自动开启 Windows HDR，防止 SDR 信号导致闪屏
        let is_hdr_toggle = page == ehomewei::PAGE_HDR && item == ehomewei::ITEM_HDR_SWITCH;
        let find_ehw_display_id = || -> Option<String> {
            let cache = st.displays_cache.read();
            cache
                .iter()
                .find(|d| d.manufacturer_code.eq_ignore_ascii_case("RTK"))
                .map(|d| d.id.clone())
        };

        if is_hdr_toggle && value == 1 {
            if let Some(id) = find_ehw_display_id() {
                let _ = platform::set_display_hdr(&id, false);
                std::thread::sleep(Duration::from_millis(300));
            }
        }

        let res = ehomewei::set_item(page, item, value, confirmed.unwrap_or(false))?;

        if is_hdr_toggle && value == 0 {
            // 等待面板切出带 HDR 元数据的 EDID 后，自动开启 Windows HDR
            std::thread::sleep(Duration::from_millis(1200));
            let displays = refresh_displays_internal(&st);
            if let Some(target) = displays
                .iter()
                .find(|d| d.manufacturer_code.eq_ignore_ascii_case("RTK"))
            {
                let _ = platform::set_display_hdr(&target.id, true);
                std::thread::sleep(Duration::from_millis(400));
                let _ = refresh_displays_internal(&st);
            }
        } else if is_hdr_toggle {
            let _ = refresh_displays_internal(&st);
        }

        Ok(res)
    })
    .await
    .map_err(|e| format!("写入 EHOMEWEI 菜单项任务异常: {}", e))?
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
    if !ensure_single_instance() {
        return;
    }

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

            // Edge swipe gesture dispatcher thread (never blocks WH_MOUSE_LL)
            let (gtx, grx) = std::sync::mpsc::channel::<gesture::EdgeGesture>();
            gesture::set_sender(gtx);
            {
                let app_g = app.handle().clone();
                let st_g = state.clone();
                std::thread::Builder::new()
                    .name("displaydeck-gesture-dispatch".into())
                    .spawn(move || {
                        while let Ok(ev) = grx.recv() {
                            let displays = st_g.displays_cache.read().clone();
                            let Some(target) = resolve_gesture_target_display(&st_g, &displays) else {
                                continue;
                            };
                            match ev {
                                gesture::EdgeGesture::LeftSwipeIn => {
                                    let app_h = app_g.clone();
                                    let st_c = st_g.clone();
                                    tauri::async_runtime::spawn(async move {
                                        let _ = open_arc_dock_overlay(&app_h, &st_c);
                                    });
                                }
                                gesture::EdgeGesture::BottomSwipeUp => {
                                    close_arc_dock_overlay(&app_g);
                                    let _ = platform::minimize_display_windows(&target);
                                }
                                gesture::EdgeGesture::TopSwipeDown => {
                                    close_arc_dock_overlay(&app_g);
                                    let app_h = app_g.clone();
                                    let st_c = st_g.clone();
                                    tauri::async_runtime::spawn(async move {
                                        let mut dcfg = st_c
                                            .config
                                            .read()
                                            .screensaver
                                            .per_display
                                            .get(&target.id)
                                            .cloned()
                                            .unwrap_or_default();
                                        // If user hasn't picked a screensaver mode yet, default to clock so swipe-down always works
                                        if dcfg.mode == crate::models::ScreensaverMode::Off {
                                            dcfg.mode = crate::models::ScreensaverMode::Clock;
                                        }
                                        let _ = st_c
                                            .screensaver
                                            .start_for_display(&app_h, &target, &dcfg, false);
                                    });
                                }
                            }
                        }
                    })
                    .ok();
            }

            // Build System Tray (daemon)
            let show_item = MenuItem::with_id(app, "show", "打开 DisplayDeck", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "toggle_barrier", "切换鼠标隔离", true, None::<&str>)?;
            let start_ss_item =
                MenuItem::with_id(app, "start_ss", "启动全部屏保", true, None::<&str>)?;
            let stop_ss_item =
                MenuItem::with_id(app, "stop_ss", "停止全部屏保", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 (Exit)", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &toggle_item,
                    &start_ss_item,
                    &stop_ss_item,
                    &sep,
                    &quit_item,
                ],
            )?;

            let state_tray = state.clone();
            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("DisplayDeck (后台运行中)")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        show_main_window(app);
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
                        let app_h = app.clone();
                        let st = state_tray.clone();
                        tauri::async_runtime::spawn(async move {
                            let displays = st.displays_cache.read().clone();
                            let scfg = st.config.read().screensaver.clone();
                            let _ = st.screensaver.start_all(&app_h, &displays, &scfg, false);
                        });
                    }
                    "stop_ss" => {
                        state_tray.screensaver.stop_all(app);
                    }
                    "quit" => {
                        ALLOW_EXIT.store(true, Ordering::SeqCst);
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
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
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
                    // Hide into system tray daemon instead of exiting
                    api.prevent_close();
                    let _ = window.hide();
                    let _ = window.set_skip_taskbar(true);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_platform_info,
            get_displays,
            get_app_config,
            set_display_mode,
            set_display_scale,
            set_display_hdr,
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
            get_host_hardware_info,
            update_gesture_config,
            show_arc_dock,
            hide_arc_dock,
            get_dock_apps,
            activate_dock_app,
            snap_dock_app,
            minimize_gesture_display,
            get_system_edge_swipe_disabled,
            set_system_edge_swipe_disabled,
            get_wallpaper_engine_status,
            apply_we_wallpaper,
            close_we_wallpaper,
            control_we_playback,
            get_ehomewei_status,
            set_ehomewei_item,
        ])
        .build(tauri::generate_context!())
        .expect("error while building DisplayDeck")
        .run(|_app_handle, event| {
            if let RunEvent::ExitRequested { api, .. } = event {
                if !ALLOW_EXIT.load(Ordering::SeqCst) {
                    api.prevent_exit();
                }
            }
        });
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
        let host = platform::get_host_hardware_info();
        println!("HOST_HARDWARE={}", serde_json::to_string_pretty(&host).unwrap());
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
}

