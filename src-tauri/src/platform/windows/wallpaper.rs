use crate::models::{Rect, WallpaperFit};
use std::collections::HashMap;
use windows::core::PCWSTR;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    DesktopWallpaper, IDesktopWallpaper, DESKTOP_WALLPAPER_POSITION, DWPOS_CENTER, DWPOS_FILL,
    DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE,
};

#[derive(Default)]
pub struct WallpaperLookup {
    pub by_path: HashMap<String, String>,
    pub by_rect: HashMap<Rect, String>,
}

pub fn get_all_wallpapers() -> WallpaperLookup {
    let mut out = WallpaperLookup::default();
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        if let Ok(dw) =
            CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL)
        {
            let count = dw.GetMonitorDevicePathCount().unwrap_or(0);
            for i in 0..count {
                if let Ok(mon_pw) = dw.GetMonitorDevicePathAt(i) {
                    let mon_id = mon_pw.to_string().unwrap_or_default();
                    if let Ok(wp_pw) = dw.GetWallpaper(PCWSTR(mon_pw.0)) {
                        let wp = wp_pw.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(wp_pw.0 as *const _));
                        if !wp.is_empty() {
                            if !mon_id.is_empty() {
                                out.by_path.insert(mon_id.to_uppercase(), wp.clone());
                            }
                            if let Ok(r) = dw.GetMonitorRECT(PCWSTR(mon_pw.0)) {
                                out.by_rect.insert(
                                    Rect {
                                        x: r.left,
                                        y: r.top,
                                        width: r.right - r.left,
                                        height: r.bottom - r.top,
                                    },
                                    wp,
                                );
                            }
                        }
                    }
                    CoTaskMemFree(Some(mon_pw.0 as *const _));
                }
            }
        }

        if should_uninit {
            CoUninitialize();
        }
    }
    out
}

pub fn set_wallpaper(display_id: &str, image_path: &str, fit: WallpaperFit) -> Result<(), String> {
    if !std::path::Path::new(image_path).exists() {
        return Err(format!("Image file does not exist: {}", image_path));
    }

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        let res = (|| -> Result<(), String> {
            let dw: IDesktopWallpaper =
                CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create IDesktopWallpaper: {}", e))?;

            let pos: DESKTOP_WALLPAPER_POSITION = match fit {
                WallpaperFit::Fill => DWPOS_FILL,
                WallpaperFit::Fit => DWPOS_FIT,
                WallpaperFit::Stretch => DWPOS_STRETCH,
                WallpaperFit::Tile => DWPOS_TILE,
                WallpaperFit::Center => DWPOS_CENTER,
                WallpaperFit::Span => DWPOS_SPAN,
            };
            let _ = dw.SetPosition(pos);

            // Resolve matching monitor ID from IDesktopWallpaper
            let count = dw
                .GetMonitorDevicePathCount()
                .map_err(|e| format!("GetMonitorDevicePathCount failed: {}", e))?;
            let target_upper = display_id.to_uppercase();
            let mut matched_id: Option<String> = None;

            for i in 0..count {
                if let Ok(mon_pw) = dw.GetMonitorDevicePathAt(i) {
                    let s = mon_pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(mon_pw.0 as *const _));
                    if s.to_uppercase() == target_upper {
                        matched_id = Some(s);
                        break;
                    }
                }
            }

            let mon_id_str = matched_id.unwrap_or_else(|| display_id.to_string());
            let mon_w: Vec<u16> = mon_id_str.encode_utf16().chain(Some(0)).collect();
            let img_w: Vec<u16> = image_path.encode_utf16().chain(Some(0)).collect();

            dw.SetWallpaper(PCWSTR(mon_w.as_ptr()), PCWSTR(img_w.as_ptr()))
                .map_err(|e| format!("IDesktopWallpaper::SetWallpaper failed: {}", e))?;
            Ok(())
        })();

        if should_uninit {
            CoUninitialize();
        }
        res
    }
}
