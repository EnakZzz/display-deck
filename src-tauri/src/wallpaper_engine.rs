//! Wallpaper Engine integration (Windows):
//! - Discovers `wallpaper64.exe` / `wallpaper32.exe` from running processes, registry, or Steam libraries.
//! - Scans installed wallpapers from Steam Workshop (`431960`), `projects/myprojects`, and `projects/defaultprojects`.
//! - Reads active per-monitor assignments from `config.json`.
//! - Controls per-monitor wallpapers via Wallpaper Engine's official `-control` CLI.

use crate::models::{WallpaperEngineItem, WallpaperEngineStatus};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn query_status() -> WallpaperEngineStatus {
    #[cfg(target_os = "windows")]
    {
        win::query_status()
    }
    #[cfg(not(target_os = "windows"))]
    {
        WallpaperEngineStatus::default()
    }
}

pub fn apply_wallpaper(display_index_1based: u32, project_json_path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win::apply_wallpaper(display_index_1based, project_json_path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (display_index_1based, project_json_path);
        Err("Wallpaper Engine 集成仅支持 Windows".into())
    }
}

pub fn close_wallpaper(display_index_1based: u32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win::close_wallpaper(display_index_1based)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = display_index_1based;
        Err("Wallpaper Engine 集成仅支持 Windows".into())
    }
}

pub fn control_playback(action: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win::control_playback(action)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = action;
        Err("Wallpaper Engine 集成仅支持 Windows".into())
    }
}

#[cfg(target_os = "windows")]
mod win {
    use super::*;
    use serde::Deserialize;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    #[derive(Debug, Deserialize)]
    struct ProjectJson {
        title: Option<String>,
        #[serde(rename = "type")]
        wp_type: Option<String>,
        preview: Option<String>,
    }

    pub fn query_status() -> WallpaperEngineStatus {
        let (running, running_exe) = detect_running_exe();
        let exe_path = running_exe.or_else(discover_installed_exe);

        let Some(exe) = exe_path else {
            return WallpaperEngineStatus {
                installed: false,
                running: false,
                exe_path: None,
                wallpapers: Vec::new(),
                active_by_display_index: HashMap::new(),
            };
        };

        let we_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut wallpapers = Vec::new();

        // 1. Steam Workshop (steamapps/workshop/content/431960)
        if let Some(steamapps) = we_dir.parent().and_then(|p| p.parent()) {
            let ws_dir = steamapps.join("workshop").join("content").join("431960");
            scan_wallpaper_dir(&ws_dir, "workshop", &mut wallpapers);
        }

        // 2. Local custom projects
        scan_wallpaper_dir(&we_dir.join("projects").join("myprojects"), "myprojects", &mut wallpapers);

        // 3. Built-in default projects
        scan_wallpaper_dir(&we_dir.join("projects").join("defaultprojects"), "default", &mut wallpapers);

        // Sort: workshop first, then myprojects, then default; alphabetically by title within group
        wallpapers.sort_by(|a, b| {
            source_rank(&a.source)
                .cmp(&source_rank(&b.source))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });

        let active_by_display_index = read_active_assignments(&we_dir, &wallpapers);

        WallpaperEngineStatus {
            installed: true,
            running,
            exe_path: Some(exe.to_string_lossy().to_string()),
            wallpapers,
            active_by_display_index,
        }
    }

    pub fn apply_wallpaper(display_index_1based: u32, project_json_path: &str) -> Result<(), String> {
        let exe = detect_running_exe()
            .1
            .or_else(discover_installed_exe)
            .ok_or_else(|| "未检测到 Wallpaper Engine 安装路径".to_string())?;
        if !Path::new(project_json_path).exists() {
            return Err(format!("壁纸文件不存在: {}", project_json_path));
        }
        let monitor_zero_based = display_index_1based.saturating_sub(1).to_string();
        let out = Command::new(&exe)
            .args([
                "-control",
                "openWallpaper",
                "-file",
                project_json_path,
                "-monitor",
                &monitor_zero_based,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("调用 Wallpaper Engine 失败: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "Wallpaper Engine 返回错误 ({})",
                out.status.code().unwrap_or(-1)
            ));
        }
        Ok(())
    }

    pub fn close_wallpaper(display_index_1based: u32) -> Result<(), String> {
        let exe = detect_running_exe()
            .1
            .or_else(discover_installed_exe)
            .ok_or_else(|| "未检测到 Wallpaper Engine 安装路径".to_string())?;
        let monitor_zero_based = display_index_1based.saturating_sub(1).to_string();
        let out = Command::new(&exe)
            .args(["-control", "closeWallpaper", "-monitor", &monitor_zero_based])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("关闭动态壁纸失败: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "Wallpaper Engine 关闭壁纸失败 ({})",
                out.status.code().unwrap_or(-1)
            ));
        }
        Ok(())
    }

    pub fn control_playback(action: &str) -> Result<(), String> {
        let cmd = match action {
            "play" | "pause" | "mute" | "unmute" => action,
            _ => return Err(format!("不支持的控制指令: {}", action)),
        };
        let exe = detect_running_exe()
            .1
            .or_else(discover_installed_exe)
            .ok_or_else(|| "未检测到 Wallpaper Engine 安装路径".to_string())?;
        let out = Command::new(&exe)
            .args(["-control", cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("控制 Wallpaper Engine 失败: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "Wallpaper Engine 控制返回错误 ({})",
                out.status.code().unwrap_or(-1)
            ));
        }
        Ok(())
    }

    fn source_rank(s: &str) -> u8 {
        match s {
            "workshop" => 0,
            "myprojects" => 1,
            _ => 2,
        }
    }

    fn detect_running_exe() -> (bool, Option<PathBuf>) {
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$p = Get-Process -Name wallpaper64,wallpaper32 -ErrorAction SilentlyContinue | Select-Object -First 1; if ($p) { $p.Path }",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out {
            let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !text.is_empty() {
                let path = PathBuf::from(&text);
                if path.exists() {
                    return (true, Some(path));
                }
                return (true, None);
            }
        }
        (false, None)
    }

    fn discover_installed_exe() -> Option<PathBuf> {
        // 1. Check Steam libraryfolders.vdf + common drives
        let mut candidate_roots: Vec<PathBuf> = vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"C:\SteamLibrary"),
            PathBuf::from(r"D:\SteamLibrary"),
            PathBuf::from(r"E:\SteamLibrary"),
            PathBuf::from(r"F:\SteamLibrary"),
            PathBuf::from(r"G:\SteamLibrary"),
        ];

        // Parse Steam's libraryfolders.vdf if present
        let vdf = PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf) {
            for line in content.lines() {
                let t = line.trim();
                if t.starts_with("\"path\"") {
                    let parts: Vec<&str> = t.split('"').collect();
                    if parts.len() >= 4 {
                        let p = parts[3].replace("\\\\", "\\");
                        candidate_roots.push(PathBuf::from(p));
                    }
                }
            }
        }

        for root in candidate_roots {
            let we_dir = root.join("steamapps").join("common").join("wallpaper_engine");
            let exe64 = we_dir.join("wallpaper64.exe");
            if exe64.exists() {
                return Some(exe64);
            }
            let exe32 = we_dir.join("wallpaper32.exe");
            if exe32.exists() {
                return Some(exe32);
            }
        }
        None
    }

    fn scan_wallpaper_dir(dir: &Path, source: &str, out: &mut Vec<WallpaperEngineItem>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let folder = entry.path();
            if !folder.is_dir() {
                continue;
            }
            let pj_path = folder.join("project.json");
            if !pj_path.exists() {
                continue;
            }
            let Ok(text) = fs::read_to_string(&pj_path) else {
                continue;
            };
            let Ok(pj) = serde_json::from_str::<ProjectJson>(&text) else {
                continue;
            };
            let folder_name = folder
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let title = pj
                .title
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| folder_name.clone());
            let wallpaper_type = pj
                .wp_type
                .unwrap_or_else(|| "scene".to_string())
                .to_lowercase();
            let preview_path = pj
                .preview
                .map(|p| folder.join(p))
                .filter(|p| p.exists())
                .map(|p| p.to_string_lossy().to_string());

            out.push(WallpaperEngineItem {
                id: format!("{}:{}", source, folder_name),
                title,
                wallpaper_type,
                source: source.to_string(),
                project_json_path: pj_path.to_string_lossy().to_string(),
                preview_path,
                folder_path: folder.to_string_lossy().to_string(),
            });
        }
    }

    fn read_active_assignments(
        we_dir: &Path,
        items: &[WallpaperEngineItem],
    ) -> HashMap<u32, String> {
        let mut active = HashMap::new();
        let cfg_path = we_dir.join("config.json");
        let Ok(text) = fs::read_to_string(&cfg_path) else {
            return active;
        };
        let Ok(root) = serde_json::from_str::<serde_json::Value>(&text) else {
            return active;
        };
        let Some(obj) = root.as_object() else {
            return active;
        };

        // Find first user profile key (skip `?installdirectory`)
        for (k, v) in obj {
            if k.starts_with('?') {
                continue;
            }
            if let Some(selected) = v
                .get("general")
                .and_then(|g| g.get("wallpaperconfig"))
                .and_then(|wc| wc.get("selectedwallpapers"))
                .and_then(|sw| sw.as_object())
            {
                for (mon_key, entry) in selected {
                    if let Some(idx_str) = mon_key.strip_prefix("Monitor") {
                        if let Ok(zero_idx) = idx_str.parse::<u32>() {
                            if let Some(file_str) = entry.get("file").and_then(|f| f.as_str()) {
                                let norm_file = file_str.replace('/', "\\").to_ascii_lowercase();
                                if let Some(matched) = items.iter().find(|it| {
                                    let norm_folder =
                                        it.folder_path.replace('/', "\\").to_ascii_lowercase();
                                    norm_file.starts_with(&norm_folder)
                                }) {
                                    active.insert(zero_idx + 1, matched.id.clone());
                                }
                            }
                        }
                    }
                }
                break;
            }
        }
        active
    }
}
