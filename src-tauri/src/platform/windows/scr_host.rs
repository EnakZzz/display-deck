use crate::models::{Rect, ScrFileInfo};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::OnceLock;
use std::thread;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetWindowPos, ShowWindow, TranslateMessage, HWND_TOPMOST, MSG,
    SWP_FRAMECHANGED, SWP_SHOWWINDOW, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDBLCLK,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

struct ActiveScrHost {
    hwnd: isize,
    child: Child,
}

static ACTIVE_SCR: OnceLock<Mutex<HashMap<String, ActiveScrHost>>> = OnceLock::new();
static CLASS_REGISTERED: OnceLock<()> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<String, ActiveScrHost>> {
    ACTIVE_SCR.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn list_system_scr_files() -> Vec<ScrFileInfo> {
    let mut results = Vec::new();
    let dir = Path::new(r"C:\Windows\System32");
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("scr"))
                .unwrap_or(false)
            {
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Screensaver".into());
                results.push(ScrFileInfo {
                    name,
                    path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
    results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    results
}

pub fn launch_scr_on_rect(display_id: &str, scr_path: &str, rect: Rect) -> Result<(), String> {
    if !Path::new(scr_path).exists() {
        return Err(format!(".scr file not found: {}", scr_path));
    }
    stop_scr_on_display(display_id);

    let disp_key = display_id.to_string();
    let scr_owned = scr_path.to_string();
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();

    thread::Builder::new()
        .name(format!("scr-host-{}", disp_key))
        .spawn(move || unsafe {
            let class_name: Vec<u16> = "DisplayDeckScrHost\0".encode_utf16().collect();
            let hinstance = GetModuleHandleW(None).unwrap_or_default();

            CLASS_REGISTERED.get_or_init(|| {
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(scr_host_wndproc),
                    hInstance: hinstance.into(),
                    hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                    lpszClassName: PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);
            });

            let hwnd_res = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(class_name.as_ptr()),
                WS_POPUP | WS_VISIBLE,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                None,
                None,
                hinstance,
                None,
            );

            let Ok(hwnd) = hwnd_res else {
                let _ = tx.send(Err("Failed to create .scr host window".into()));
                return;
            };

            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            );

            // Launch .scr in preview/child mode targeting this exact monitor's HWND!
            let hwnd_arg = (hwnd.0 as usize).to_string();
            let child_res = Command::new(&scr_owned).args(["/p", &hwnd_arg]).spawn();
            match child_res {
                Ok(child) => {
                    registry().lock().insert(
                        disp_key.clone(),
                        ActiveScrHost {
                            hwnd: hwnd.0 as isize,
                            child,
                        },
                    );
                    let _ = tx.send(Ok(()));
                }
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    let _ = tx.send(Err(format!("Failed to launch .scr: {}", e)));
                    return;
                }
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            // Ensure child process is cleaned up when host window exits
            if let Some(mut entry) = registry().lock().remove(&disp_key) {
                let _ = entry.child.kill();
                let _ = entry.child.wait();
            }
        })
        .map_err(|e| format!("Failed to spawn .scr host thread: {}", e))?;

    rx.recv()
        .unwrap_or_else(|_| Err("Host thread exited unexpectedly".into()))
}

pub fn stop_scr_on_display(display_id: &str) {
    let maybe = registry().lock().remove(display_id);
    if let Some(mut entry) = maybe {
        let _ = entry.child.kill();
        let _ = entry.child.wait();
        unsafe {
            let hwnd = HWND(entry.hwnd as *mut core::ffi::c_void);
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn stop_all_scr() {
    let keys: Vec<String> = registry().lock().keys().cloned().collect();
    for k in keys {
        stop_scr_on_display(&k);
    }
}

/// Positions a Tauri WebviewWindow to exact physical monitor coordinates (handling mixed-DPI cleanly).
pub fn position_webview_on_rect(window: &tauri::WebviewWindow, rect: Rect) -> Result<(), String> {
    let hwnd = window
        .hwnd()
        .map_err(|e| format!("Failed to get HWND: {}", e))?;
    unsafe {
        let win_hwnd = HWND(hwnd.0 as *mut core::ffi::c_void);
        SetWindowPos(
            win_hwnd,
            HWND_TOPMOST,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        )
        .map_err(|e| format!("SetWindowPos failed: {}", e))?;
    }
    Ok(())
}

unsafe extern "system" fn scr_host_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_KEYDOWN => {
            // ESC key (0x1B) closes this .scr host
            if wparam.0 == 0x1B {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
        }
        WM_LBUTTONDBLCLK => {
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
