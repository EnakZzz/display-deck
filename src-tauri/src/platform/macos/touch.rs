use crate::models::TouchCapability;
use core_graphics::display::CGDirectDisplayID;
use std::collections::HashMap;
use std::process::Command;

/// Detects HID touchscreens / pen digitizers connected on macOS.
pub fn get_touch_capabilities() -> HashMap<CGDirectDisplayID, TouchCapability> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("ioreg")
        .args(["-r", "-c", "IOHIDDevice", "-l"])
        .output()
    else {
        return map;
    };
    let text = String::from_utf8_lossy(&out.stdout);

    // Check for USB/HID digitizer touchscreens (UsagePage = 13 / 0x0D, Usage = 4 TouchScreen or 2 Pen)
    let mut found_touch = false;
    let mut found_pen = false;
    let mut names = Vec::new();
    let mut current_product = String::new();

    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("\"Product\" = \"") {
            current_product = rest.trim_end_matches('"').to_string();
        } else if t.contains("\"PrimaryUsagePage\" = 13") {
            // Digitizer page; check product name
            let low = current_product.to_ascii_lowercase();
            if low.contains("touch") || low.contains("ilitek") || low.contains("goodix") || low.contains("eeti") {
                found_touch = true;
                if !current_product.is_empty() && !names.contains(&current_product) {
                    names.push(current_product.clone());
                }
            }
            if low.contains("pen") || low.contains("wacom") || low.contains("huion") || low.contains("xp-pen") {
                found_pen = true;
                if !current_product.is_empty() && !names.contains(&current_product) {
                    names.push(current_product.clone());
                }
            }
        }
    }

    if found_touch || found_pen {
        // Attach to first external display (or primary if only one)
        let ids = crate::platform::macos::display::active_display_ids();
        let target = ids
            .iter()
            .copied()
            .find(|&id| unsafe { core_graphics::display::CGDisplayIsBuiltin(id) == 0 })
            .or_else(|| ids.first().copied());
        if let Some(tid) = target {
            map.insert(
                tid,
                TouchCapability {
                    supported: found_touch,
                    max_contacts: if found_touch { 10 } else { 0 },
                    pen_supported: found_pen,
                    device_names: names,
                },
            );
        }
    }

    map
}
