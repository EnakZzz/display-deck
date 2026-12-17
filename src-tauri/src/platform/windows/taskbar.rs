use crate::models::{
    DisplayInfo, MultiMonitorTaskbarAppMode, PerMonitorTaskbarConfig, PerMonitorTaskbarVisibility,
    Rect, TaskbarPosition, TaskbarSystemState,
};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, REG_BINARY, REG_DWORD, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowRect,
    IsWindowVisible, SendMessageTimeoutW, ShowWindow, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_HIDE,
    SW_SHOWNA, WM_SETTINGCHANGE,
};

const ADV_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const STUCK_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3";
const MM_STUCK_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\MMStuckRects3";

#[derive(Default)]
struct PerMonitorRuntime {
    hidden_hwnds: HashSet<isize>,
    known_thickness: HashMap<String, i32>,
    known_edge: HashMap<String, TaskbarPosition>,
    last_active_hover: HashMap<String, Instant>,
}

static RUNTIME: OnceLock<Mutex<PerMonitorRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<PerMonitorRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(PerMonitorRuntime::default()))
}

fn edge_byte_to_pos(b: u8) -> TaskbarPosition {
    match b {
        0 => TaskbarPosition::Left,
        1 => TaskbarPosition::Top,
        2 => TaskbarPosition::Right,
        _ => TaskbarPosition::Bottom,
    }
}

fn pos_to_edge_byte(pos: TaskbarPosition) -> u8 {
    match pos {
        TaskbarPosition::Left => 0,
        TaskbarPosition::Top => 1,
        TaskbarPosition::Right => 2,
        TaskbarPosition::Bottom => 3,
    }
}

/// Extracts `HWID#INSTANCE` (e.g. `DEL42D0#5&202a0b96&0&UID4355`) from CCD `monitorDevicePath`.
fn extract_mm_stuck_key(display_id: &str) -> Option<String> {
    let parts: Vec<&str> = display_id.split('#').collect();
    if parts.len() >= 3 && !parts[1].is_empty() && !parts[2].is_empty() {
        Some(format!("{}#{}", parts[1], parts[2]))
    } else {
        None
    }
}

pub fn get_taskbar_state(displays: &[DisplayInfo]) -> TaskbarSystemState {
    let stuck_bytes = read_hkcu_binary(STUCK_KEY, "Settings");
    let primary_pos = stuck_bytes
        .as_deref()
        .and_then(|b| b.get(12).copied())
        .map(edge_byte_to_pos)
        .unwrap_or(TaskbarPosition::Bottom);

    let auto_hide_appbar = unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
        (state & (ABS_AUTOHIDE as usize)) != 0
    };
    let auto_hide_reg = stuck_bytes
        .as_deref()
        .and_then(|b| b.get(8).copied())
        .map(|f| (f & 0x01) != 0)
        .unwrap_or(false);
    let auto_hide = auto_hide_appbar || auto_hide_reg;

    let show_on_all_displays = read_hkcu_dword(ADV_KEY, "MMTaskbarEnabled").unwrap_or(1) != 0;
    let multi_monitor_app_mode = match read_hkcu_dword(ADV_KEY, "MMTaskbarMode").unwrap_or(0) {
        1 => MultiMonitorTaskbarAppMode::MainAndOpen,
        2 => MultiMonitorTaskbarAppMode::OpenOnly,
        _ => MultiMonitorTaskbarAppMode::All,
    };
    let share_any_window = read_hkcu_dword(ADV_KEY, "TaskbarSn").unwrap_or(1) != 0;
    let align_center = read_hkcu_dword(ADV_KEY, "TaskbarAl").unwrap_or(1) != 0;

    let mut per_display_positions = HashMap::new();
    for d in displays {
        let pos = if d.is_primary {
            primary_pos
        } else {
            extract_mm_stuck_key(&d.id)
                .and_then(|k| read_hkcu_binary(MM_STUCK_KEY, &k))
                .and_then(|b| b.get(12).copied())
                .map(edge_byte_to_pos)
                .unwrap_or(primary_pos)
        };
        per_display_positions.insert(d.id.clone(), pos);
    }

    TaskbarSystemState {
        position: primary_pos,
        auto_hide,
        show_on_all_displays,
        multi_monitor_app_mode,
        share_any_window,
        align_center,
        per_display_positions,
    }
}

pub fn set_taskbar_global_options(
    auto_hide: Option<bool>,
    show_on_all_displays: Option<bool>,
    multi_monitor_app_mode: Option<MultiMonitorTaskbarAppMode>,
    share_any_window: Option<bool>,
    align_center: Option<bool>,
) -> Result<bool, String> {
    let mut needs_restart = false;

    if let Some(ah) = auto_hide {
        unsafe {
            let mut abd = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                lParam: LPARAM(if ah {
                    (ABS_AUTOHIDE | ABS_ALWAYSONTOP) as isize
                } else {
                    ABS_ALWAYSONTOP as isize
                }),
                ..Default::default()
            };
            SHAppBarMessage(ABM_SETSTATE, &mut abd);
        }
    }

    let mut touched_registry = false;
    if let Some(show_all) = show_on_all_displays {
        write_hkcu_dword(ADV_KEY, "MMTaskbarEnabled", if show_all { 1 } else { 0 })?;
        touched_registry = true;
    }
    if let Some(mode) = multi_monitor_app_mode {
        let val = match mode {
            MultiMonitorTaskbarAppMode::All => 0,
            MultiMonitorTaskbarAppMode::MainAndOpen => 1,
            MultiMonitorTaskbarAppMode::OpenOnly => 2,
        };
        write_hkcu_dword(ADV_KEY, "MMTaskbarMode", val)?;
        touched_registry = true;
    }
    if let Some(share) = share_any_window {
        write_hkcu_dword(ADV_KEY, "TaskbarSn", if share { 1 } else { 0 })?;
        touched_registry = true;
        needs_restart = true;
    }
    if let Some(center) = align_center {
        write_hkcu_dword(ADV_KEY, "TaskbarAl", if center { 1 } else { 0 })?;
        touched_registry = true;
    }

    if touched_registry {
        broadcast_tray_settings_change();
    }

    Ok(needs_restart)
}

pub fn set_taskbar_position(
    display_id: Option<&str>,
    is_primary: bool,
    position: TaskbarPosition,
    all_displays: &[DisplayInfo],
) -> Result<bool, String> {
    let edge = pos_to_edge_byte(position);
    let template = read_hkcu_binary(STUCK_KEY, "Settings").unwrap_or_else(default_stuck_rects_blob);

    match display_id {
        None => {
            // Update global primary StuckRects3 and every monitor's MMStuckRects3 entry
            let mut primary_blob = template.clone();
            if primary_blob.len() > 12 {
                primary_blob[12] = edge;
            }
            write_hkcu_binary(STUCK_KEY, "Settings", &primary_blob)?;

            for d in all_displays {
                if let Some(mm_key) = extract_mm_stuck_key(&d.id) {
                    let mut blob =
                        read_hkcu_binary(MM_STUCK_KEY, &mm_key).unwrap_or_else(|| template.clone());
                    if blob.len() > 12 {
                        blob[12] = edge;
                        let _ = write_hkcu_binary(MM_STUCK_KEY, &mm_key, &blob);
                    }
                }
            }
        }
        Some(target_id) => {
            if is_primary {
                let mut primary_blob = template.clone();
                if primary_blob.len() > 12 {
                    primary_blob[12] = edge;
                }
                write_hkcu_binary(STUCK_KEY, "Settings", &primary_blob)?;
            }
            if let Some(mm_key) = extract_mm_stuck_key(target_id) {
                let mut blob =
                    read_hkcu_binary(MM_STUCK_KEY, &mm_key).unwrap_or_else(|| template.clone());
                if blob.len() > 12 {
                    blob[12] = edge;
                }
                write_hkcu_binary(MM_STUCK_KEY, &mm_key, &blob)?;
            }
        }
    }

    broadcast_tray_settings_change();
    Ok(true)
}

pub fn restart_explorer() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    // Restore any hidden taskbars first so clean state is saved
    restore_all_taskbars();

    // Also stop Windows Widgets board/service so EdgeUI / Widgets policies reload cleanly
    for proc in ["WidgetBoard.exe", "WidgetService.exe", "explorer.exe"] {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/IM", proc])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    std::thread::sleep(Duration::from_millis(400));

    std::process::Command::new("explorer.exe")
        .spawn()
        .map_err(|e| format!("重新启动 explorer.exe 失败: {}", e))?;
    Ok(())
}

/// Live per-monitor taskbar visibility & smart auto-hide controller tick.
pub fn tick_per_monitor_taskbar(
    displays: &[DisplayInfo],
    per_display_cfg: &HashMap<String, PerMonitorTaskbarConfig>,
) {
    let has_any_custom = per_display_cfg
        .values()
        .any(|c| c.visibility != PerMonitorTaskbarVisibility::FollowSystem);

    if !has_any_custom {
        if !runtime().lock().hidden_hwnds.is_empty() {
            restore_all_taskbars();
        }
        return;
    }

    let tray_windows = find_all_taskbar_windows(displays);
    let cursor = unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    };
    let shell_overlay_open = is_shell_popup_foreground();
    let now = Instant::now();

    let mut rt = runtime().lock();

    for (display_id, hwnd_raw, mon_rect) in tray_windows {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let cfg = per_display_cfg
            .get(&display_id)
            .cloned()
            .unwrap_or_default();

        // Capture live taskbar thickness and actual screen edge while visible
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
        if visible {
            if let Some((edge, thick)) = detect_taskbar_edge_and_thickness(hwnd, mon_rect) {
                rt.known_edge.insert(display_id.clone(), edge);
                rt.known_thickness.insert(display_id.clone(), thick);
            }
        }

        match cfg.visibility {
            PerMonitorTaskbarVisibility::FollowSystem => {
                if rt.hidden_hwnds.remove(&hwnd_raw) {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_SHOWNA);
                    }
                }
            }
            PerMonitorTaskbarVisibility::AlwaysVisible => {
                rt.hidden_hwnds.remove(&hwnd_raw);
                if !visible {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_SHOWNA);
                    }
                }
            }
            PerMonitorTaskbarVisibility::Hidden => {
                if visible {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    rt.hidden_hwnds.insert(hwnd_raw);
                }
            }
            PerMonitorTaskbarVisibility::AutoHide => {
                let edge = rt
                    .known_edge
                    .get(&display_id)
                    .copied()
                    .unwrap_or(cfg.position);
                let thickness = rt.known_thickness.get(&display_id).copied().unwrap_or(60);

                let should_show = if let Some((cx, cy)) = cursor {
                    let on_trigger = is_cursor_in_edge_zone(cx, cy, mon_rect, edge, 8);
                    let on_keep_zone =
                        visible && is_cursor_in_edge_zone(cx, cy, mon_rect, edge, thickness + 24);
                    let popup_here = shell_overlay_open && mon_rect.contains(cx, cy);

                    if on_trigger || on_keep_zone || popup_here {
                        rt.last_active_hover.insert(display_id.clone(), now);
                        true
                    } else if let Some(&last) = rt.last_active_hover.get(&display_id) {
                        now.duration_since(last) < Duration::from_millis(420)
                    } else {
                        false
                    }
                } else {
                    false
                };

                if should_show {
                    if !visible {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_SHOWNA);
                        }
                    }
                    rt.hidden_hwnds.remove(&hwnd_raw);
                } else if visible {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    rt.hidden_hwnds.insert(hwnd_raw);
                }
            }
        }
    }
}

pub fn restore_all_taskbars() {
    let mut rt = runtime().lock();
    let hwnds: Vec<isize> = rt.hidden_hwnds.drain().collect();
    for raw in hwnds {
        unsafe {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
    }
}

fn find_all_taskbar_windows(displays: &[DisplayInfo]) -> Vec<(String, isize, Rect)> {
    let mut results = Vec::new();
    let mut candidates: Vec<HWND> = Vec::new();

    unsafe {
        let primary_cls: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        if let Ok(h) = FindWindowW(PCWSTR(primary_cls.as_ptr()), PCWSTR::null()) {
            if !h.0.is_null() {
                candidates.push(h);
            }
        }

        let sec_cls: Vec<u16> = "Shell_SecondaryTrayWnd\0".encode_utf16().collect();
        let mut cur = HWND::default();
        loop {
            match FindWindowExW(HWND::default(), cur, PCWSTR(sec_cls.as_ptr()), PCWSTR::null()) {
                Ok(next) if !next.0.is_null() => {
                    candidates.push(next);
                    cur = next;
                }
                _ => break,
            }
        }
    }

    for hwnd in candidates {
        unsafe {
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let mrect = Rect {
                    x: mi.rcMonitor.left,
                    y: mi.rcMonitor.top,
                    width: mi.rcMonitor.right - mi.rcMonitor.left,
                    height: mi.rcMonitor.bottom - mi.rcMonitor.top,
                };
                // Match to DisplayInfo by exact bounds or closest center
                let matched = displays
                    .iter()
                    .find(|d| d.bounds == mrect)
                    .or_else(|| {
                        let (mcx, mcy) = mrect.center();
                        displays.iter().find(|d| d.bounds.contains(mcx, mcy))
                    });
                if let Some(d) = matched {
                    results.push((d.id.clone(), hwnd.0 as isize, d.bounds));
                }
            }
        }
    }

    results
}

fn detect_taskbar_edge_and_thickness(hwnd: HWND, mon: Rect) -> Option<(TaskbarPosition, i32)> {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return None;
        }
        let w = (r.right - r.left).abs();
        let h = (r.bottom - r.top).abs();
        if w <= 0 || h <= 0 {
            return None;
        }
        if w >= h {
            // Horizontal bar: Top or Bottom
            let dist_top = (r.top - mon.top()).abs();
            let dist_bot = (mon.bottom() - r.bottom).abs();
            let edge = if dist_top < dist_bot {
                TaskbarPosition::Top
            } else {
                TaskbarPosition::Bottom
            };
            Some((edge, h.clamp(32, 140)))
        } else {
            // Vertical bar: Left or Right
            let dist_left = (r.left - mon.left()).abs();
            let dist_right = (mon.right() - r.right).abs();
            let edge = if dist_left < dist_right {
                TaskbarPosition::Left
            } else {
                TaskbarPosition::Right
            };
            Some((edge, w.clamp(40, 160)))
        }
    }
}

fn is_cursor_in_edge_zone(
    cx: i32,
    cy: i32,
    mon: Rect,
    edge: TaskbarPosition,
    depth: i32,
) -> bool {
    if !mon.contains(cx, cy) {
        return false;
    }
    match edge {
        TaskbarPosition::Bottom => cy >= mon.bottom() - depth,
        TaskbarPosition::Top => cy < mon.top() + depth,
        TaskbarPosition::Left => cx < mon.left() + depth,
        TaskbarPosition::Right => cx >= mon.right() - depth,
    }
}

fn is_shell_popup_foreground() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 128];
        let len = GetClassNameW(fg, &mut buf);
        if len <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "XamlExplorerHostIslandWindow"
                | "NotifyIconOverflowWindow"
        )
    }
}

fn broadcast_tray_settings_change() {
    let param: Vec<u16> = "TraySettings\0".encode_utf16().collect();
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(param.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            1000,
            None,
        );
    }
}

fn default_stuck_rects_blob() -> Vec<u8> {
    let mut b = vec![0u8; 48];
    b[0] = 48;
    b[4] = 0xFE;
    b[5] = 0xFF;
    b[6] = 0xFF;
    b[7] = 0xFF;
    b[8] = 0x02;
    b[12] = 0x03; // Bottom
    b[16] = 60;
    b[20] = 48;
    b[40] = 96;
    b[44] = 1;
    b
}

fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let bytes = read_hkcu_binary(subkey, value_name)?;
    if bytes.len() >= 4 {
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    } else {
        None
    }
}

fn read_hkcu_binary(subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let val_w: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .0 != 0
        {
            return None;
        }
        let mut data_type = REG_VALUE_TYPE::default();
        let mut len: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            None,
            Some(&mut len),
        );
        if rc.0 != 0 || len == 0 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc2 = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        );
        let _ = RegCloseKey(hkey);
        if rc2.0 == 0 {
            buf.truncate(len as usize);
            Some(buf)
        } else {
            None
        }
    }
}

fn write_hkcu_dword(subkey: &str, value_name: &str, val: u32) -> Result<(), String> {
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let val_w: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    let bytes = val.to_le_bytes();
    unsafe {
        let mut hkey = HKEY::default();
        let rc = RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(subkey_w.as_ptr()), &mut hkey);
        if rc.0 != 0 {
            return Err(format!("打开注册表失败 ({}): {}", subkey, rc.0));
        }
        let rc2 = RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), 0, REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);
        if rc2.0 != 0 {
            return Err(format!("写入注册表失败 ({}): {}", value_name, rc2.0));
        }
    }
    Ok(())
}

fn write_hkcu_binary(subkey: &str, value_name: &str, bytes: &[u8]) -> Result<(), String> {
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let val_w: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        let rc = RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(subkey_w.as_ptr()), &mut hkey);
        if rc.0 != 0 {
            return Err(format!("打开注册表失败 ({}): {}", subkey, rc.0));
        }
        let rc2 = RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), 0, REG_BINARY, Some(bytes));
        let _ = RegCloseKey(hkey);
        if rc2.0 != 0 {
            return Err(format!("写入注册表失败 ({}): {}", value_name, rc2.0));
        }
    }
    Ok(())
}
