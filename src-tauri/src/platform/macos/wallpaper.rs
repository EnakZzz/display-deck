use crate::models::WallpaperFit;
use crate::platform::macos::display::parse_display_id;
use core_graphics::display::CGDirectDisplayID;
use objc2::rc::Retained;
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_foundation::{MainThreadMarker, NSDictionary, NSNumber, NSString, NSURL};
use std::collections::HashMap;

pub fn get_all_wallpapers() -> HashMap<CGDirectDisplayID, String> {
    let mut map = HashMap::new();
    // Safe fallback if called off main thread: query via osascript or NSScreen if on main
    if let Some(mtm) = MainThreadMarker::new() {
        let ws = unsafe { NSWorkspace::sharedWorkspace() };
        let screens = NSScreen::screens(mtm);
        let key = NSString::from_str("NSScreenNumber");
        for i in 0..screens.count() {
            let screen = screens.objectAtIndex(i);
            let desc = screen.deviceDescription();
            if let Some(num_obj) = desc.objectForKey(&key) {
                if let Ok(num) = num_obj.downcast::<NSNumber>() {
                    let disp_id = num.unsignedIntValue();
                    if let Some(url) = unsafe { ws.desktopImageURLForScreen(&screen) } {
                        if let Some(path) = unsafe { url.path() } {
                            map.insert(disp_id, path.to_string());
                        }
                    }
                }
            }
        }
    }
    map
}

pub fn set_wallpaper(display_id: &str, image_path: &str, _fit: WallpaperFit) -> Result<(), String> {
    let target_id = parse_display_id(display_id)
        .ok_or_else(|| format!("Invalid macOS display ID: {}", display_id))?;

    if !std::path::Path::new(image_path).exists() {
        return Err(format!("Image file does not exist: {}", image_path));
    }

    // Use NSWorkspace when on main thread, otherwise fallback to AppleScript desktop index
    if let Some(mtm) = MainThreadMarker::new() {
        let ws = unsafe { NSWorkspace::sharedWorkspace() };
        let screens = NSScreen::screens(mtm);
        let key = NSString::from_str("NSScreenNumber");
        for i in 0..screens.count() {
            let screen = screens.objectAtIndex(i);
            let desc = screen.deviceDescription();
            if let Some(num_obj) = desc.objectForKey(&key) {
                if let Ok(num) = num_obj.downcast::<NSNumber>() {
                    if num.unsignedIntValue() == target_id {
                        let ns_path = NSString::from_str(image_path);
                        let url = unsafe { NSURL::fileURLWithPath(&ns_path) };
                        let empty_opts: Retained<NSDictionary<NSString, objc2::runtime::AnyObject>> =
                            NSDictionary::new();
                        unsafe {
                            ws.setDesktopImageURL_forScreen_options_error(
                                &url,
                                &screen,
                                &empty_opts,
                            )
                            .map_err(|e| format!("NSWorkspace setDesktopImageURL failed: {:?}", e))?;
                        }
                        return Ok(());
                    }
                }
            }
        }
    }

    // Fallback: AppleScript per-desktop wallpaper setting (works from any thread!)
    let ids = crate::platform::macos::display::active_display_ids();
    let idx = ids.iter().position(|&id| id == target_id).unwrap_or(0) + 1;
    let escaped = image_path.replace('"', "\\\"");
    let script = format!(
        "tell application \"System Events\" to set picture of desktop {} to POSIX file \"{}\"",
        idx, escaped
    );
    let out = std::process::Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("osascript failed: {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
