use crate::models::{DdcExtras, VcpEnumOption};
use crate::platform::windows::display::find_hmonitor_for_display_id;
use std::collections::BTreeMap;
use windows::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, SetVCPFeature, PHYSICAL_MONITOR,
};
use windows::Win32::Graphics::Gdi::HMONITOR;

const ALLOWED_SET_CODES: &[u8] = &[0x60, 0x14, 0x87, 0x62, 0xCA, 0xD6];

pub fn query_ddc_extras(hmon_raw: isize) -> DdcExtras {
    let hmon = HMONITOR(hmon_raw as *mut core::ffi::c_void);
    unsafe {
        let mut count: u32 = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
            return DdcExtras::default();
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, &mut phys).is_err() {
            return DdcExtras::default();
        }
        let handle = phys[0].hPhysicalMonitor;
        let caps = read_caps_string(handle);
        let (model, vcp_map) = match caps.as_deref() {
            Some(c) => parse_vcp_caps(c),
            None => (None, BTreeMap::new()),
        };
        let read_u32 = |code: u8| read_vcp(handle, code).map(|(cur, _)| cur);

        let input_source_current = read_u32(0x60).map(|v| if v > 0xFF { v & 0xFF } else { v });
        let color_temp_current = if vcp_map.contains_key(&0x14) || read_u32(0x14).is_some() {
            read_u32(0x14).map(|v| if v > 0xFF { v & 0xFF } else { v })
        } else {
            None
        };
        let sharpness = if vcp_map.contains_key(&0x87) {
            read_vcp(handle, 0x87)
        } else {
            None
        };
        // 0x62 volume: some panels (EHOMEWEI Q3 Pro) implement it even when omitted from caps()
        let volume = read_vcp(handle, 0x62);
        let power_mode_current = if vcp_map.contains_key(&0xD6) {
            read_u32(0xD6)
        } else {
            None
        };

        let _ = DestroyPhysicalMonitors(&phys);

        if vcp_map.is_empty() && model.is_none() && input_source_current.is_none() {
            return DdcExtras::default();
        }

        DdcExtras {
            available: true,
            model,
            raw_caps: caps,
            input_source_options: build_options(0x60, vcp_map.get(&0x60)),
            input_source_current,
            color_temp_options: build_options(0x14, vcp_map.get(&0x14)),
            color_temp_current,
            sharpness_current: sharpness.map(|(c, _)| c),
            sharpness_max: sharpness.map(|(_, m)| m).unwrap_or(0),
            volume_current: volume.map(|(c, _)| c),
            volume_max: volume.map(|(_, m)| m).unwrap_or(100),
            power_mode_current,
            power_mode_options: build_options(0xD6, vcp_map.get(&0xD6)),
            osd_button_control: vcp_map.contains_key(&0xCA),
        }
    }
}

pub fn set_ddc_vcp(display_id: &str, code: u8, value: u32) -> Result<DdcExtras, String> {
    if !ALLOWED_SET_CODES.contains(&code) {
        return Err(format!("不支持的 DDC 控制码: 0x{:02X}", code));
    }
    let (hmon_raw, _) = find_hmonitor_for_display_id(display_id)
        .ok_or_else(|| format!("Display not found: {}", display_id))?;
    let hmon = HMONITOR(hmon_raw as *mut core::ffi::c_void);
    unsafe {
        let mut count: u32 = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count)
            .map_err(|e| format!("枚举物理显示器失败: {}", e))?;
        if count == 0 {
            return Err("未找到物理显示器句柄".into());
        }
        let mut phys = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, &mut phys)
            .map_err(|e| format!("获取物理显示器句柄失败: {}", e))?;
        let handle = phys[0].hPhysicalMonitor;

        let mut ok = false;
        let mut last_err = String::new();
        for attempt in 0..3 {
            let res = SetVCPFeature(handle, code, value);
            if res != 0 {
                ok = true;
                break;
            }
            last_err = "SetVCPFeature 返回失败".into();
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(55));
            }
        }
        let _ = DestroyPhysicalMonitors(&phys);
        if !ok {
            return Err(format!(
                "DDC/CI 写入失败 (0x{:02X}={}): {}；请确认显示器已启用 DDC/CI",
                code, value, last_err
            ));
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    Ok(query_ddc_extras(hmon_raw))
}

fn read_vcp(handle: windows::Win32::Foundation::HANDLE, code: u8) -> Option<(u32, u32)> {
    unsafe {
        let mut cur: u32 = 0;
        let mut max: u32 = 0;
        for attempt in 0..3 {
            let ok = GetVCPFeatureAndVCPFeatureReply(
                handle,
                code,
                None,
                &mut cur,
                Some(&mut max),
            );
            if ok != 0 {
                return Some((cur, max));
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(45));
            }
        }
        None
    }
}

fn read_caps_string(handle: windows::Win32::Foundation::HANDLE) -> Option<String> {
    unsafe {
        for attempt in 0..3 {
            let mut len: u32 = 0;
            if GetCapabilitiesStringLength(handle, &mut len) != 0 && len > 1 {
                let mut buf = vec![0u8; len as usize];
                if CapabilitiesRequestAndCapabilitiesReply(handle, &mut buf) != 0 {
                    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    return Some(String::from_utf8_lossy(&buf[..end]).to_string());
                }
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        None
    }
}

fn parse_hex_u8(s: &str) -> Option<u8> {
    u8::from_str_radix(s.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

/// Parse the MCCS capabilities string (`model(...)vcp(10 12 14(01 0B)...)`).
pub fn parse_vcp_caps(caps: &str) -> (Option<String>, BTreeMap<u8, Vec<u8>>) {
    let model = caps.find("model(").and_then(|idx| {
        let start = idx + 6;
        let end = caps[start..].find(')')? + start;
        Some(caps[start..end].trim().to_string())
    });

    let mut map: BTreeMap<u8, Vec<u8>> = BTreeMap::new();
    if let Some(idx) = caps.find("vcp(") {
        let bytes = caps.as_bytes();
        let start = idx + 4;
        let mut depth = 1usize;
        let mut i = start;
        let mut token_start = start;
        while i < bytes.len() && depth > 0 {
            match bytes[i] as char {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        insert_vcp_token(&caps[token_start..i], &mut map);
                        break;
                    }
                }
                ' ' | '\t' | '\r' | '\n' if depth == 1 => {
                    insert_vcp_token(&caps[token_start..i], &mut map);
                    token_start = i + 1;
                }
                _ => {}
            }
            i += 1;
        }
    }
    (model, map)
}

fn insert_vcp_token(token: &str, map: &mut BTreeMap<u8, Vec<u8>>) {
    let token = token.trim();
    if token.is_empty() {
        return;
    }
    if let Some(paren) = token.find('(') {
        let Some(code) = parse_hex_u8(&token[..paren]) else {
            return;
        };
        let inner = token[paren + 1..].trim_end_matches(')');
        let vals: Vec<u8> = inner
            .split_whitespace()
            .filter_map(parse_hex_u8)
            .collect();
        map.insert(code, vals);
    } else if let Some(code) = parse_hex_u8(token) {
        map.entry(code).or_default();
    }
}

fn build_options(code: u8, raw: Option<&Vec<u8>>) -> Vec<VcpEnumOption> {
    let Some(values) = raw else {
        return Vec::new();
    };
    values
        .iter()
        .map(|&v| VcpEnumOption {
            value: v as u32,
            label: vcp_option_label(code, v as u32),
        })
        .collect()
}

pub fn vcp_option_label(code: u8, value: u32) -> String {
    match code {
        0x60 => match value {
            0x01 => "0x01 · VGA".into(),
            0x03 => "0x03 · DVI-1".into(),
            0x04 => "0x04 · DVI-2".into(),
            0x0F => "0x0F · DisplayPort-1".into(),
            0x10 => "0x10 · DisplayPort-2".into(),
            0x11 => "0x11 · HDMI-1".into(),
            0x12 => "0x12 · HDMI-2".into(),
            v => format!("输入 0x{:02X}", v),
        },
        0x14 => match value {
            0x05 => "0x05 · 6500K".into(),
            0x06 => "0x06 · 5700K".into(),
            0x08 => "0x08 · 9300K".into(),
            0x09 => "0x09 · 10000K".into(),
            0x0B => "0x0B · sRGB".into(),
            0x0C => "0x0C · 预设 12".into(),
            v => format!("色温 0x{:02X}", v),
        },
        0xD6 => match value {
            0x01 => "0x01 · 开启".into(),
            0x04 => "0x04 · 待机/休眠".into(),
            0x05 => "0x05 · 关闭".into(),
            v => format!("电源 0x{:02X}", v),
        },
        0xCA => match value {
            0x01 => "0x01".into(),
            0x02 => "0x02".into(),
            v => format!("0x{:02X}", v),
        },
        _ => format!("0x{:02X}", value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_vcp_caps_ehomewei_and_dell() {
        let e = "(prot(monitor)type(LCD)model(RTK)cmds(01 02 03 07 0C E3 F3) vcp(02 04 05 06 08 0B 0C 10 12 14(01 02 04 05 06 08 0B) 16 18 1A 52 60(01 03 04 0F 10 11 12) 87 AC AE B2 B6 C6 C8 CA CC(01 02 03 04 06 0A 0D) D6(01 04 05) DF FD FF) mswhql(1) mccs_ver(2.2))";
        let (model, map) = parse_vcp_caps(e);
        assert_eq!(model.as_deref(), Some("RTK"));
        assert_eq!(map.get(&0x60).unwrap(), &vec![0x01, 0x03, 0x04, 0x0F, 0x10, 0x11, 0x12]);
        assert_eq!(map.get(&0x14).unwrap(), &vec![0x01, 0x02, 0x04, 0x05, 0x06, 0x08, 0x0B]);
        assert_eq!(map.get(&0xD6).unwrap(), &vec![0x01, 0x04, 0x05]);
        assert!(map.contains_key(&0xCA));

        let d = "model(U2724D)vcp(02 04 10 12 14(01 04 05 06 08 09 0B 0C) 60(0F 11 ) 87 62 C9 D6(01 04 05) DF)";
        let (m2, map2) = parse_vcp_caps(d);
        assert_eq!(m2.as_deref(), Some("U2724D"));
        assert_eq!(map2.get(&0x60).unwrap(), &vec![0x0F, 0x11]);
    }
}
