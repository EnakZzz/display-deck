use crate::models::{
    DisplayInfo, MultiMonitorTaskbarAppMode, TaskbarPosition, TaskbarSystemState,
};
use std::collections::HashMap;
use std::process::Command;

fn read_default(domain: &str, key: &str) -> Option<String> {
    let out = Command::new("defaults")
        .args(["read", domain, key])
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

pub fn get_taskbar_state(displays: &[DisplayInfo]) -> TaskbarSystemState {
    let orient = read_default("com.apple.dock", "orientation")
        .unwrap_or_else(|| "bottom".into())
        .to_ascii_lowercase();
    let position = match orient.as_str() {
        "left" => TaskbarPosition::Left,
        "right" => TaskbarPosition::Right,
        _ => TaskbarPosition::Bottom,
    };

    let auto_hide = read_default("com.apple.dock", "autohide")
        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    // On macOS, spans-displays == 0 means each display has independent Spaces / menu bar & Dock switching
    let spans = read_default("com.apple.spaces", "spans-displays")
        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let show_on_all_displays = !spans;

    let mut per_display_positions = HashMap::new();
    for d in displays {
        per_display_positions.insert(d.id.clone(), position);
    }

    TaskbarSystemState {
        position,
        auto_hide,
        show_on_all_displays,
        multi_monitor_app_mode: MultiMonitorTaskbarAppMode::All,
        share_any_window: false,
        align_center: true,
        per_display_positions,
    }
}

pub fn set_taskbar_global_options(
    auto_hide: Option<bool>,
    show_on_all_displays: Option<bool>,
    _multi_monitor_app_mode: Option<MultiMonitorTaskbarAppMode>,
    _share_any_window: Option<bool>,
    _align_center: Option<bool>,
) -> Result<bool, String> {
    let mut restart_needed = false;

    if let Some(ah) = auto_hide {
        let val = if ah { "true" } else { "false" };
        let status = Command::new("defaults")
            .args(["write", "com.apple.dock", "autohide", "-bool", val])
            .status()
            .map_err(|e| format!("defaults write autohide failed: {}", e))?;
        if !status.success() {
            return Err("设置 Dock 自动隐藏失败".into());
        }
        let _ = restart_dock();
    }

    if let Some(show_all) = show_on_all_displays {
        let spans_val = if show_all { "false" } else { "true" };
        let _ = Command::new("defaults")
            .args(["write", "com.apple.spaces", "spans-displays", "-bool", spans_val])
            .status();
        restart_needed = true;
    }

    Ok(restart_needed)
}

pub fn set_taskbar_position(
    _display_id: Option<&str>,
    _is_primary: bool,
    position: TaskbarPosition,
    _all_displays: &[DisplayInfo],
) -> Result<bool, String> {
    let orient = match position {
        TaskbarPosition::Left => "left",
        TaskbarPosition::Right => "right",
        TaskbarPosition::Bottom => "bottom",
        TaskbarPosition::Top => {
            return Err("macOS 原生 Dock 仅支持底部、左侧或右侧".into());
        }
    };
    let status = Command::new("defaults")
        .args(["write", "com.apple.dock", "orientation", "-string", orient])
        .status()
        .map_err(|e| format!("defaults write orientation failed: {}", e))?;
    if !status.success() {
        return Err("设置 Dock 位置失败".into());
    }
    let _ = restart_dock();
    Ok(false)
}

pub fn restart_dock() -> Result<(), String> {
    let _ = Command::new("killall").arg("Dock").status();
    Ok(())
}
