use crate::models::{
    AppRoutingConfig, AppWindowRule, DisplayInfo, RunningAppInfo, WindowPlacementMode,
};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::process::Command;
use std::sync::OnceLock;

#[derive(Default)]
struct MacRoutingRuntime {
    seeded: bool,
    was_enabled: bool,
    seen_keys: HashSet<String>,
}

static RUNTIME: OnceLock<Mutex<MacRoutingRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<MacRoutingRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(MacRoutingRuntime::default()))
}

pub fn list_running_apps(displays: &[DisplayInfo]) -> Vec<RunningAppInfo> {
    let script = r#"
tell application "System Events"
  set out to ""
  repeat with p in (every application process whose background only is false)
    set pname to name of p
    set wcount to count of windows of p
    if wcount > 0 then
      set wtitle to ""
      set wx to 0
      set wy to 0
      try
        set wtitle to name of window 1 of p
        set pos to position of window 1 of p
        set wx to item 1 of pos
        set wy to item 2 of pos
      end try
      set out to out & pname & "\t" & wcount & "\t" & wx & "\t" & wy & "\t" & wtitle & linefeed
    end if
  end repeat
  return out
end tell
"#;
    let Ok(out) = Command::new("osascript").args(["-e", script]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let mut apps = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.splitn(5, '\t').collect();
        if parts.len() < 4 {
            continue;
        }
        let pname = parts[0].trim();
        if pname.is_empty() || pname.eq_ignore_ascii_case("DisplayDeck") {
            continue;
        }
        let wcount: u32 = parts[1].trim().parse().unwrap_or(1);
        let wx: i32 = parts[2].trim().parse().unwrap_or(0);
        let wy: i32 = parts[3].trim().parse().unwrap_or(0);
        let wtitle = parts.get(4).map(|s| s.trim()).unwrap_or("").to_string();
        let disp_id = displays
            .iter()
            .find(|d| d.bounds.contains(wx + 20, wy + 20))
            .map(|d| d.id.clone());

        apps.push(RunningAppInfo {
            process_name: pname.to_string(),
            exe_path: format!("/Applications/{}.app", pname),
            window_title: wtitle,
            current_display_id: disp_id,
            window_count: wcount,
        });
    }
    apps
}

pub fn tick_app_routing(displays: &[DisplayInfo], cfg: &AppRoutingConfig) {
    let mut rt = runtime().lock();
    if !cfg.enabled || cfg.rules.iter().all(|r| !r.enabled) {
        rt.was_enabled = false;
        return;
    }

    let running = list_running_apps(displays);
    if !rt.seeded || !rt.was_enabled {
        rt.seen_keys.clear();
        for a in &running {
            rt.seen_keys.insert(format!("{}:{}", a.process_name, a.window_count));
        }
        rt.seeded = true;
        rt.was_enabled = true;
        return;
    }

    let active_names: HashSet<String> = running
        .iter()
        .map(|a| a.process_name.to_ascii_lowercase())
        .collect();
    rt.seen_keys.retain(|k| {
        let p = k.split(':').next().unwrap_or("").to_ascii_lowercase();
        active_names.contains(&p)
    });

    for app in running {
        let key = format!("{}:{}", app.process_name, app.window_count);
        if rt.seen_keys.contains(&key) {
            continue;
        }
        rt.seen_keys.insert(key);

        let app_low = app.process_name.to_ascii_lowercase();
        let Some(rule) = cfg.rules.iter().find(|r| {
            r.enabled && normalize_mac_app(&r.match_process) == app_low
        }) else {
            continue;
        };

        if app.current_display_id.as_deref() != Some(&rule.target_display_id) {
            let _ = apply_rule_now(displays, rule);
        }
    }
}

pub fn apply_rule_now(displays: &[DisplayInfo], rule: &AppWindowRule) -> Result<u32, String> {
    let target = displays
        .iter()
        .find(|d| d.id == rule.target_display_id)
        .ok_or_else(|| "目标显示器未连接".to_string())?;

    let app_name = normalize_mac_app_display(&rule.match_process);
    let b = target.work_area;
    let escaped = app_name.replace('"', "\\\"");

    let script = match rule.placement {
        WindowPlacementMode::Maximize => format!(
            r#"
tell application "System Events"
  if exists application process "{name}" then
    tell application process "{name}"
      set c to 0
      repeat with w in windows
        set position of w to {{{x}, {y}}}
        set size of w to {{{w}, {h}}}
        set c to c + 1
      end repeat
      return c
    end tell
  end if
  return 0
end tell
"#,
            name = escaped,
            x = b.x,
            y = b.y + 25,
            w = b.width,
            h = (b.height - 25).max(200),
        ),
        _ => format!(
            r#"
tell application "System Events"
  if exists application process "{name}" then
    tell application process "{name}"
      set c to 0
      repeat with w in windows
        set sz to size of w
        set ww to item 1 of sz
        set wh to item 2 of sz
        if ww > {mw} then set ww to {mw}
        if wh > {mh} then set wh to {mh}
        set nx to {x} + (({dw} - ww) div 2)
        set ny to {y} + (({dh} - wh) div 2)
        set position of w to {{nx, ny}}
        set c to c + 1
      end repeat
      return c
    end tell
  end if
  return 0
end tell
"#,
            name = escaped,
            x = b.x,
            y = b.y,
            dw = b.width,
            dh = b.height,
            mw = (b.width * 94) / 100,
            mh = (b.height * 92) / 100,
        ),
    };

    let out = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("osascript failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let moved = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u32>()
        .unwrap_or(0);
    Ok(moved)
}

fn normalize_mac_app(s: &str) -> String {
    normalize_mac_app_display(s).to_ascii_lowercase()
}

fn normalize_mac_app_display(s: &str) -> String {
    let trimmed = s.trim();
    let base = std::path::Path::new(trimmed)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| trimmed.to_string());
    base.strip_suffix(".app")
        .or_else(|| base.strip_suffix(".APP"))
        .unwrap_or(&base)
        .to_string()
}
