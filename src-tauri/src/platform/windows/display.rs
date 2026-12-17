use crate::edid::{estimate_link_bandwidth, parse_edid, pnp_manufacturer_name, ParsedEdid};
use crate::models::{
    compute_aspect_ratio, AudioCapability, DisplayInfo, DisplayModeOption, Rect, TouchCapability,
};
use crate::platform::windows::{audio, brightness, ddc, touch, wallpaper};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::mem::size_of;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes,
    QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPONENT_VIDEO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPOSITE_VIDEO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SVIDEO, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EXTERNAL, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_ROTATION_IDENTITY, DISPLAYCONFIG_ROTATION_ROTATE180,
    DISPLAYCONFIG_ROTATION_ROTATE270, DISPLAYCONFIG_ROTATION_ROTATE90,
    DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE_0,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY,
    QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LUID, RECT};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, CreateDCW, DeleteDC, EnumDisplayMonitors, EnumDisplaySettingsExW,
    GetMonitorInfoW, CDS_TEST, CDS_UPDATEREGISTRY, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS,
    ENUM_DISPLAY_SETTINGS_MODE, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE,
};
use windows::Win32::UI::ColorSystem::GetICMProfileW;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

#[derive(Debug, Clone)]
struct EnumMonitorRecord {
    hmonitor: isize,
    gdi_device: String,
    bounds: Rect,
    work_area: Rect,
    is_primary: bool,
    scale_percent: u32,
    dev_width: u32,
    dev_height: u32,
    dev_freq: f64,
}

const DPI_SCALE_VALUES: &[u32] = &[100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
const DISPLAYCONFIG_DEVICE_INFO_GET_DPI_SCALE: i32 = -3;
const DISPLAYCONFIG_DEVICE_INFO_SET_DPI_SCALE: i32 = -4;

#[repr(C)]
struct DisplayConfigSourceDpiScaleGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min_scale_rel: i32,
    cur_scale_rel: i32,
    max_scale_rel: i32,
}

#[repr(C)]
struct DisplayConfigSourceDpiScaleSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    scale_rel: i32,
}

#[derive(Debug, Clone)]
struct CcdTargetRecord {
    adapter_id: LUID,
    source_id: u32,
    target_adapter_id: LUID,
    target_id: u32,
    friendly_name: String,
    monitor_device_path: String,
    output_tech: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY,
    is_builtin: bool,
    refresh_hz: f64,
    orientation: String,
    bits_per_channel: Option<u32>,
    color_encoding: Option<String>,
    hdr_supported: bool,
    hdr_enabled: bool,
    wcg_supported: bool,
    wcg_enabled: bool,
    sdr_white_level_nits: Option<u32>,
    edid_mfg_id: u16,
    edid_prod_id: u16,
    available_scales: Vec<u32>,
    recommended_scale: Option<u32>,
    ccd_scale_percent: Option<u32>,
}

pub fn get_displays() -> Vec<DisplayInfo> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let raw_monitors = enumerate_monitors();
    let ccd_map = query_ccd_targets();
    let touch_map = touch::get_touch_capabilities();
    let audio_endpoints = audio::enumerate_audio_endpoints();
    let wp_info = wallpaper::get_all_wallpapers();

    let mut displays = Vec::new();

    for m in raw_monitors {
        let ccd = ccd_map.get(&m.gdi_device);

        let monitor_device_path = ccd
            .map(|c| c.monitor_device_path.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| m.gdi_device.clone());

        let (edid_parsed, container_id) = read_edid_and_container(&monitor_device_path);

        let is_builtin = ccd.map(|c| c.is_builtin).unwrap_or(false);
        let connection_type = ccd
            .map(|c| format_output_technology(c.output_tech))
            .unwrap_or_else(|| "Display".to_string());

        let refresh_rate_hz = ccd
            .map(|c| c.refresh_hz)
            .filter(|&hz| hz > 1.0)
            .unwrap_or(m.dev_freq);
        let refresh_rate_hz = (refresh_rate_hz * 100.0).round() / 100.0;

        let physical_width = if m.dev_width > 0 {
            m.dev_width
        } else {
            m.bounds.width.unsigned_abs()
        };
        let physical_height = if m.dev_height > 0 {
            m.dev_height
        } else {
            m.bounds.height.unsigned_abs()
        };

        let aspect_ratio = compute_aspect_ratio(physical_width, physical_height);
        let orientation = ccd
            .map(|c| c.orientation.clone())
            .unwrap_or_else(|| {
                if physical_width >= physical_height {
                    "Landscape".into()
                } else {
                    "Portrait".into()
                }
            });

        let (manufacturer_code, manufacturer, product_code) = if let Some(ref e) = edid_parsed {
            (
                e.manufacturer_code.clone(),
                if e.manufacturer_name == "Unknown" {
                    e.manufacturer_code.clone()
                } else {
                    e.manufacturer_name.clone()
                },
                e.product_code.clone(),
            )
        } else if let Some(c) = ccd {
            let code = decode_edid_mfg_id(c.edid_mfg_id);
            let name = pnp_manufacturer_name(&code);
            (
                code.clone(),
                if name == "Unknown" {
                    code
                } else {
                    name.to_string()
                },
                format!("{:04X}", c.edid_prod_id),
            )
        } else {
            ("UNK".into(), "Generic".into(), "0000".into())
        };

        let name = edid_parsed
            .as_ref()
            .and_then(|e| e.monitor_name.clone())
            .or_else(|| {
                ccd.map(|c| c.friendly_name.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| format!("{} {}", manufacturer, product_code));

        let physical_width_mm = edid_parsed.as_ref().and_then(|e| e.width_mm);
        let physical_height_mm = edid_parsed.as_ref().and_then(|e| e.height_mm);
        let (diagonal_inches, ppi) = match (physical_width_mm, physical_height_mm) {
            (Some(wmm), Some(hmm)) if wmm > 0 && hmm > 0 => {
                let diag_mm = ((wmm as f64).powi(2) + (hmm as f64).powi(2)).sqrt();
                let diag_in = (diag_mm / 25.4 * 10.0).round() / 10.0;
                let diag_px = ((physical_width as f64).powi(2)
                    + (physical_height as f64).powi(2))
                .sqrt();
                let ppi_val = if diag_in > 0.1 {
                    Some((diag_px / (diag_mm / 25.4) * 10.0).round() / 10.0)
                } else {
                    None
                };
                (Some(diag_in), ppi_val)
            }
            _ => (None, None),
        };

        let bits_per_channel = ccd
            .and_then(|c| c.bits_per_channel)
            .or_else(|| edid_parsed.as_ref().and_then(|e| e.bits_per_channel_hint));
        let color_encoding = ccd.and_then(|c| c.color_encoding.clone());
        let hdr_supported = ccd.map(|c| c.hdr_supported).unwrap_or(false);
        let hdr_enabled = ccd.map(|c| c.hdr_enabled).unwrap_or(false);
        let wcg_supported = ccd.map(|c| c.wcg_supported).unwrap_or(false);
        let wcg_enabled = ccd.map(|c| c.wcg_enabled).unwrap_or(false);
        let sdr_white_level_nits = ccd.and_then(|c| c.sdr_white_level_nits);
        let gamut = edid_parsed.as_ref().and_then(|e| e.gamut.clone());
        let icc_profile = read_icc_profile_name(&m.gdi_device);

        // Match audio capability (EDID CEA-861 + WASAPI endpoints)
        let edid_basic_audio = edid_parsed
            .as_ref()
            .map(|e| e.cea_basic_audio)
            .unwrap_or(false);
        let audio_cap = match_audio_for_display(
            &audio_endpoints,
            container_id.as_deref(),
            &name,
            &manufacturer,
            &manufacturer_code,
            edid_basic_audio,
            is_builtin,
        );

        // Touch / Pen capability mapped by HMONITOR
        let touch_cap = touch_map
            .get(&m.hmonitor)
            .cloned()
            .unwrap_or_else(TouchCapability::default);

        // Brightness capability (DDC/CI or WMI for internal)
        let brightness_cap = brightness::query_brightness(m.hmonitor, is_builtin);
        // Extended DDC/CI capabilities (input source, color preset, sharpness, etc.)
        let ddc_extras = ddc::query_ddc_extras(m.hmonitor);

        // Match per-monitor wallpaper via device path or rect
        let current_wallpaper = wp_info
            .by_path
            .get(&monitor_device_path.to_uppercase())
            .cloned()
            .or_else(|| wp_info.by_rect.get(&m.bounds).cloned());

        let available_modes = enumerate_display_modes(&m.gdi_device);
        let available_scales = ccd
            .map(|c| c.available_scales.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec![100, 125, 150, 175, 200]);
        let recommended_scale_percent = ccd.and_then(|c| c.recommended_scale);
        let link_bandwidth = estimate_link_bandwidth(
            &connection_type,
            edid_parsed.as_ref(),
            physical_width,
            physical_height,
            refresh_rate_hz,
            bits_per_channel,
            color_encoding.as_deref(),
        );
        let scale_percent = ccd.and_then(|c| c.ccd_scale_percent).unwrap_or(m.scale_percent);

        displays.push(DisplayInfo {
            id: monitor_device_path.clone(),
            os_handle_id: m.gdi_device.clone(),
            index: 0,
            name,
            manufacturer,
            manufacturer_code,
            product_code,
            serial_number: edid_parsed.as_ref().and_then(|e| e.serial_number.clone()),
            manufacture_year: edid_parsed.as_ref().and_then(|e| e.manufacture_year),
            manufacture_week: edid_parsed.as_ref().and_then(|e| e.manufacture_week),
            is_primary: m.is_primary,
            is_builtin,
            connection_type,
            bounds: m.bounds,
            work_area: m.work_area,
            physical_width,
            physical_height,
            scale_percent,
            refresh_rate_hz,
            aspect_ratio,
            orientation,
            physical_width_mm,
            physical_height_mm,
            diagonal_inches,
            ppi,
            bits_per_channel,
            color_encoding,
            hdr_supported,
            hdr_enabled,
            wcg_supported,
            wcg_enabled,
            sdr_white_level_nits,
            gamut,
            icc_profile,
            audio: audio_cap,
            brightness: brightness_cap,
            touch: touch_cap,
            current_wallpaper,
            ddc: ddc_extras,
            available_modes,
            available_scales,
            recommended_scale_percent,
            link_bandwidth,
        });
    }

    // Preserve Windows Display Settings numbering (\\.\DISPLAY1 -> #1, DISPLAY2 -> #2, etc.)
    for d in displays.iter_mut() {
        let parsed_num = d
            .os_handle_id
            .rsplit("DISPLAY")
            .next()
            .and_then(|s| s.parse::<u32>().ok());
        d.index = parsed_num.unwrap_or(0);
    }
    displays.sort_by_key(|d| (if d.index == 0 { u32::MAX } else { d.index }, d.bounds.x, d.bounds.y));
    let mut fallback_idx = 1u32;
    for d in displays.iter_mut() {
        if d.index == 0 {
            d.index = fallback_idx;
        }
        fallback_idx += 1;
    }

    displays
}

/// Fast monitor bounds lookup for mouse barrier sync (without slow DDC/CI queries).
pub fn get_monitor_rects_fast() -> Vec<(String, Rect)> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let raw_monitors = enumerate_monitors();
    let ccd_map = query_ccd_targets();
    let mut out: Vec<(String, Rect)> = raw_monitors
        .into_iter()
        .map(|m| {
            let id = ccd_map
                .get(&m.gdi_device)
                .map(|c| c.monitor_device_path.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| m.gdi_device.clone());
            (id, m.bounds)
        })
        .collect();
    out.sort_by_key(|(_, r)| (r.x, r.y));
    out
}

/// Resolve a `display_id` back to `(HMONITOR, is_builtin)` quickly for DDC/WMI control.
pub fn find_hmonitor_for_display_id(display_id: &str) -> Option<(isize, bool)> {
    let raw_monitors = enumerate_monitors();
    let ccd_map = query_ccd_targets();
    for m in raw_monitors {
        let ccd = ccd_map.get(&m.gdi_device);
        let id = ccd
            .map(|c| c.monitor_device_path.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| m.gdi_device.clone());
        if id.eq_ignore_ascii_case(display_id) || m.gdi_device.eq_ignore_ascii_case(display_id) {
            return Some((m.hmonitor, ccd.map(|c| c.is_builtin).unwrap_or(false)));
        }
    }
    None
}

fn enumerate_monitors() -> Vec<EnumMonitorRecord> {
    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<EnumMonitorRecord>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _).as_bool() {
            let gdi_device = utf16_cstr(&info.szDevice);
            let r = info.monitorInfo.rcMonitor;
            let w = info.monitorInfo.rcWork;
            let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;

            let mut dpi_x: u32 = 96;
            let mut dpi_y: u32 = 96;
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let scale_percent = ((dpi_x as f64 / 96.0) * 100.0).round() as u32;

            let mut dm = DEVMODEW::default();
            dm.dmSize = size_of::<DEVMODEW>() as u16;
            let mut dev_width = (r.right - r.left).unsigned_abs();
            let mut dev_height = (r.bottom - r.top).unsigned_abs();
            let mut dev_freq = 60.0;
            let dev_wide: Vec<u16> = gdi_device.encode_utf16().chain(Some(0)).collect();
            if EnumDisplaySettingsExW(PCWSTR(dev_wide.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm, Default::default()).as_bool() {
                if dm.dmPelsWidth > 0 && dm.dmPelsHeight > 0 {
                    dev_width = dm.dmPelsWidth;
                    dev_height = dm.dmPelsHeight;
                }
                if dm.dmDisplayFrequency > 0 {
                    dev_freq = dm.dmDisplayFrequency as f64;
                }
            }

            list.push(EnumMonitorRecord {
                hmonitor: hmon.0 as isize,
                gdi_device,
                bounds: Rect {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                },
                work_area: Rect {
                    x: w.left,
                    y: w.top,
                    width: w.right - w.left,
                    height: w.bottom - w.top,
                },
                is_primary,
                scale_percent: if scale_percent == 0 { 100 } else { scale_percent },
                dev_width,
                dev_height,
                dev_freq,
            });
        }
        BOOL(1)
    }

    let mut records: Vec<EnumMonitorRecord> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_proc),
            LPARAM(&mut records as *mut _ as isize),
        );
    }
    records
}

fn query_ccd_targets() -> HashMap<String, CcdTargetRecord> {
    let mut map = HashMap::new();
    unsafe {
        let mut path_count: u32 = 0;
        let mut mode_count: u32 = 0;
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).0
            != 0
        {
            return map;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
        .0 != 0
        {
            return map;
        }

        for path in paths.iter().take(path_count as usize) {
            let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut src_name.header) != 0 {
                continue;
            }
            let gdi_device = utf16_cstr(&src_name.viewGdiDeviceName);

            let mut tgt_name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut tgt_name.header) != 0 {
                continue;
            }
            let friendly_name = utf16_cstr(&tgt_name.monitorFriendlyDeviceName);
            let monitor_device_path = utf16_cstr(&tgt_name.monitorDevicePath);

            let refresh_hz = if path.targetInfo.refreshRate.Denominator > 0 {
                path.targetInfo.refreshRate.Numerator as f64
                    / path.targetInfo.refreshRate.Denominator as f64
            } else {
                0.0
            };

            let orientation = match path.targetInfo.rotation {
                DISPLAYCONFIG_ROTATION_IDENTITY => "Landscape",
                DISPLAYCONFIG_ROTATION_ROTATE90 => "Portrait",
                DISPLAYCONFIG_ROTATION_ROTATE180 => "Landscape (Flipped)",
                DISPLAYCONFIG_ROTATION_ROTATE270 => "Portrait (Flipped)",
                _ => "Landscape",
            }
            .to_string();

            let is_builtin = matches!(
                tgt_name.outputTechnology,
                DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                    | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                    | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
                    | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
            );

            // Advanced Color Info (HDR, WCG, Bits per channel, Color Encoding)
            let mut adv_color = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                    size: size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            let (mut bits_per_channel, mut color_encoding, mut hdr_supported, mut hdr_enabled, mut wcg_supported, mut wcg_enabled) =
                (None, None, false, false, false, false);
            if DisplayConfigGetDeviceInfo(&mut adv_color.header) == 0 {
                let flags = adv_color.Anonymous.value;
                hdr_supported = (flags & 0x01) != 0;
                hdr_enabled = (flags & 0x02) != 0;
                wcg_enabled = (flags & 0x04) != 0;
                wcg_supported = hdr_supported || wcg_enabled;
                if adv_color.bitsPerColorChannel > 0 {
                    bits_per_channel = Some(adv_color.bitsPerColorChannel);
                }
                color_encoding = Some(format_color_encoding(adv_color.colorEncoding.0));
            }

            let mut sdr_white_level_nits = None;
            if hdr_enabled {
                let mut sdr = DISPLAYCONFIG_SDR_WHITE_LEVEL {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                        size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                        adapterId: path.targetInfo.adapterId,
                        id: path.targetInfo.id,
                    },
                    SDRWhiteLevel: 0,
                };
                if DisplayConfigGetDeviceInfo(&mut sdr.header) == 0 && sdr.SDRWhiteLevel > 0 {
                    sdr_white_level_nits =
                        Some(((sdr.SDRWhiteLevel as f64) * 80.0 / 1000.0).round() as u32);
                }
            }

            let (available_scales, recommended_scale, ccd_scale_percent) =
                query_ccd_dpi_scale(path.sourceInfo.adapterId, path.sourceInfo.id);

            map.insert(
                gdi_device,
                CcdTargetRecord {
                    adapter_id: path.sourceInfo.adapterId,
                    source_id: path.sourceInfo.id,
                    target_adapter_id: path.targetInfo.adapterId,
                    target_id: path.targetInfo.id,
                    friendly_name,
                    monitor_device_path,
                    output_tech: tgt_name.outputTechnology,
                    is_builtin,
                    refresh_hz,
                    orientation,
                    bits_per_channel,
                    color_encoding,
                    hdr_supported,
                    hdr_enabled,
                    wcg_supported,
                    wcg_enabled,
                    sdr_white_level_nits,
                    edid_mfg_id: tgt_name.edidManufactureId,
                    edid_prod_id: tgt_name.edidProductCodeId,
                    available_scales,
                    recommended_scale,
                    ccd_scale_percent,
                },
            );
        }
    }
    map
}

fn read_edid_and_container(monitor_device_path: &str) -> (Option<ParsedEdid>, Option<String>) {
    // Example path: \\?\DISPLAY#DEL42D0#5&202a0b96&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}
    let parts: Vec<&str> = monitor_device_path.split('#').collect();
    if parts.len() < 3 {
        return (None, None);
    }
    let hw_id = parts[1];
    let instance_id = parts[2];
    let dev_key_path = format!("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{}\\{}", hw_id, instance_id);
    let params_key_path = format!("{}\\Device Parameters", dev_key_path);

    let edid_bytes = read_reg_binary(&params_key_path, "EDID");
    let parsed = edid_bytes.as_deref().and_then(parse_edid);
    let container_id = read_reg_string(&dev_key_path, "ContainerID");

    (parsed, container_id)
}

fn read_reg_binary(subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let val_w: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .0 != 0
        {
            return None;
        }
        let mut data_type = REG_VALUE_TYPE::default();
        let mut len: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            None,
            Some(&mut len),
        );
        if res.0 != 0 || len == 0 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let res2 = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        );
        let _ = RegCloseKey(hkey);
        if res2.0 == 0 {
            buf.truncate(len as usize);
            Some(buf)
        } else {
            None
        }
    }
}

fn read_reg_string(subkey: &str, value_name: &str) -> Option<String> {
    let bytes = read_reg_binary(subkey, value_name)?;
    if bytes.len() < 2 {
        return None;
    }
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let s = utf16_cstr(&u16s);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn read_icc_profile_name(gdi_device: &str) -> Option<String> {
    let driver: Vec<u16> = "DISPLAY".encode_utf16().chain(Some(0)).collect();
    let device: Vec<u16> = gdi_device.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let hdc = CreateDCW(
            PCWSTR(driver.as_ptr()),
            PCWSTR(device.as_ptr()),
            PCWSTR::null(),
            None,
        );
        if hdc.is_invalid() {
            return None;
        }
        let mut size: u32 = 512;
        let mut buf = vec![0u16; size as usize];
        let ok = GetICMProfileW(hdc, &mut size, PWSTR(buf.as_mut_ptr())).as_bool();
        let _ = DeleteDC(hdc);
        if ok {
            let full = utf16_cstr(&buf);
            if !full.is_empty() {
                return std::path::Path::new(&full)
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .or(Some(full));
            }
        }
        None
    }
}

fn match_audio_for_display(
    endpoints: &[audio::AudioEndpointInfo],
    container_id: Option<&str>,
    monitor_name: &str,
    manufacturer: &str,
    manufacturer_code: &str,
    edid_basic_audio: bool,
    is_builtin: bool,
) -> AudioCapability {
    // 1. Exact ContainerID match (most reliable on Windows PnP!)
    if let Some(cid) = container_id {
        let cid_norm = cid.trim().to_ascii_lowercase();
        if let Some(ep) = endpoints.iter().find(|e| {
            e.container_id
                .as_deref()
                .map(|c| c.trim().to_ascii_lowercase() == cid_norm)
                .unwrap_or(false)
        }) {
            return AudioCapability {
                supported: true,
                edid_basic_audio,
                endpoint_name: Some(ep.friendly_name.clone()),
                endpoint_id: Some(ep.id.clone()),
                is_active: ep.is_active,
                is_default: ep.is_default,
                volume_percent: ep.volume_percent,
                muted: ep.muted,
            };
        }
    }

    // 2. Match by monitor name or model token against HDMI/DP audio endpoints
    let name_lower = monitor_name.to_ascii_lowercase();
    let name_tokens: Vec<&str> = name_lower
        .split_whitespace()
        .filter(|t| t.len() >= 4)
        .collect();
    let mfg_lower = manufacturer.to_ascii_lowercase();
    let code_lower = manufacturer_code.to_ascii_lowercase();

    if !is_builtin {
        if let Some(ep) = endpoints.iter().find(|e| {
            let fn_low = e.friendly_name.to_ascii_lowercase();
            let is_display_bus = fn_low.contains("nvidia")
                || fn_low.contains("amd")
                || fn_low.contains("intel(r) display")
                || fn_low.contains("high definition audio")
                || fn_low.contains("hdmi")
                || fn_low.contains("displayport");
            if !is_display_bus {
                return false;
            }
            if !name_lower.is_empty() && fn_low.contains(&name_lower) {
                return true;
            }
            if name_tokens.iter().any(|tok| fn_low.contains(tok)) {
                return true;
            }
            if mfg_lower.len() >= 3 && fn_low.contains(&mfg_lower) {
                return true;
            }
            if code_lower.len() == 3 && fn_low.contains(&code_lower) {
                return true;
            }
            false
        }) {
            return AudioCapability {
                supported: true,
                edid_basic_audio,
                endpoint_name: Some(ep.friendly_name.clone()),
                endpoint_id: Some(ep.id.clone()),
                is_active: ep.is_active,
                is_default: ep.is_default,
                volume_percent: ep.volume_percent,
                muted: ep.muted,
            };
        }
    }

    AudioCapability {
        supported: edid_basic_audio,
        edid_basic_audio,
        endpoint_name: None,
        endpoint_id: None,
        is_active: false,
        is_default: false,
        volume_percent: None,
        muted: None,
    }
}

fn format_output_technology(t: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> String {
    match t {
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 => "VGA",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SVIDEO => "S-Video",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPOSITE_VIDEO => "Composite",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPONENT_VIDEO => "Component",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI => "DVI",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI => "HDMI",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS => "LVDS (Internal)",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL => "DisplayPort",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED => "eDP (Internal)",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EXTERNAL => "UDI",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED => "UDI (Internal)",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL => "Internal",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST => "Miracast (Wireless)",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED => "USB / Indirect",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL => "Virtual",
        _ => "Digital",
    }
    .to_string()
}

fn format_color_encoding(enc: i32) -> String {
    match enc {
        0 => "RGB",
        1 => "YCbCr444",
        2 => "YCbCr422",
        3 => "YCbCr420",
        4 => "Intensity",
        _ => "RGB",
    }
    .to_string()
}

fn decode_edid_mfg_id(raw: u16) -> String {
    let swapped = raw.to_be();
    let c1 = (((swapped >> 10) & 0x1F) as u8).saturating_add(b'A' - 1) as char;
    let c2 = (((swapped >> 5) & 0x1F) as u8).saturating_add(b'A' - 1) as char;
    let c3 = ((swapped & 0x1F) as u8).saturating_add(b'A' - 1) as char;
    format!("{}{}{}", c1, c2, c3)
}

pub fn utf16_cstr(slice: &[u16]) -> String {
    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..len])
}

fn query_ccd_dpi_scale(adapter_id: LUID, source_id: u32) -> (Vec<u32>, Option<u32>, Option<u32>) {
    unsafe {
        let mut req = DisplayConfigSourceDpiScaleGet {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DISPLAYCONFIG_DEVICE_INFO_GET_DPI_SCALE),
                size: size_of::<DisplayConfigSourceDpiScaleGet>() as u32,
                adapterId: adapter_id,
                id: source_id,
            },
            min_scale_rel: 0,
            cur_scale_rel: 0,
            max_scale_rel: 0,
        };
        if DisplayConfigGetDeviceInfo(&mut req.header) != 0 {
            return (Vec::new(), None, None);
        }

        let max_arr = (DPI_SCALE_VALUES.len() - 1) as i32;
        let rec_idx = (-req.min_scale_rel).clamp(0, max_arr);
        let max_idx = (rec_idx + req.max_scale_rel).clamp(0, max_arr) as usize;
        let cur_idx = (rec_idx + req.cur_scale_rel).clamp(0, max_idx as i32) as usize;

        let scales = DPI_SCALE_VALUES[0..=max_idx].to_vec();
        let rec = Some(DPI_SCALE_VALUES[rec_idx as usize]);
        let cur = Some(DPI_SCALE_VALUES[cur_idx]);
        (scales, rec, cur)
    }
}

fn enumerate_display_modes(gdi_device: &str) -> Vec<DisplayModeOption> {
    let dev_wide: Vec<u16> = gdi_device.encode_utf16().chain(Some(0)).collect();
    let mut grouped: BTreeMap<(u32, u32), BTreeSet<u32>> = BTreeMap::new();

    unsafe {
        let mut mode_num: u32 = 0;
        loop {
            let mut dm = DEVMODEW::default();
            dm.dmSize = size_of::<DEVMODEW>() as u16;
            if !EnumDisplaySettingsExW(
                PCWSTR(dev_wide.as_ptr()),
                ENUM_DISPLAY_SETTINGS_MODE(mode_num),
                &mut dm,
                Default::default(),
            )
            .as_bool()
            {
                break;
            }
            mode_num += 1;

            if dm.dmBitsPerPel >= 32 && dm.dmPelsWidth >= 640 && dm.dmPelsHeight >= 480 {
                let hz = if dm.dmDisplayFrequency > 0 {
                    dm.dmDisplayFrequency
                } else {
                    60
                };
                grouped
                    .entry((dm.dmPelsWidth, dm.dmPelsHeight))
                    .or_default()
                    .insert(hz);
            }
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

    // Sort by pixel area descending, then width descending
    list.sort_by(|a, b| {
        let area_a = (a.width as u64) * (a.height as u64);
        let area_b = (b.width as u64) * (b.height as u64);
        area_b.cmp(&area_a).then_with(|| b.width.cmp(&a.width))
    });
    if let Some(first) = list.first_mut() {
        first.is_native = true;
    }
    list
}

fn resolve_gdi_and_ccd(display_id: &str) -> Option<(String, Option<CcdTargetRecord>)> {
    let raw_monitors = enumerate_monitors();
    let ccd_map = query_ccd_targets();
    for m in raw_monitors {
        let ccd = ccd_map.get(&m.gdi_device);
        let id = ccd
            .map(|c| c.monitor_device_path.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| m.gdi_device.clone());
        if id.eq_ignore_ascii_case(display_id) || m.gdi_device.eq_ignore_ascii_case(display_id) {
            return Some((m.gdi_device, ccd.cloned()));
        }
    }
    None
}

pub fn set_display_mode(
    display_id: &str,
    width: u32,
    height: u32,
    refresh_rate_hz: u32,
) -> Result<(), String> {
    let (gdi_device, _) = resolve_gdi_and_ccd(display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?;
    let dev_wide: Vec<u16> = gdi_device.encode_utf16().chain(Some(0)).collect();

    unsafe {
        // Start from current DEVMODE so we preserve orientation and multi-monitor layout
        let mut current_dm = DEVMODEW::default();
        current_dm.dmSize = size_of::<DEVMODEW>() as u16;
        if !EnumDisplaySettingsExW(
            PCWSTR(dev_wide.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut current_dm,
            Default::default(),
        )
        .as_bool()
        {
            return Err("Failed to query current display mode".into());
        }

        // Verify target mode is supported by scanning enumerated modes
        let mut chosen_hz = refresh_rate_hz;
        if chosen_hz == 0 {
            let modes = enumerate_display_modes(&gdi_device);
            chosen_hz = modes
                .iter()
                .find(|m| m.width == width && m.height == height)
                .and_then(|m| m.refresh_rates.first().copied())
                .unwrap_or(current_dm.dmDisplayFrequency.max(60));
        }

        current_dm.dmPelsWidth = width;
        current_dm.dmPelsHeight = height;
        current_dm.dmDisplayFrequency = chosen_hz;
        current_dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;

        // Safe pre-flight validation with CDS_TEST before applying
        let test_rc = ChangeDisplaySettingsExW(
            PCWSTR(dev_wide.as_ptr()),
            Some(&current_dm),
            HWND::default(),
            CDS_TEST,
            None,
        );
        if test_rc != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "不支持该显示模式 {}×{} @ {}Hz (code {})",
                width, height, chosen_hz, test_rc.0
            ));
        }

        let apply_rc = ChangeDisplaySettingsExW(
            PCWSTR(dev_wide.as_ptr()),
            Some(&current_dm),
            HWND::default(),
            CDS_UPDATEREGISTRY,
            None,
        );
        if apply_rc != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "切换显示模式失败 (code {})",
                apply_rc.0
            ));
        }
    }

    Ok(())
}

/// Enable or disable Windows Advanced Color / HDR for a specific display target.
pub fn set_hdr_state(display_id: &str, enabled: bool) -> Result<(), String> {
    let (_, ccd_opt) = resolve_gdi_and_ccd(display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?;
    let ccd = ccd_opt.ok_or_else(|| format!("CCD target not found: {}", display_id))?;
    unsafe {
        let mut req = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
        req.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
            size: size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32,
            adapterId: ccd.target_adapter_id,
            id: ccd.target_id,
        };
        req.Anonymous = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE_0 {
            value: if enabled { 1 } else { 0 },
        };
        let rc = DisplayConfigSetDeviceInfo(&req.header);
        if rc != 0 {
            return Err(format!("设置 Windows HDR 状态失败 (code {})", rc));
        }
    }
    Ok(())
}

pub fn set_display_scale(display_id: &str, scale_percent: u32) -> Result<(), String> {    let target_idx = DPI_SCALE_VALUES
        .iter()
        .position(|&v| v == scale_percent)
        .ok_or_else(|| format!("不支持的缩放比例: {}%", scale_percent))? as i32;

    let (_, ccd_opt) = resolve_gdi_and_ccd(display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?;
    let ccd = ccd_opt.ok_or_else(|| "无法获取显示器 CCD 源信息".to_string())?;

    unsafe {
        let mut get_req = DisplayConfigSourceDpiScaleGet {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DISPLAYCONFIG_DEVICE_INFO_GET_DPI_SCALE),
                size: size_of::<DisplayConfigSourceDpiScaleGet>() as u32,
                adapterId: ccd.adapter_id,
                id: ccd.source_id,
            },
            min_scale_rel: 0,
            cur_scale_rel: 0,
            max_scale_rel: 0,
        };
        if DisplayConfigGetDeviceInfo(&mut get_req.header) != 0 {
            return Err("读取显示器缩放范围失败".into());
        }

        let rec_idx = -get_req.min_scale_rel;
        let max_idx = rec_idx + get_req.max_scale_rel;
        if target_idx < 0 || target_idx > max_idx {
            return Err(format!("该显示器不支持 {}% 缩放", scale_percent));
        }

        let rel = target_idx - rec_idx;
        let set_req = DisplayConfigSourceDpiScaleSet {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DISPLAYCONFIG_DEVICE_INFO_SET_DPI_SCALE),
                size: size_of::<DisplayConfigSourceDpiScaleSet>() as u32,
                adapterId: ccd.adapter_id,
                id: ccd.source_id,
            },
            scale_rel: rel,
        };
        let rc = DisplayConfigSetDeviceInfo(&set_req.header);
        if rc != 0 {
            return Err(format!("设置缩放失败 (code {})", rc));
        }
    }

    Ok(())
}
