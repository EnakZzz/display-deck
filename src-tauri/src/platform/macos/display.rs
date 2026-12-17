use crate::edid::{
    compute_gamut_info, estimate_link_bandwidth, parse_edid, pnp_manufacturer_name, ParsedEdid,
    DCI_P3_PRIMARIES, SRGB_PRIMARIES,
};
use crate::models::{
    compute_aspect_ratio, AudioCapability, ColorGamutInfo, DdcExtras, DisplayInfo,
    DisplayModeOption, Rect,
};
use crate::platform::macos::{audio, brightness, touch, wallpaper};
use core_foundation::array::CFArrayGetCount;
use core_foundation::array::CFArrayGetValueAtIndex;
use core_foundation::base::CFRelease;
use core_graphics::display::{
    CGDirectDisplayID, CGDisplay, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayIsBuiltin,
    CGDisplayIsMain, CGDisplayModeGetPixelHeight, CGDisplayModeGetPixelWidth,
    CGDisplayModeGetRefreshRate, CGDisplayRotation, CGDisplayScreenSize, CGGetActiveDisplayList,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::c_void;
use std::process::Command;

type CGDisplayModeRef = *const c_void;
type CGDisplayConfigRef = *mut c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDisplayCopyAllDisplayModes(
        display: CGDirectDisplayID,
        options: *const c_void,
    ) -> core_foundation::array::CFArrayRef;
    fn CGDisplayModeGetWidth(mode: CGDisplayModeRef) -> usize;
    fn CGDisplayModeGetHeight(mode: CGDisplayModeRef) -> usize;
    fn CGDisplayModeIsUsableForDesktopGUI(mode: CGDisplayModeRef) -> bool;
    fn CGBeginDisplayConfiguration(config: *mut CGDisplayConfigRef) -> i32;
    fn CGConfigureDisplayWithDisplayMode(
        config: CGDisplayConfigRef,
        display: CGDirectDisplayID,
        mode: CGDisplayModeRef,
        options: *const c_void,
    ) -> i32;
    fn CGCompleteDisplayConfiguration(config: CGDisplayConfigRef, option: u32) -> i32;
    fn CGCancelDisplayConfiguration(config: CGDisplayConfigRef) -> i32;
}

pub fn get_displays() -> Vec<DisplayInfo> {
    let ids = active_display_ids();
    let edid_map = collect_edids_via_ioreg();
    let audio_eps = audio::enumerate_audio_endpoints();
    let touch_info = touch::get_touch_capabilities();
    let wp_map = wallpaper::get_all_wallpapers();

    let mut displays = Vec::new();

    for disp_id in ids {
        let bounds_cg = unsafe { CGDisplayBounds(disp_id) };
        let bounds = Rect {
            x: bounds_cg.origin.x.round() as i32,
            y: bounds_cg.origin.y.round() as i32,
            width: bounds_cg.size.width.round() as i32,
            height: bounds_cg.size.height.round() as i32,
        };

        let is_primary = unsafe { CGDisplayIsMain(disp_id) != 0 };
        let is_builtin = unsafe { CGDisplayIsBuiltin(disp_id) != 0 };
        let rotation = unsafe { CGDisplayRotation(disp_id) };

        let (physical_width, physical_height, mut refresh_rate_hz) = unsafe {
            let mode = CGDisplayCopyDisplayMode(disp_id);
            if !mode.is_null() {
                let pw = CGDisplayModeGetPixelWidth(mode) as u32;
                let ph = CGDisplayModeGetPixelHeight(mode) as u32;
                let hz = CGDisplayModeGetRefreshRate(mode);
                core_foundation::base::CFRelease(mode as *const _);
                (pw, ph, hz)
            } else {
                (
                    bounds.width.unsigned_abs(),
                    bounds.height.unsigned_abs(),
                    60.0,
                )
            }
        };
        if refresh_rate_hz <= 0.5 {
            // Built-in ProMotion / Retina panels often report 0.0 from CGDisplayModeGetRefreshRate
            refresh_rate_hz = 60.0;
        }
        refresh_rate_hz = (refresh_rate_hz * 100.0).round() / 100.0;

        let scale_percent = if bounds.width > 0 {
            ((physical_width as f64 / bounds.width as f64) * 100.0).round() as u32
        } else {
            100
        };

        let orientation = match rotation.round() as i32 {
            90 => "Portrait",
            180 => "Landscape (Flipped)",
            270 => "Portrait (Flipped)",
            _ => "Landscape",
        }
        .to_string();

        let cg_disp = CGDisplay::new(disp_id);
        let vendor_num = cg_disp.vendor_number();
        let model_num = cg_disp.model_number();
        let serial_num = cg_disp.serial_number();

        let edid_parsed: Option<ParsedEdid> = edid_map
            .get(&(vendor_num, model_num))
            .or_else(|| edid_map.get(&(0, disp_id)))
            .cloned();

        let size_mm_cg = unsafe { CGDisplayScreenSize(disp_id) };
        let physical_width_mm = edid_parsed
            .as_ref()
            .and_then(|e| e.width_mm)
            .or_else(|| {
                if size_mm_cg.width > 20.0 {
                    Some(size_mm_cg.width.round() as u32)
                } else {
                    None
                }
            });
        let physical_height_mm = edid_parsed
            .as_ref()
            .and_then(|e| e.height_mm)
            .or_else(|| {
                if size_mm_cg.height > 20.0 {
                    Some(size_mm_cg.height.round() as u32)
                } else {
                    None
                }
            });

        let (diagonal_inches, ppi) = match (physical_width_mm, physical_height_mm) {
            (Some(wmm), Some(hmm)) if wmm > 0 && hmm > 0 => {
                let diag_mm = ((wmm as f64).powi(2) + (hmm as f64).powi(2)).sqrt();
                let diag_in = (diag_mm / 25.4 * 10.0).round() / 10.0;
                let diag_px = ((physical_width as f64).powi(2)
                    + (physical_height as f64).powi(2))
                .sqrt();
                let ppi_val = Some((diag_px / (diag_mm / 25.4) * 10.0).round() / 10.0);
                (Some(diag_in), ppi_val)
            }
            _ => (None, None),
        };

        let manufacturer_code = edid_parsed
            .as_ref()
            .map(|e| e.manufacturer_code.clone())
            .unwrap_or_else(|| {
                if is_builtin || vendor_num == 0x0610 {
                    "APP".to_string()
                } else {
                    format!("{:04X}", vendor_num)
                }
            });
        let manufacturer = edid_parsed
            .as_ref()
            .map(|e| {
                if e.manufacturer_name == "Unknown" {
                    e.manufacturer_code.clone()
                } else {
                    e.manufacturer_name.clone()
                }
            })
            .unwrap_or_else(|| {
                let n = pnp_manufacturer_name(&manufacturer_code);
                if n == "Unknown" {
                    manufacturer_code.clone()
                } else {
                    n.to_string()
                }
            });
        let product_code = edid_parsed
            .as_ref()
            .map(|e| e.product_code.clone())
            .unwrap_or_else(|| format!("{:04X}", model_num));

        let name = edid_parsed
            .as_ref()
            .and_then(|e| e.monitor_name.clone())
            .unwrap_or_else(|| {
                if is_builtin {
                    "Built-in Retina Display".to_string()
                } else {
                    format!("{} {}", manufacturer, product_code)
                }
            });

        // Gamut: EDID chromaticity if available, otherwise Display P3 estimate for modern Apple Retina panels
        let gamut: Option<ColorGamutInfo> = edid_parsed
            .as_ref()
            .and_then(|e| e.gamut.clone())
            .or_else(|| {
                if is_builtin {
                    Some(compute_gamut_info(
                        DCI_P3_PRIMARIES[0],
                        DCI_P3_PRIMARIES[1],
                        DCI_P3_PRIMARIES[2],
                        [0.3127, 0.3290],
                        "Display P3 (Built-in)",
                    ))
                } else {
                    Some(compute_gamut_info(
                        SRGB_PRIMARIES[0],
                        SRGB_PRIMARIES[1],
                        SRGB_PRIMARIES[2],
                        [0.3127, 0.3290],
                        "sRGB (Fallback)",
                    ))
                }
            });

        let edid_basic_audio = edid_parsed
            .as_ref()
            .map(|e| e.cea_basic_audio)
            .unwrap_or(false);
        let audio_cap = match_audio(&audio_eps, &name, &manufacturer, edid_basic_audio, is_builtin);
        let brightness_cap = brightness::query_brightness(disp_id, is_builtin);
        let touch_cap = touch_info.get(&disp_id).cloned().unwrap_or_default();
        let current_wallpaper = wp_map.get(&disp_id).cloned();

        let id_str = format!("macos-display-{}", disp_id);
        let (available_modes, available_scales) =
            enumerate_macos_modes_and_scales(disp_id, physical_width);

        let conn_type = if is_builtin {
            "Internal (eDP)".to_string()
        } else {
            "External (DP / HDMI / USB-C)".to_string()
        };
        let bpc_val = edid_parsed
            .as_ref()
            .and_then(|e| e.bits_per_channel_hint)
            .or(Some(if is_builtin { 10 } else { 8 }));
        let link_bandwidth = estimate_link_bandwidth(
            &conn_type,
            edid_parsed.as_ref(),
            physical_width,
            physical_height,
            refresh_rate_hz,
            bpc_val,
            Some("RGB"),
        );

        displays.push(DisplayInfo {
            id: id_str,
            os_handle_id: disp_id.to_string(),
            index: 0,
            name,
            manufacturer,
            manufacturer_code,
            product_code,
            serial_number: edid_parsed
                .as_ref()
                .and_then(|e| e.serial_number.clone())
                .or_else(|| {
                    if serial_num > 0 {
                        Some(serial_num.to_string())
                    } else {
                        None
                    }
                }),
            manufacture_year: edid_parsed.as_ref().and_then(|e| e.manufacture_year),
            manufacture_week: edid_parsed.as_ref().and_then(|e| e.manufacture_week),
            is_primary,
            is_builtin,
            connection_type: if is_builtin {
                "Internal (eDP)".into()
            } else {
                "External (DP / HDMI / USB-C)".into()
            },
            bounds,
            work_area: bounds,
            physical_width,
            physical_height,
            scale_percent,
            refresh_rate_hz,
            aspect_ratio: compute_aspect_ratio(physical_width, physical_height),
            orientation,
            physical_width_mm,
            physical_height_mm,
            diagonal_inches,
            ppi,
            bits_per_channel: edid_parsed
                .as_ref()
                .and_then(|e| e.bits_per_channel_hint)
                .or(Some(if is_builtin { 10 } else { 8 })),
            color_encoding: Some("RGB".into()),
            hdr_supported: is_builtin,
            hdr_enabled: false,
            wcg_supported: is_builtin,
            wcg_enabled: is_builtin,
            sdr_white_level_nits: None,
            gamut,
            icc_profile: None,
            audio: audio_cap,
            brightness: brightness_cap,
            touch: touch_cap,
            current_wallpaper,
            ddc: DdcExtras::default(),
            available_modes,
            available_scales,
            recommended_scale_percent: Some(if is_builtin { 200 } else { 100 }),
            link_bandwidth,
        });
    }

    displays.sort_by_key(|d| (d.bounds.x, d.bounds.y));
    for (idx, d) in displays.iter_mut().enumerate() {
        d.index = (idx + 1) as u32;
    }
    displays
}

pub fn get_monitor_rects_fast() -> Vec<(String, Rect)> {
    let mut out: Vec<(String, Rect)> = active_display_ids()
        .into_iter()
        .map(|id| {
            let b = unsafe { CGDisplayBounds(id) };
            (
                format!("macos-display-{}", id),
                Rect {
                    x: b.origin.x.round() as i32,
                    y: b.origin.y.round() as i32,
                    width: b.size.width.round() as i32,
                    height: b.size.height.round() as i32,
                },
            )
        })
        .collect();
    out.sort_by_key(|(_, r)| (r.x, r.y));
    out
}

pub fn parse_display_id(display_id: &str) -> Option<CGDirectDisplayID> {
    display_id
        .strip_prefix("macos-display-")
        .unwrap_or(display_id)
        .parse::<u32>()
        .ok()
}

pub fn position_webview_on_rect(window: &tauri::WebviewWindow, rect: Rect) -> Result<(), String> {
    use tauri::{LogicalPosition, LogicalSize};
    window
        .set_position(LogicalPosition::new(rect.x as f64, rect.y as f64))
        .map_err(|e| format!("set_position failed: {}", e))?;
    window
        .set_size(LogicalSize::new(rect.width as f64, rect.height as f64))
        .map_err(|e| format!("set_size failed: {}", e))?;
    Ok(())
}

fn enumerate_macos_modes_and_scales(
    disp_id: CGDirectDisplayID,
    native_px_w: u32,
) -> (Vec<DisplayModeOption>, Vec<u32>) {
    let mut grouped: BTreeMap<(u32, u32), BTreeSet<u32>> = BTreeMap::new();
    let mut scales: BTreeSet<u32> = BTreeSet::new();

    unsafe {
        let arr = CGDisplayCopyAllDisplayModes(disp_id, std::ptr::null());
        if !arr.is_null() {
            let count = CFArrayGetCount(arr);
            for i in 0..count {
                let mode = CFArrayGetValueAtIndex(arr, i) as CGDisplayModeRef;
                if mode.is_null() || !CGDisplayModeIsUsableForDesktopGUI(mode) {
                    continue;
                }
                let lw = CGDisplayModeGetWidth(mode) as u32;
                let lh = CGDisplayModeGetHeight(mode) as u32;
                let pw = CGDisplayModeGetPixelWidth(mode as *mut _) as u32;
                let mut hz = CGDisplayModeGetRefreshRate(mode as *mut _).round() as u32;
                if hz == 0 {
                    hz = 60;
                }
                if lw >= 640 && lh >= 480 {
                    grouped.entry((lw, lh)).or_default().insert(hz);
                    if native_px_w > 0 && lw > 0 {
                        let eff_scale = ((native_px_w as f64 / lw as f64) * 100.0).round() as u32;
                        let snapped = ((eff_scale + 12) / 25) * 25;
                        if (100..=300).contains(&snapped) && pw >= lw {
                            scales.insert(snapped);
                        }
                    }
                }
            }
            CFRelease(arr as *const _);
        }
    }

    let mut list: Vec<DisplayModeOption> = grouped
        .into_iter()
        .map(|((w, h), hz_set)| {
            let mut rates: Vec<u32> = hz_set.into_iter().collect();
            rates.sort_by(|a, b| b.cmp(a));
            DisplayModeOption {
                width: w,
                height: h,
                refresh_rates: rates,
                is_native: false,
            }
        })
        .collect();
    list.sort_by(|a, b| {
        let aa = (a.width as u64) * (a.height as u64);
        let ab = (b.width as u64) * (b.height as u64);
        ab.cmp(&aa).then_with(|| b.width.cmp(&a.width))
    });
    if let Some(first) = list.first_mut() {
        first.is_native = true;
    }

    let scale_vec: Vec<u32> = if scales.is_empty() {
        vec![100, 150, 200]
    } else {
        scales.into_iter().collect()
    };
    (list, scale_vec)
}

pub fn set_display_mode(
    display_id: &str,
    width: u32,
    height: u32,
    refresh_rate_hz: u32,
) -> Result<(), String> {
    let disp_id = parse_display_id(display_id)
        .ok_or_else(|| format!("Invalid macOS display ID: {}", display_id))?;

    unsafe {
        let arr = CGDisplayCopyAllDisplayModes(disp_id, std::ptr::null());
        if arr.is_null() {
            return Err("CGDisplayCopyAllDisplayModes returned null".into());
        }
        let count = CFArrayGetCount(arr);
        let mut matched: CGDisplayModeRef = std::ptr::null();
        let mut best_pw = 0usize;

        for i in 0..count {
            let mode = CFArrayGetValueAtIndex(arr, i) as CGDisplayModeRef;
            if mode.is_null() || !CGDisplayModeIsUsableForDesktopGUI(mode) {
                continue;
            }
            let lw = CGDisplayModeGetWidth(mode) as u32;
            let lh = CGDisplayModeGetHeight(mode) as u32;
            let pw = CGDisplayModeGetPixelWidth(mode as *mut _);
            let mut hz = CGDisplayModeGetRefreshRate(mode as *mut _).round() as u32;
            if hz == 0 {
                hz = 60;
            }
            let hz_ok = refresh_rate_hz == 0 || (hz as i32 - refresh_rate_hz as i32).abs() <= 1;
            if lw == width && lh == height && hz_ok && pw >= best_pw {
                matched = mode;
                best_pw = pw;
            }
        }

        if matched.is_null() {
            CFRelease(arr as *const _);
            return Err(format!("未找到匹配模式 {}×{} @ {}Hz", width, height, refresh_rate_hz));
        }

        let mut cfg: CGDisplayConfigRef = std::ptr::null_mut();
        if CGBeginDisplayConfiguration(&mut cfg) != 0 {
            CFRelease(arr as *const _);
            return Err("CGBeginDisplayConfiguration failed".into());
        }
        if CGConfigureDisplayWithDisplayMode(cfg, disp_id, matched, std::ptr::null()) != 0 {
            CGCancelDisplayConfiguration(cfg);
            CFRelease(arr as *const _);
            return Err("CGConfigureDisplayWithDisplayMode failed".into());
        }
        // kCGConfigurePermanently = 2
        let rc = CGCompleteDisplayConfiguration(cfg, 2);
        CFRelease(arr as *const _);
        if rc != 0 {
            return Err(format!("CGCompleteDisplayConfiguration failed ({})", rc));
        }
    }
    Ok(())
}

pub fn set_display_scale(display_id: &str, scale_percent: u32) -> Result<(), String> {
    let disp_id = parse_display_id(display_id)
        .ok_or_else(|| format!("Invalid macOS display ID: {}", display_id))?;

    // Find current native pixel width & refresh rate, then pick the closest scaled logical mode
    let (native_px_w, cur_hz) = unsafe {
        let cur = CGDisplayCopyDisplayMode(disp_id);
        if cur.is_null() {
            return Err("Failed to read current display mode".into());
        }
        let pw = CGDisplayModeGetPixelWidth(cur) as u32;
        let hz = CGDisplayModeGetRefreshRate(cur).round() as u32;
        CFRelease(cur as *const _);
        (pw, hz)
    };

    if scale_percent == 0 {
        return Err("Invalid scale percentage".into());
    }
    let target_logical_w = ((native_px_w as f64) * 100.0 / (scale_percent as f64)).round() as i32;

    let (modes, _) = enumerate_macos_modes_and_scales(disp_id, native_px_w);
    let best = modes
        .into_iter()
        .min_by_key(|m| (m.width as i32 - target_logical_w).abs())
        .ok_or_else(|| "未找到匹配的缩放模式".to_string())?;

    set_display_mode(display_id, best.width, best.height, cur_hz)
}

pub fn active_display_ids() -> Vec<CGDirectDisplayID> {
    let mut count: u32 = 0;
    let mut ids = [0u32; 32];
    unsafe {
        if CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut count) == 0 {
            return ids[..count as usize].to_vec();
        }
    }
    Vec::new()
}

fn match_audio(
    endpoints: &[audio::AudioEndpointInfo],
    name: &str,
    manufacturer: &str,
    edid_basic_audio: bool,
    is_builtin: bool,
) -> AudioCapability {
    let name_low = name.to_ascii_lowercase();
    let mfg_low = manufacturer.to_ascii_lowercase();

    let found = endpoints.iter().find(|e| {
        if is_builtin && e.is_builtin {
            return true;
        }
        if !is_builtin && e.is_display_transport {
            let fn_low = e.name.to_ascii_lowercase();
            if fn_low.contains(&name_low) || (!mfg_low.is_empty() && fn_low.contains(&mfg_low)) {
                return true;
            }
        }
        false
    });

    if let Some(ep) = found {
        AudioCapability {
            supported: true,
            edid_basic_audio,
            endpoint_name: Some(ep.name.clone()),
            endpoint_id: Some(ep.id.to_string()),
            is_active: true,
            is_default: ep.is_default,
            volume_percent: ep.volume_percent,
            muted: ep.muted,
        }
    } else {
        AudioCapability {
            supported: edid_basic_audio || is_builtin,
            edid_basic_audio,
            endpoint_name: None,
            endpoint_id: None,
            is_active: false,
            is_default: false,
            volume_percent: None,
            muted: None,
        }
    }
}

/// Reads EDID blobs from IORegistry (`ioreg -lw0`) — works on both Intel and Apple Silicon.
fn collect_edids_via_ioreg() -> HashMap<(u32, u32), ParsedEdid> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("ioreg")
        .args(["-lw0", "-r", "-c", "IOMobileFramebuffer"])
        .output()
    else {
        return map;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    extract_edids_from_ioreg_text(&text, &mut map);

    if map.is_empty() {
        if let Ok(out2) = Command::new("ioreg")
            .args(["-lw0", "-r", "-c", "IODisplayConnect"])
            .output()
        {
            extract_edids_from_ioreg_text(&String::from_utf8_lossy(&out2.stdout), &mut map);
        }
    }
    map
}

fn extract_edids_from_ioreg_text(text: &str, out: &mut HashMap<(u32, u32), ParsedEdid>) {
    let mut cur_vendor = 0u32;
    let mut cur_prod = 0u32;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("\"DisplayVendorID\" = ") {
            cur_vendor = rest.trim().parse().unwrap_or(0);
        } else if let Some(rest) = trimmed.strip_prefix("\"DisplayProductID\" = ") {
            cur_prod = rest.trim().parse().unwrap_or(0);
        } else if trimmed.contains("\"IODisplayEDID\" = <") || trimmed.contains("\"EDID\" = <") {
            if let (Some(start), Some(end)) = (trimmed.find('<'), trimmed.rfind('>')) {
                let hex = &trimmed[start + 1..end];
                if let Some(bytes) = decode_hex(hex) {
                    if let Some(parsed) = parse_edid(&bytes) {
                        out.insert((cur_vendor, cur_prod), parsed);
                    }
                }
            }
        }
    }
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if clean.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        let b = u8::from_str_radix(&clean[i..i + 2], 16).ok()?;
        bytes.push(b);
    }
    Some(bytes)
}
