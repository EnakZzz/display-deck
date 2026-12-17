use crate::barrier::BarrierEngine;
use crate::models::{
    AppRoutingConfig, AppWindowRule, DdcExtras, DisplayInfo, DockAppItem, HostHardwareInfo,
    MultiMonitorTaskbarAppMode, PerMonitorTaskbarConfig, Rect, RunningAppInfo, ScrFileInfo,
    SplitZone, TaskbarPosition, TaskbarSystemState, WallpaperFit,
};
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

pub fn platform_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "unsupported"
    }
}

pub fn get_displays() -> Vec<DisplayInfo> {
    #[cfg(target_os = "windows")]
    {
        windows::display::get_displays()
    }
    #[cfg(target_os = "macos")]
    {
        macos::display::get_displays()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Vec::new()
    }
}

pub fn set_display_mode(
    display_id: &str,
    width: u32,
    height: u32,
    refresh_rate_hz: u32,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::display::set_display_mode(display_id, width, height, refresh_rate_hz)
    }
    #[cfg(target_os = "macos")]
    {
        macos::display::set_display_mode(display_id, width, height, refresh_rate_hz)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (display_id, width, height, refresh_rate_hz);
        Err("Unsupported platform".into())
    }
}

pub fn set_display_scale(display_id: &str, scale_percent: u32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::display::set_display_scale(display_id, scale_percent)
    }
    #[cfg(target_os = "macos")]
    {
        macos::display::set_display_scale(display_id, scale_percent)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (display_id, scale_percent);
        Err("Unsupported platform".into())
    }
}

pub fn set_display_hdr(display_id: &str, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::display::set_hdr_state(display_id, enabled)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (display_id, enabled);
        Err("Windows HDR 开关目前仅支持 Windows".into())
    }
}

pub fn set_brightness(display_id: &str, value: u32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::brightness::set_brightness(display_id, value)
    }
    #[cfg(target_os = "macos")]
    {
        macos::brightness::set_brightness(display_id, value)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (display_id, value);
        Err("Unsupported platform".into())
    }
}

pub fn set_contrast(display_id: &str, value: u32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::brightness::set_contrast(display_id, value)
    }
    #[cfg(target_os = "macos")]
    {
        macos::brightness::set_contrast(display_id, value)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (display_id, value);
        Err("Unsupported platform".into())
    }
}

pub fn set_audio_volume(
    endpoint_id: &str,
    volume: u32,
    muted: Option<bool>,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::audio::set_audio_volume(endpoint_id, volume, muted)
    }
    #[cfg(target_os = "macos")]
    {
        macos::audio::set_audio_volume(endpoint_id, volume, muted)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (endpoint_id, volume, muted);
        Err("Unsupported platform".into())
    }
}

pub fn set_wallpaper(display_id: &str, path: &str, fit: WallpaperFit) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::wallpaper::set_wallpaper(display_id, path, fit)
    }
    #[cfg(target_os = "macos")]
    {
        macos::wallpaper::set_wallpaper(display_id, path, fit)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (display_id, path, fit);
        Err("Unsupported platform".into())
    }
}

pub fn start_mouse_barrier(engine: Arc<BarrierEngine>) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::raw_touch::start_raw_touch_listener();
        windows::mouse_hook::start_mouse_barrier(engine)
    }
    #[cfg(target_os = "macos")]
    {
        macos::mouse_hook::start_mouse_barrier(engine)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = engine;
        Ok(())
    }
}

pub fn warp_cursor(x: i32, y: i32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::mouse_hook::warp_cursor(x, y)
    }
    #[cfg(target_os = "macos")]
    {
        macos::mouse_hook::warp_cursor(x, y)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (x, y);
        Ok(())
    }
}

pub fn get_idle_seconds() -> u64 {
    #[cfg(target_os = "windows")]
    {
        windows::idle::get_idle_seconds()
    }
    #[cfg(target_os = "macos")]
    {
        macos::idle::get_idle_seconds()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        0
    }
}

pub fn accessibility_granted() -> bool {
    #[cfg(target_os = "windows")]
    {
        true
    }
    #[cfg(target_os = "macos")]
    {
        macos::mouse_hook::is_accessibility_granted()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        true
    }
}

pub fn list_system_scr_files() -> Vec<ScrFileInfo> {
    #[cfg(target_os = "windows")]
    {
        windows::scr_host::list_system_scr_files()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

pub fn launch_scr_on_rect(display_id: &str, scr_path: &str, rect: Rect) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::scr_host::launch_scr_on_rect(display_id, scr_path, rect)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (display_id, scr_path, rect);
        Err("Windows .scr screensavers are only supported on Windows".into())
    }
}

pub fn stop_scr_on_display(display_id: &str) {
    #[cfg(target_os = "windows")]
    {
        windows::scr_host::stop_scr_on_display(display_id);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = display_id;
    }
}

pub fn stop_all_scr() {
    #[cfg(target_os = "windows")]
    {
        windows::scr_host::stop_all_scr();
    }
}

pub fn position_webview_on_rect(window: &tauri::WebviewWindow, rect: Rect) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::scr_host::position_webview_on_rect(window, rect)
    }
    #[cfg(target_os = "macos")]
    {
        macos::display::position_webview_on_rect(window, rect)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (window, rect);
        Ok(())
    }
}

pub fn get_taskbar_state(displays: &[DisplayInfo]) -> TaskbarSystemState {
    #[cfg(target_os = "windows")]
    {
        windows::taskbar::get_taskbar_state(displays)
    }
    #[cfg(target_os = "macos")]
    {
        macos::taskbar::get_taskbar_state(displays)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = displays;
        TaskbarSystemState::default()
    }
}

pub fn set_taskbar_global_options(
    auto_hide: Option<bool>,
    show_on_all_displays: Option<bool>,
    multi_monitor_app_mode: Option<MultiMonitorTaskbarAppMode>,
    share_any_window: Option<bool>,
    align_center: Option<bool>,
) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        windows::taskbar::set_taskbar_global_options(
            auto_hide,
            show_on_all_displays,
            multi_monitor_app_mode,
            share_any_window,
            align_center,
        )
    }
    #[cfg(target_os = "macos")]
    {
        macos::taskbar::set_taskbar_global_options(
            auto_hide,
            show_on_all_displays,
            multi_monitor_app_mode,
            share_any_window,
            align_center,
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (
            auto_hide,
            show_on_all_displays,
            multi_monitor_app_mode,
            share_any_window,
            align_center,
        );
        Err("Unsupported platform".into())
    }
}

pub fn set_taskbar_position(
    display_id: Option<&str>,
    is_primary: bool,
    position: TaskbarPosition,
    all_displays: &[DisplayInfo],
) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        windows::taskbar::set_taskbar_position(display_id, is_primary, position, all_displays)
    }
    #[cfg(target_os = "macos")]
    {
        macos::taskbar::set_taskbar_position(display_id, is_primary, position, all_displays)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (display_id, is_primary, position, all_displays);
        Err("Unsupported platform".into())
    }
}

pub fn apply_taskbar_shell_restart() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::taskbar::restart_explorer()
    }
    #[cfg(target_os = "macos")]
    {
        macos::taskbar::restart_dock()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Ok(())
    }
}

pub fn tick_per_monitor_taskbar(
    displays: &[DisplayInfo],
    per_display_cfg: &HashMap<String, PerMonitorTaskbarConfig>,
) {
    #[cfg(target_os = "windows")]
    {
        windows::taskbar::tick_per_monitor_taskbar(displays, per_display_cfg);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (displays, per_display_cfg);
    }
}

pub fn restore_all_taskbars() {
    #[cfg(target_os = "windows")]
    {
        windows::taskbar::restore_all_taskbars();
    }
}

pub fn list_running_apps(displays: &[DisplayInfo]) -> Vec<RunningAppInfo> {
    #[cfg(target_os = "windows")]
    {
        windows::app_routing::list_running_apps(displays)
    }
    #[cfg(target_os = "macos")]
    {
        macos::app_routing::list_running_apps(displays)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = displays;
        Vec::new()
    }
}

pub fn tick_app_routing(displays: &[DisplayInfo], cfg: &AppRoutingConfig) {
    #[cfg(target_os = "windows")]
    {
        windows::app_routing::tick_app_routing(displays, cfg);
    }
    #[cfg(target_os = "macos")]
    {
        macos::app_routing::tick_app_routing(displays, cfg);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (displays, cfg);
    }
}

pub fn apply_app_rule_now(displays: &[DisplayInfo], rule: &AppWindowRule) -> Result<u32, String> {
    #[cfg(target_os = "windows")]
    {
        windows::app_routing::apply_rule_now(displays, rule)
    }
    #[cfg(target_os = "macos")]
    {
        macos::app_routing::apply_rule_now(displays, rule)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (displays, rule);
        Err("Unsupported platform".into())
    }
}

pub fn set_ddc_vcp(display_id: &str, code: u8, value: u32) -> Result<DdcExtras, String> {
    #[cfg(target_os = "windows")]
    {
        windows::ddc::set_ddc_vcp(display_id, code, value)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (display_id, code, value);
        Err("扩展 DDC/CI 控制目前仅支持 Windows".into())
    }
}

pub fn get_host_hardware_info() -> HostHardwareInfo {
    #[cfg(target_os = "windows")]
    {
        windows::host_info::get_host_hardware_info()
    }
    #[cfg(not(target_os = "windows"))]
    {
        HostHardwareInfo {
            has_dp_alt_type_c: cfg!(target_os = "macos"),
            type_c_note: if cfg!(target_os = "macos") {
                "macOS 雷电 / USB-C 接口默认支持 DP Alt Mode 视频输出".to_string()
            } else {
                String::new()
            },
            ..Default::default()
        }
    }
}

pub fn list_dock_apps(target_display: &DisplayInfo) -> Vec<DockAppItem> {
    #[cfg(target_os = "windows")]
    {
        windows::dock::list_dock_apps(target_display)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = target_display;
        Vec::new()
    }
}

pub fn activate_window(hwnd: isize) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::dock::activate_window(hwnd)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
        Err("当前平台暂不支持窗口激活".into())
    }
}

pub fn snap_window_to_zone(
    hwnd: isize,
    target_display: &DisplayInfo,
    zone: SplitZone,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::dock::snap_window_to_zone(hwnd, target_display, zone)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, target_display, zone);
        Err("当前平台暂不支持拖动分屏".into())
    }
}

pub fn minimize_display_windows(target_display: &DisplayInfo) -> u32 {
    #[cfg(target_os = "windows")]
    {
        windows::dock::minimize_display_windows(target_display)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = target_display;
        0
    }
}

pub fn is_system_edge_swipe_disabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::dock::is_system_edge_swipe_disabled()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn set_system_edge_swipe_disabled(disable: bool) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        windows::dock::set_system_edge_swipe_disabled(disable)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = disable;
        Err("仅支持 Windows".into())
    }
}
