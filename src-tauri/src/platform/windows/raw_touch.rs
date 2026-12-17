//! Windows Raw Input HID Digitizer (Touch Screen) background listener.
//!
//! Uses a hidden `HWND_MESSAGE` window with `RIDEV_INPUTSINK` (UsagePage 0x0D, Usage 0x04)
//! so finger swipes from screen edges are captured reliably across desktop, browsers, and UWP apps
//! even when Windows does not synthesize `WM_LBUTTONDOWN` / `WM_MOUSEMOVE` into `WH_MOUSE_LL`.

use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEHID,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    TranslateMessage, HWND_MESSAGE, MSG, WM_INPUT, WNDCLASSW,
};

static STARTED: OnceLock<()> = OnceLock::new();
static TOUCH_DOWN: AtomicBool = AtomicBool::new(false);

pub fn start_raw_touch_listener() {
    if STARTED.set(()).is_err() {
        return;
    }

    let _ = thread::Builder::new()
        .name("displaydeck-raw-touch".to_string())
        .spawn(|| unsafe {
            let class_name: Vec<u16> = "DisplayDeckRawTouchMsgWnd"
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(raw_touch_wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                Default::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR::null(),
                Default::default(),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                hinst,
                None,
            ) else {
                return;
            };

            let devices = [
                // Digitizer - Touch Screen
                RAWINPUTDEVICE {
                    usUsagePage: 0x0D,
                    usUsage: 0x04,
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                },
                // Digitizer - Pen (optional, lets stylus edge swipes work too)
                RAWINPUTDEVICE {
                    usUsagePage: 0x0D,
                    usUsage: 0x02,
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                },
            ];

            if RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32).is_err() {
                return;
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
}

unsafe extern "system" fn raw_touch_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT {
        handle_wm_input(HRAWINPUT(lparam.0 as *mut core::ffi::c_void));
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn handle_wm_input(hraw: HRAWINPUT) {
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    let mut size: u32 = 0;
    if GetRawInputData(hraw, RID_INPUT, None, &mut size, header_size) == u32::MAX || size == 0 {
        return;
    }
    let mut buf = vec![0u8; size as usize];
    let read = GetRawInputData(
        hraw,
        RID_INPUT,
        Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
        &mut size,
        header_size,
    );
    if read == u32::MAX || (read as usize) < size_of::<RAWINPUTHEADER>() {
        return;
    }

    let raw = &*(buf.as_ptr() as *const RAWINPUT);
    if raw.header.dwType != RIM_TYPEHID.0 {
        return;
    }

    let hid_size = raw.data.hid.dwSizeHid as usize;
    let hid_count = raw.data.hid.dwCount as usize;
    if hid_size < 6 || hid_count == 0 {
        return;
    }

    // Offset to bRawData inside RAWINPUT: header (24 on x64) + dwSizeHid (4) + dwCount (4)
    let data_offset = size_of::<RAWINPUTHEADER>() + 8;
    if buf.len() < data_offset + hid_size {
        return;
    }

    for i in 0..hid_count.min(8) {
        let start = data_offset + i * hid_size;
        let end = start + hid_size;
        if end > buf.len() {
            break;
        }
        let report = &buf[start..end];
        if let Some((tip, nx, ny)) = parse_touch_report(report, hid_size) {
            let was_down = TOUCH_DOWN.swap(tip, Ordering::SeqCst);
            if tip {
                if !was_down {
                    crate::gesture::on_normalized_touch_down(nx, ny);
                } else {
                    crate::gesture::on_normalized_touch_move(nx, ny);
                }
            } else if was_down {
                crate::gesture::on_pointer_up();
            }
        }
    }
}

/// Parse primary contact `(tip_down, norm_x, norm_y)` from HID Touch Screen report.
/// Supports EHOMEWEI Q3 Pro verified format (Report ID 0x0D, 54B, X:0..16383, Y:0..9599)
/// and standard Windows PTP/Touch reports (Report ID 0x01/0x02/0x04 with 16-bit X/Y 0..32767 or 0..16383).
fn parse_touch_report(report: &[u8], hid_size: usize) -> Option<(bool, f64, f64)> {
    if report.len() < 6 {
        return None;
    }
    let rid = report[0];

    // Verified EHOMEWEI Q3 Pro / Goodix / Wacom digitizer format (INTERFACES.md §4.8):
    // [0]=0x0D, [1]=(tip:1bit | pad:3bit | contactId:4bit), [2..4]=X(LE16, max 16383), [4..6]=Y(LE16, max 9599)
    if rid == 0x0D && hid_size == 54 {
        let tip = (report[1] & 0x01) != 0;
        let x = u16::from_le_bytes([report[2], report[3]]) as f64;
        let y = u16::from_le_bytes([report[4], report[5]]) as f64;
        let nx = (x / 16383.0).clamp(0.0, 1.0);
        let ny = (y / 9599.0).clamp(0.0, 1.0);
        return Some((tip, nx, ny));
    }

    // Generic multi-touch digitizer fallback: [0]=rid, [1]=flags(bit0=tip), [2]=id or X_lo...
    // Only handle common 6+ byte single-contact layout where X/Y fit in 0..32767
    if matches!(rid, 0x01 | 0x02 | 0x04) && report.len() >= 7 {
        let tip = (report[1] & 0x01) != 0;
        let x = u16::from_le_bytes([report[3], report[4]]) as f64;
        let y = u16::from_le_bytes([report[5], report[6]]) as f64;
        if x <= 32767.0 && y <= 32767.0 {
            let max_v = if x > 16383.0 || y > 16383.0 {
                32767.0
            } else {
                16383.0
            };
            return Some((tip, (x / max_v).clamp(0.0, 1.0), (y / max_v).clamp(0.0, 1.0)));
        }
    }

    None
}
