use crate::models::{
    AppRoutingConfig, AppWindowRule, DisplayInfo, Rect, RunningAppInfo, WindowPlacementMode,
};
use parking_lot::Mutex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SetWindowPos,
    ShowWindow, GWL_EXSTYLE, GW_OWNER, SWP_NOACTIVATE, SWP_NOZORDER, SW_MAXIMIZE, SW_RESTORE,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

#[derive(Debug, Clone)]
struct AppWindowSnapshot {
    hwnd: isize,
    process_name: String,
    exe_path: String,
    title: String,
    rect: Rect,
}

#[derive(Default)]
struct RoutingRuntime {
    seeded: bool,
    was_enabled: bool,
    seen_hwnds: HashSet<isize>,
    /// Newly routed windows given one 450ms settle check in case Chromium/Electron restores old bounds.
    pending_verify: HashMap<isize, (Instant, AppWindowRule)>,
}

static RUNTIME: OnceLock<Mutex<RoutingRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<RoutingRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(RoutingRuntime::default()))
}

const IGNORED_SYSTEM_EXES: &[&str] = &[
    "display-deck.exe",
    "textinputhost.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "lockapp.exe",
    "widgets.exe",
    "applicationframehost.exe",
];

const IGNORED_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "Windows.UI.Core.CoreWindow",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
];

pub fn list_running_apps(displays: &[DisplayInfo]) -> Vec<RunningAppInfo> {
    let windows = enumerate_app_windows();
    let mut grouped: BTreeMap<String, RunningAppInfo> = BTreeMap::new();

    for w in windows {
        let key = w.process_name.to_ascii_lowercase();
        if IGNORED_SYSTEM_EXES.contains(&key.as_str()) {
            continue;
        }
        let disp_id = find_display_for_rect(displays, w.rect).map(|d| d.id.clone());
        let entry = grouped.entry(key).or_insert_with(|| RunningAppInfo {
            process_name: w.process_name.clone(),
            exe_path: w.exe_path.clone(),
            window_title: w.title.clone(),
            current_display_id: disp_id.clone(),
            window_count: 0,
        });
        entry.window_count += 1;
        if entry.window_title.is_empty() && !w.title.is_empty() {
            entry.window_title = w.title;
        }
    }

    grouped.into_values().collect()
}

pub fn tick_app_routing(displays: &[DisplayInfo], cfg: &AppRoutingConfig) {
    let mut rt = runtime().lock();

    if !cfg.enabled || cfg.rules.iter().all(|r| !r.enabled) {
        rt.was_enabled = false;
        rt.pending_verify.clear();
        return;
    }

    let windows = enumerate_app_windows();

    // Seed existing windows on startup or when routing transitions from OFF -> ON
    // so we never yank windows the user already arranged before turning routing on.
    if !rt.seeded || !rt.was_enabled {
        rt.seen_hwnds.clear();
        for w in &windows {
            rt.seen_hwnds.insert(w.hwnd);
        }
        rt.seeded = true;
        rt.was_enabled = true;
        rt.pending_verify.clear();
        return;
    }

    // Periodically prune closed HWNDs from seen set
    rt.seen_hwnds
        .retain(|&h| unsafe { IsWindow(HWND(h as *mut core::ffi::c_void)).as_bool() });

    let now = Instant::now();
    let mouse_down = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };

    // 1. Handle one-time settle verification for freshly routed windows (450ms after initial move)
    if !mouse_down && !rt.pending_verify.is_empty() {
        let ready: Vec<(isize, AppWindowRule)> = rt
            .pending_verify
            .iter()
            .filter(|(_, (ts, _))| now.duration_since(*ts) >= Duration::from_millis(450))
            .map(|(&h, (_, r))| (h, r.clone()))
            .collect();

        for (hwnd_raw, rule) in ready {
            rt.pending_verify.remove(&hwnd_raw);
            if let Some(w) = windows.iter().find(|x| x.hwnd == hwnd_raw) {
                if let Some(target) = displays.iter().find(|d| d.id == rule.target_display_id) {
                    let cur_disp = find_display_for_rect(displays, w.rect);
                    let already_there = cur_disp.map(|d| d.id == target.id).unwrap_or(false);
                    if !already_there {
                        let _ = move_window_to_display(
                            w.hwnd,
                            w.rect,
                            cur_disp.map(|d| d.work_area),
                            target,
                            rule.placement,
                        );
                    }
                }
            }
        }
    }

    // 2. Detect brand-new windows and route them if they match an enabled rule
    for w in windows {
        if rt.seen_hwnds.contains(&w.hwnd) {
            continue;
        }
        rt.seen_hwnds.insert(w.hwnd);

        let Some(rule) = cfg
            .rules
            .iter()
            .find(|r| r.enabled && rule_matches_window(r, &w))
        else {
            continue;
        };

        let Some(target) = displays.iter().find(|d| d.id == rule.target_display_id) else {
            continue;
        };

        let cur_disp = find_display_for_rect(displays, w.rect);
        let already_there = cur_disp.map(|d| d.id == target.id).unwrap_or(false);

        if !already_there
            || (rule.placement == WindowPlacementMode::Maximize
                && unsafe { !IsZoomed(HWND(w.hwnd as *mut core::ffi::c_void)).as_bool() })
        {
            if move_window_to_display(
                w.hwnd,
                w.rect,
                cur_disp.map(|d| d.work_area),
                target,
                rule.placement,
            )
            .is_ok()
            {
                rt.pending_verify.insert(w.hwnd, (now, rule.clone()));
            }
        }
    }
}

pub fn apply_rule_now(displays: &[DisplayInfo], rule: &AppWindowRule) -> Result<u32, String> {
    let target = displays
        .iter()
        .find(|d| d.id == rule.target_display_id)
        .ok_or_else(|| "目标显示器未连接".to_string())?;

    let windows = enumerate_app_windows();
    let mut moved = 0u32;

    for w in windows {
        if !rule_matches_window(rule, &w) {
            continue;
        }
        let cur_disp = find_display_for_rect(displays, w.rect);
        if move_window_to_display(
            w.hwnd,
            w.rect,
            cur_disp.map(|d| d.work_area),
            target,
            rule.placement,
        )
        .is_ok()
        {
            moved += 1;
            runtime().lock().seen_hwnds.insert(w.hwnd);
        }
    }

    Ok(moved)
}

fn rule_matches_window(rule: &AppWindowRule, w: &AppWindowSnapshot) -> bool {
    let target_proc = normalize_exe_name(&rule.match_process);
    if target_proc.is_empty() {
        return false;
    }
    let win_proc = normalize_exe_name(&w.process_name);
    if win_proc != target_proc {
        return false;
    }

    if let Some(ref mp) = rule.match_path {
        let trimmed = mp.trim();
        if !trimmed.is_empty() {
            return w.exe_path.eq_ignore_ascii_case(trimmed);
        }
    }
    true
}

fn normalize_exe_name(s: &str) -> String {
    let trimmed = s.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return trimmed;
    }
    let file_part = Path::new(&trimmed)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or(trimmed);
    if file_part.ends_with(".exe") {
        file_part
    } else {
        format!("{}.exe", file_part)
    }
}

fn move_window_to_display(
    hwnd_raw: isize,
    cur_rect: Rect,
    src_work_area: Option<Rect>,
    target: &DisplayInfo,
    placement: WindowPlacementMode,
) -> Result<(), String> {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let dst = target.work_area;

    unsafe {
        let was_zoomed = IsZoomed(hwnd).as_bool();
        if was_zoomed {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }

        let (nx, ny, nw, nh) = match placement {
            WindowPlacementMode::Maximize => {
                // Place cleanly inside target work_area first so WM_DPICHANGED fires on target monitor
                let w = cur_rect.width.clamp(400, (dst.width - 40).max(400));
                let h = cur_rect.height.clamp(300, (dst.height - 40).max(300));
                let x = dst.x + (dst.width - w) / 2;
                let y = dst.y + (dst.height - h) / 2;
                (x, y, w, h)
            }
            WindowPlacementMode::KeepRelative => {
                if let Some(src) = src_work_area {
                    let rx = (cur_rect.x - src.x) as f64 / (src.width.max(1) as f64);
                    let ry = (cur_rect.y - src.y) as f64 / (src.height.max(1) as f64);
                    let rw = cur_rect.width as f64 / (src.width.max(1) as f64);
                    let rh = cur_rect.height as f64 / (src.height.max(1) as f64);
                    let w = ((rw * dst.width as f64).round() as i32).clamp(240, dst.width);
                    let h = ((rh * dst.height as f64).round() as i32).clamp(180, dst.height);
                    let x = (dst.x + (rx * dst.width as f64).round() as i32)
                        .clamp(dst.x, dst.x + (dst.width - w).max(0));
                    let y = (dst.y + (ry * dst.height as f64).round() as i32)
                        .clamp(dst.y, dst.y + (dst.height - h).max(0));
                    (x, y, w, h)
                } else {
                    center_fit_rect(cur_rect, dst)
                }
            }
            WindowPlacementMode::KeepSizeCentered => center_fit_rect(cur_rect, dst),
        };

        SetWindowPos(
            hwnd,
            HWND::default(),
            nx,
            ny,
            nw,
            nh,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .map_err(|e| format!("SetWindowPos failed: {}", e))?;

        if placement == WindowPlacementMode::Maximize || was_zoomed {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
    }

    Ok(())
}

fn center_fit_rect(cur: Rect, dst: Rect) -> (i32, i32, i32, i32) {
    let max_w = ((dst.width as f64) * 0.94).round() as i32;
    let max_h = ((dst.height as f64) * 0.94).round() as i32;
    let w = cur.width.min(max_w.max(320));
    let h = cur.height.min(max_h.max(240));
    let x = dst.x + (dst.width - w) / 2;
    let y = dst.y + (dst.height - h) / 2;
    (x, y, w, h)
}

fn find_display_for_rect(displays: &[DisplayInfo], r: Rect) -> Option<&DisplayInfo> {
    let (cx, cy) = r.center();
    displays
        .iter()
        .find(|d| d.bounds.contains(cx, cy))
        .or_else(|| {
            displays.iter().min_by_key(|d| {
                let (dcx, dcy) = d.bounds.center();
                let dx = (cx - dcx) as i64;
                let dy = (cy - dcy) as i64;
                dx * dx + dy * dy
            })
        })
}

fn enumerate_app_windows() -> Vec<AppWindowSnapshot> {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let list = &mut *(lparam.0 as *mut Vec<AppWindowSnapshot>);

        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }

        // Skip owned child/popup windows so dialogs stay with their parent window
        if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
            if !owner.0.is_null() {
                return BOOL(1);
            }
        }

        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0)) != 0 {
            return BOOL(1);
        }

        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return BOOL(1);
        }
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if w < 140 || h < 90 {
            return BOOL(1);
        }

        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(hwnd, &mut cls_buf);
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if IGNORED_CLASSES.contains(&cls.as_str()) {
                return BOOL(1);
            }
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }

        let Some((process_name, exe_path)) = query_process_image(pid) else {
            return BOOL(1);
        };

        let mut title_buf = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        list.push(AppWindowSnapshot {
            hwnd: hwnd.0 as isize,
            process_name,
            exe_path,
            title,
            rect: Rect {
                x: r.left,
                y: r.top,
                width: w,
                height: h,
            },
        });

        BOOL(1)
    }

    let mut list: Vec<AppWindowSnapshot> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

fn query_process_image(pid: u32) -> Option<(String, String)> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || size == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..size as usize]);
        let proc_name = Path::new(&full_path)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())?;
        Some((proc_name, full_path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_and_center_clamp() {
        assert_eq!(normalize_exe_name("chrome"), "chrome.exe");
        assert_eq!(normalize_exe_name("  C:\\Apps\\Code.EXE "), "code.exe");

        // Moving an oversized 4K window (3200x2000) onto a 2560x1380 work area clamps & centers cleanly
        let (x, y, w, h) = center_fit_rect(
            Rect { x: -3500, y: 0, width: 3200, height: 2000 },
            Rect { x: 0, y: 0, width: 2560, height: 1380 },
        );
        assert!(w <= 2560 && h <= 1380);
        assert!(x >= 0 && y >= 0);
        assert_eq!(x + w / 2, 1280);
    }
}
