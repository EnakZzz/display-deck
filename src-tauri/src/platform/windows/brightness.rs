use crate::models::BrightnessCapability;
use crate::platform::windows::display::find_hmonitor_for_display_id;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetMonitorContrast,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    SetMonitorBrightness, SetMonitorContrast, PHYSICAL_MONITOR,
};
use windows::Win32::Graphics::Gdi::HMONITOR;

pub fn query_brightness(hmonitor_raw: isize, is_builtin: bool) -> BrightnessCapability {
    // 1. Try DDC/CI via dxva2 first (standard for external monitors)
    if let Some(cap) = query_ddcci(HMONITOR(hmonitor_raw as *mut core::ffi::c_void)) {
        return cap;
    }

    // 2. For built-in laptop panels (eDP / LVDS / Internal), try WMI
    if is_builtin {
        if let Some(cur) = query_wmi_brightness() {
            return BrightnessCapability {
                supported: true,
                method: "WMI (Internal)".to_string(),
                current: Some(cur),
                min: 0,
                max: 100,
                contrast_supported: false,
                contrast_current: None,
            };
        }
    }

    BrightnessCapability {
        supported: false,
        method: if is_builtin {
            "WMI Unavailable".to_string()
        } else {
            "DDC/CI Unavailable".to_string()
        },
        current: None,
        min: 0,
        max: 100,
        contrast_supported: false,
        contrast_current: None,
    }
}

pub fn set_brightness(display_id: &str, value: u32) -> Result<(), String> {
    let clamped = value.min(100);
    let (hmon_raw, is_builtin) = find_hmonitor_for_display_id(display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?;

    if set_ddcci_brightness(HMONITOR(hmon_raw as *mut core::ffi::c_void), clamped).is_ok() {
        return Ok(());
    }

    if is_builtin {
        return set_wmi_brightness(clamped);
    }

    Err("DDC/CI brightness adjustment failed (ensure DDC/CI is enabled in monitor OSD)".into())
}

pub fn set_contrast(display_id: &str, value: u32) -> Result<(), String> {
    let clamped = value.min(100);
    let (hmon_raw, _) = find_hmonitor_for_display_id(display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?;

    set_ddcci_contrast(HMONITOR(hmon_raw as *mut core::ffi::c_void), clamped)
}

fn query_ddcci(hmon: HMONITOR) -> Option<BrightnessCapability> {
    unsafe {
        let mut count: u32 = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
            return None;
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, &mut phys).is_err() {
            return None;
        }

        let mut min_b: u32 = 0;
        let mut cur_b: u32 = 0;
        let mut max_b: u32 = 100;
        let mut got_b = false;
        for attempt in 0..3 {
            if GetMonitorBrightness(phys[0].hPhysicalMonitor, &mut min_b, &mut cur_b, &mut max_b)
                != 0
            {
                got_b = true;
                break;
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(35));
            }
        }

        let mut min_c: u32 = 0;
        let mut cur_c: u32 = 0;
        let mut max_c: u32 = 100;
        let mut got_c = false;
        if got_b {
            for attempt in 0..2 {
                if GetMonitorContrast(phys[0].hPhysicalMonitor, &mut min_c, &mut cur_c, &mut max_c)
                    != 0
                {
                    got_c = true;
                    break;
                }
                if attempt == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
            }
        }

        let _ = DestroyPhysicalMonitors(&phys);

        if got_b {
            let pct_b = normalize_to_100(cur_b, min_b, max_b);
            let pct_c = if got_c {
                Some(normalize_to_100(cur_c, min_c, max_c))
            } else {
                None
            };
            Some(BrightnessCapability {
                supported: true,
                method: "DDC/CI".to_string(),
                current: Some(pct_b),
                min: 0,
                max: 100,
                contrast_supported: got_c,
                contrast_current: pct_c,
            })
        } else {
            None
        }
    }
}

fn set_ddcci_brightness(hmon: HMONITOR, percent: u32) -> Result<(), String> {
    unsafe {
        let mut count: u32 = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count)
            .map_err(|e| format!("GetNumberOfPhysicalMonitors failed: {}", e))?;
        if count == 0 {
            return Err("No physical monitor handles".into());
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, &mut phys)
            .map_err(|e| format!("GetPhysicalMonitors failed: {}", e))?;

        let mut min_b = 0u32;
        let mut cur_b = 0u32;
        let mut max_b = 100u32;
        let _ = GetMonitorBrightness(phys[0].hPhysicalMonitor, &mut min_b, &mut cur_b, &mut max_b);
        let target = denormalize_from_100(percent, min_b, max_b);

        let mut ok = false;
        for attempt in 0..3 {
            if SetMonitorBrightness(phys[0].hPhysicalMonitor, target) != 0 {
                ok = true;
                break;
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(35));
            }
        }
        let _ = DestroyPhysicalMonitors(&phys);

        if ok {
            Ok(())
        } else {
            Err("SetMonitorBrightness returned false".into())
        }
    }
}

fn set_ddcci_contrast(hmon: HMONITOR, percent: u32) -> Result<(), String> {
    unsafe {
        let mut count: u32 = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count)
            .map_err(|e| format!("GetNumberOfPhysicalMonitors failed: {}", e))?;
        if count == 0 {
            return Err("No physical monitor handles".into());
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, &mut phys)
            .map_err(|e| format!("GetPhysicalMonitors failed: {}", e))?;

        let mut min_c = 0u32;
        let mut cur_c = 0u32;
        let mut max_c = 100u32;
        let _ = GetMonitorContrast(phys[0].hPhysicalMonitor, &mut min_c, &mut cur_c, &mut max_c);
        let target = denormalize_from_100(percent, min_c, max_c);

        let mut ok = false;
        for attempt in 0..3 {
            if SetMonitorContrast(phys[0].hPhysicalMonitor, target) != 0 {
                ok = true;
                break;
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(35));
            }
        }
        let _ = DestroyPhysicalMonitors(&phys);

        if ok {
            Ok(())
        } else {
            Err("SetMonitorContrast returned false".into())
        }
    }
}

fn normalize_to_100(cur: u32, min: u32, max: u32) -> u32 {
    if max <= min {
        return cur.min(100);
    }
    (((cur.saturating_sub(min)) as f64 / (max - min) as f64) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u32
}

fn denormalize_from_100(pct: u32, min: u32, max: u32) -> u32 {
    if max <= min {
        return pct.min(100);
    }
    min + ((pct.min(100) as f64 / 100.0) * (max - min) as f64).round() as u32
}

/// WMI brightness query for built-in laptop panels (hidden PowerShell-free or lightweight CIM).
fn query_wmi_brightness() -> Option<u32> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness | Select-Object -First 1).CurrentBrightness",
        ])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse::<u32>().ok()
}

fn set_wmi_brightness(value: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let script = format!(
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Select-Object -First 1) | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={}}} | Out-Null",
        value.min(100)
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| format!("WMI brightness exec failed: {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
