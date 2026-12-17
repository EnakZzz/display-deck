use crate::models::{DisplayInfo, DockAppItem, Rect, SplitZone};
use base64::Engine;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::mem::size_of;
use std::path::Path;
use std::sync::OnceLock;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GetClassNameW, GetIconInfo, GetWindow, GetWindowLongW,
    GetWindowPlacement, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, IsZoomed, SetForegroundWindow, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, GW_OWNER, HICON, ICONINFO, SWP_SHOWWINDOW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SW_SHOW, WINDOWPLACEMENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
/// Track HWNDs explicitly minimized on a display (fallback when `rcNormalPosition` is ambiguous).
static MINIMIZED_DISPLAY_MAP: OnceLock<Mutex<HashMap<isize, String>>> = OnceLock::new();

fn icon_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn minimized_map() -> &'static Mutex<HashMap<isize, String>> {
    MINIMIZED_DISPLAY_MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

const IGNORED_EXES: &[&str] = &[
    "display-deck.exe",
    "textinputhost.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "lockapp.exe",
    "widgets.exe",
];

const IGNORED_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "Windows.UI.Core.CoreWindow",
    "NotifyIconOverflowWindow",
    "TaskListThumbnailWnd",
];

pub fn list_dock_apps(target_display: &DisplayInfo) -> Vec<DockAppItem> {
    let mut items = Vec::new();
    let windows = enumerate_top_level_app_windows();
    let min_map = minimized_map().lock().clone();

    for (hwnd, proc_name, exe_path, title, rect, is_min) in windows {
        let cx = rect.x + rect.width / 2;
        let cy = rect.y + rect.height / 2;
        let belongs_to_target = if !is_min {
            target_display.bounds.contains(cx, cy)
        } else {
            // For minimized windows, check our recorded display map first, then rcNormalPosition bounds
            min_map.get(&hwnd).map(|id| id == &target_display.id).unwrap_or(false)
                || (rect.width > 0 && rect.height > 0 && target_display.bounds.contains(cx, cy))
        };

        // Only show apps belonging to the current (target) display
        if !belongs_to_target {
            continue;
        }

        let icon_data_url = get_cached_exe_icon(&exe_path);

        items.push(DockAppItem {
            hwnd,
            process_name: proc_name,
            title,
            exe_path,
            icon_data_url,
            is_minimized: is_min,
            on_target_display: true,
        });
    }

    // Active windows first, then minimized windows on this display
    items.sort_by(|a, b| {
        a.is_minimized
            .cmp(&b.is_minimized)
            .then_with(|| a.process_name.cmp(&b.process_name))
    });
    items
}

pub fn activate_window(hwnd_raw: isize) -> Result<(), String> {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return Err("目标窗口已关闭".into());
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

pub fn snap_window_to_zone(
    hwnd_raw: isize,
    target_display: &DisplayInfo,
    zone: SplitZone,
) -> Result<(), String> {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return Err("目标窗口已关闭".into());
        }
        if IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let wa = target_display.work_area;
        let (x, y, w, h) = match zone {
            SplitZone::Left => (wa.x, wa.y, wa.width / 2, wa.height),
            SplitZone::Right => (wa.x + wa.width / 2, wa.y, wa.width - wa.width / 2, wa.height),
            SplitZone::Top => (wa.x, wa.y, wa.width, wa.height / 2),
            SplitZone::Bottom => (wa.x, wa.y + wa.height / 2, wa.width, wa.height - wa.height / 2),
            SplitZone::Full => (wa.x, wa.y, wa.width, wa.height),
        };

        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            x,
            y,
            w.max(320),
            h.max(240),
            SWP_SHOWWINDOW,
        );

        if zone == SplitZone::Full {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        } else {
            // Re-apply once after potential mixed-DPI WM_DPICHANGED adjustment
            std::thread::sleep(std::time::Duration::from_millis(60));
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                x,
                y,
                w.max(320),
                h.max(240),
                SWP_SHOWWINDOW,
            );
        }
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

/// Minimize all visible top-level app windows located on `target_display` (leaves other monitors untouched).
pub fn minimize_display_windows(target_display: &DisplayInfo) -> u32 {
    let windows = enumerate_top_level_app_windows();
    let mut minimized = 0u32;
    let mut map = minimized_map().lock();
    for (hwnd_raw, _, _, _, rect, is_min) in windows {
        if is_min {
            continue;
        }
        let cx = rect.x + rect.width / 2;
        let cy = rect.y + rect.height / 2;
        if target_display.bounds.contains(cx, cy) {
            map.insert(hwnd_raw, target_display.id.clone());
            unsafe {
                let _ = ShowWindow(HWND(hwnd_raw as *mut core::ffi::c_void), SW_MINIMIZE);
            }
            minimized += 1;
        }
    }
    minimized
}

fn enumerate_top_level_app_windows() -> Vec<(isize, String, String, String, Rect, bool)> {
    let mut list: Vec<(isize, String, String, String, Rect, bool)> = Vec::new();
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        if GetWindow(hwnd, GW_OWNER).map(|o| !o.0.is_null()).unwrap_or(false) {
            return BOOL(1);
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex & WS_EX_TOOLWINDOW.0) != 0 || (ex & WS_EX_NOACTIVATE.0) != 0 {
            return BOOL(1);
        }

        let mut cls = [0u16; 128];
        let clen = GetClassNameW(hwnd, &mut cls);
        let class_name = String::from_utf16_lossy(&cls[..clen as usize]);
        if IGNORED_CLASSES.iter().any(|&c| c.eq_ignore_ascii_case(&class_name)) {
            return BOOL(1);
        }

        let mut title_buf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, &mut title_buf);
        let title = String::from_utf16_lossy(&title_buf[..tlen as usize]).trim().to_string();
        if title.is_empty() {
            return BOOL(1);
        }

        let is_min = IsIconic(hwnd).as_bool();
        let mut r = RECT::default();
        if !is_min {
            if GetWindowRect(hwnd, &mut r).is_err() {
                return BOOL(1);
            }
            if (r.right - r.left) < 120 || (r.bottom - r.top) < 80 {
                return BOOL(1);
            }
        } else {
            // Minimized windows have GetWindowRect at (-32000,-32000); use GetWindowPlacement.rcNormalPosition
            // to determine which monitor this window belongs to!
            let mut wp = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd, &mut wp).is_ok() {
                r = wp.rcNormalPosition;
            }
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        let Some((proc_name, exe_path)) = query_process_image(pid) else {
            return BOOL(1);
        };
        if IGNORED_EXES.iter().any(|&x| x.eq_ignore_ascii_case(&proc_name)) {
            return BOOL(1);
        }

        let rect = Rect {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        };
        let out = &mut *(lparam.0 as *mut Vec<(isize, String, String, String, Rect, bool)>);
        out.push((hwnd.0 as isize, proc_name, exe_path, title, rect, is_min));
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

fn query_process_image(pid: u32) -> Option<(String, String)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size);
        let _ = CloseHandle(h);
        if ok.is_err() || size == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        let name = Path::new(&full)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&full)
            .to_string();
        Some((name, full))
    }
}

fn get_cached_exe_icon(exe_path: &str) -> Option<String> {
    let key = exe_path.to_ascii_lowercase();
    {
        let cache = icon_cache().lock();
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }
    let extracted = extract_exe_icon_data_url(exe_path);
    icon_cache().lock().insert(key, extracted.clone());
    extracted
}

fn extract_exe_icon_data_url(exe_path: &str) -> Option<String> {
    let wide: Vec<u16> = exe_path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut large = HICON::default();
        let count = ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut large), None, 1);
        if count == 0 || large.is_invalid() {
            return None;
        }
        let result = hicon_to_png_data_url(large);
        let _ = DestroyIcon(large);
        result
    }
}

unsafe fn hicon_to_png_data_url(hicon: HICON) -> Option<String> {
    let mut info = ICONINFO::default();
    if GetIconInfo(hicon, &mut info).is_err() {
        return None;
    }
    let color_bmp = info.hbmColor;
    let mask_bmp = info.hbmMask;

    let result = (|| -> Option<String> {
        if color_bmp.is_invalid() {
            return None;
        }
        let mut bmp = BITMAP::default();
        if GetObjectW(
            color_bmp,
            size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut core::ffi::c_void),
        ) == 0
        {
            return None;
        }
        let w = bmp.bmWidth.max(1) as u32;
        let h = bmp.bmHeight.unsigned_abs().max(1);
        if w > 256 || h > 256 {
            return None;
        }

        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            hdc,
            color_bmp,
            0,
            h,
            Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        if lines == 0 {
            return None;
        }

        // Convert BGRA -> RGBA and fix icons with all-zero alpha channel
        let mut has_alpha = false;
        for chunk in pixels.chunks_exact_mut(4) {
            chunk.swap(0, 2);
            if chunk[3] != 0 {
                has_alpha = true;
            }
        }
        if !has_alpha {
            for chunk in pixels.chunks_exact_mut(4) {
                if chunk[0] != 0 || chunk[1] != 0 || chunk[2] != 0 {
                    chunk[3] = 255;
                }
            }
        }

        let mut png_bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_bytes, w, h);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().ok()?;
            writer.write_image_data(&pixels).ok()?;
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        Some(format!("data:image/png;base64,{}", b64))
    })();

    if !color_bmp.is_invalid() {
        let _ = DeleteObject(color_bmp);
    }
    if !mask_bmp.is_invalid() {
        let _ = DeleteObject(mask_bmp);
    }
    result
}

/// Check if Windows system EdgeUI touch swipe (left-edge Widgets) is disabled via HKLM policy.
pub fn is_system_edge_swipe_disabled() -> bool {
    let subkey: Vec<u16> = r"SOFTWARE\Policies\Microsoft\Windows\EdgeUI"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let val_name: Vec<u16> = "AllowEdgeSwipe".encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .0 != 0
        {
            return false;
        }
        let mut val: u32 = 1;
        let mut size = size_of::<u32>() as u32;
        let mut rtype = REG_VALUE_TYPE::default();
        let rc = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut rtype),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        rc.0 == 0 && val == 0
    }
}

fn write_hklm_dword_direct(subkey: &str, name: &str, val: u32) -> Result<(), u32> {
    let sk: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let vn: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let bytes = val.to_le_bytes();
    unsafe {
        let mut hkey = HKEY::default();
        let rc = RegCreateKeyW(HKEY_LOCAL_MACHINE, PCWSTR(sk.as_ptr()), &mut hkey);
        if rc.0 != 0 {
            return Err(rc.0);
        }
        let rc2 = RegSetValueExW(hkey, PCWSTR(vn.as_ptr()), 0, REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);
        if rc2.0 != 0 {
            return Err(rc2.0);
        }
    }
    Ok(())
}

fn delete_hklm_value_direct(subkey: &str, name: &str) -> Result<(), u32> {
    let sk: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let vn: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        let rc = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sk.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc.0 == 2 {
            // ERROR_FILE_NOT_FOUND -> already deleted
            return Ok(());
        }
        if rc.0 != 0 {
            return Err(rc.0);
        }
        let rc2 = RegDeleteValueW(hkey, PCWSTR(vn.as_ptr()));
        let _ = RegCloseKey(hkey);
        if rc2.0 != 0 && rc2.0 != 2 {
            return Err(rc2.0);
        }
    }
    Ok(())
}

/// Toggle Windows system EdgeUI swipe & Widgets:
/// 1) Try direct Win32 HKLM registry write first (works immediately when running as Administrator);
/// 2) On Access Denied, run a clean temp `.ps1` script via UAC (`-Verb RunAs`).
pub fn set_system_edge_swipe_disabled(disable: bool) -> Result<bool, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let direct_res = if disable {
        write_hklm_dword_direct(
            r"SOFTWARE\Policies\Microsoft\Windows\EdgeUI",
            "AllowEdgeSwipe",
            0,
        )
        .and_then(|_| {
            write_hklm_dword_direct(
                r"SOFTWARE\Policies\Microsoft\Dsh",
                "AllowNewsAndInterests",
                0,
            )
        })
    } else {
        delete_hklm_value_direct(
            r"SOFTWARE\Policies\Microsoft\Windows\EdgeUI",
            "AllowEdgeSwipe",
        )
        .and_then(|_| {
            delete_hklm_value_direct(
                r"SOFTWARE\Policies\Microsoft\Dsh",
                "AllowNewsAndInterests",
            )
        })
    };

    if direct_res.is_ok() {
        return Ok(is_system_edge_swipe_disabled());
    }

    // Fallback to UAC-elevated temp .ps1 script (avoids nested PowerShell quoting bugs)
    let ps_body = if disable {
        "New-Item -Path 'HKLM:\\SOFTWARE\\Policies\\Microsoft\\Windows\\EdgeUI' -Force | Out-Null\r\n\
         Set-ItemProperty -Path 'HKLM:\\SOFTWARE\\Policies\\Microsoft\\Windows\\EdgeUI' -Name 'AllowEdgeSwipe' -Type DWord -Value 0\r\n\
         New-Item -Path 'HKLM:\\SOFTWARE\\Policies\\Microsoft\\Dsh' -Force | Out-Null\r\n\
         Set-ItemProperty -Path 'HKLM:\\SOFTWARE\\Policies\\Microsoft\\Dsh' -Name 'AllowNewsAndInterests' -Type DWord -Value 0\r\n"
    } else {
        "Remove-ItemProperty -Path 'HKLM:\\SOFTWARE\\Policies\\Microsoft\\Windows\\EdgeUI' -Name 'AllowEdgeSwipe' -ErrorAction SilentlyContinue\r\n\
         Remove-ItemProperty -Path 'HKLM:\\SOFTWARE\\Policies\\Microsoft\\Dsh' -Name 'AllowNewsAndInterests' -ErrorAction SilentlyContinue\r\n"
    };

    let script_path = std::env::temp_dir().join("displaydeck_edge_swipe.ps1");
    std::fs::write(&script_path, ps_body)
        .map_err(|e| format!("写入临时脚本失败: {}", e))?;
    let script_str = script_path.to_string_lossy().replace('\'', "''");

    let wrapper = format!(
        "$p = Start-Process powershell -Verb RunAs -WindowStyle Hidden -PassThru -Wait -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-File','{}'); exit $p.ExitCode",
        script_str
    );

    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &wrapper])
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| format!("拉起管理员权限失败: {}", e))?;

    let _ = std::fs::remove_file(&script_path);

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "需要管理员授权（UAC）才能修改系统边缘滑动策略，操作已取消或失败".into()
        } else {
            format!("修改系统边缘滑动策略失败: {}", err)
        });
    }
    Ok(is_system_edge_swipe_disabled())
}
