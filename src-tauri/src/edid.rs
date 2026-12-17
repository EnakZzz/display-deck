use crate::models::{ColorGamutInfo, LinkBandwidthInfo};

#[derive(Debug, Clone, Default)]
pub struct ParsedEdid {
    pub manufacturer_code: String,
    pub manufacturer_name: String,
    pub product_code: String,
    pub monitor_name: Option<String>,
    pub serial_number: Option<String>,
    pub manufacture_week: Option<u8>,
    pub manufacture_year: Option<u16>,
    pub width_mm: Option<u32>,
    pub height_mm: Option<u32>,
    pub gamut: Option<ColorGamutInfo>,
    pub cea_basic_audio: bool,
    pub bits_per_channel_hint: Option<u32>,
    pub has_hdmi_vsdb: bool,
    pub has_hf_vsdb: bool,
    pub hdmi_max_tmds_mhz: Option<u32>,
    pub hdmi_max_frl_rate: Option<u8>,
}

/// Standard CIE 1931 xy primaries for common RGB color spaces.
pub const SRGB_PRIMARIES: [[f64; 2]; 3] = [[0.6400, 0.3300], [0.3000, 0.6000], [0.1500, 0.0600]];
pub const DCI_P3_PRIMARIES: [[f64; 2]; 3] = [[0.6800, 0.3200], [0.2650, 0.6900], [0.1500, 0.0600]];
pub const ADOBE_RGB_PRIMARIES: [[f64; 2]; 3] =
    [[0.6400, 0.3300], [0.2100, 0.7100], [0.1500, 0.0600]];
pub const REC2020_PRIMARIES: [[f64; 2]; 3] =
    [[0.7080, 0.2920], [0.1700, 0.7970], [0.1310, 0.0460]];

pub fn parse_edid(raw: &[u8]) -> Option<ParsedEdid> {
    if raw.len() < 128 {
        return None;
    }
    // Check EDID header signature: 00 FF FF FF FF FF FF 00
    if raw[0..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return None;
    }

    let mut out = ParsedEdid::default();

    // Bytes 8-9: 3-letter PNP manufacturer ID (big-endian 5-bit compressed ASCII)
    let mfg_word = u16::from_be_bytes([raw[8], raw[9]]);
    let c1 = (((mfg_word >> 10) & 0x1F) as u8).saturating_add(b'A' - 1) as char;
    let c2 = (((mfg_word >> 5) & 0x1F) as u8).saturating_add(b'A' - 1) as char;
    let c3 = ((mfg_word & 0x1F) as u8).saturating_add(b'A' - 1) as char;
    out.manufacturer_code = format!("{}{}{}", c1, c2, c3);
    out.manufacturer_name = pnp_manufacturer_name(&out.manufacturer_code).to_string();

    // Bytes 10-11: Product code (little-endian)
    let prod = u16::from_le_bytes([raw[10], raw[11]]);
    out.product_code = format!("{:04X}", prod);

    // Bytes 12-15: Numeric serial (fallback if no ASCII serial descriptor)
    let numeric_serial = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]);
    if numeric_serial != 0 {
        out.serial_number = Some(numeric_serial.to_string());
    }

    // Bytes 16-17: Manufacture week & year
    let week = raw[16];
    let year_offset = raw[17];
    if week > 0 && week <= 54 {
        out.manufacture_week = Some(week);
    }
    if year_offset > 0 {
        out.manufacture_year = Some(1990 + year_offset as u16);
    }

    // Byte 20: Video input definition (EDID 1.4 digital bit depth)
    if (raw[20] & 0x80) != 0 && raw[18] == 1 && raw[19] >= 4 {
        let depth_code = (raw[20] >> 4) & 0x07;
        out.bits_per_channel_hint = match depth_code {
            1 => Some(6),
            2 => Some(8),
            3 => Some(10),
            4 => Some(12),
            5 => Some(14),
            6 => Some(16),
            _ => None,
        };
    }

    // Bytes 21-22: Basic display physical size in cm
    if raw[21] > 0 && raw[22] > 0 {
        out.width_mm = Some(raw[21] as u32 * 10);
        out.height_mm = Some(raw[22] as u32 * 10);
    }

    // Bytes 25-34: CIE 1931 10-bit chromaticity coordinates
    let rx = (((raw[27] as u16) << 2) | ((raw[25] as u16 >> 6) & 0x03)) as f64 / 1024.0;
    let ry = (((raw[28] as u16) << 2) | ((raw[25] as u16 >> 4) & 0x03)) as f64 / 1024.0;
    let gx = (((raw[29] as u16) << 2) | ((raw[25] as u16 >> 2) & 0x03)) as f64 / 1024.0;
    let gy = (((raw[30] as u16) << 2) | (raw[25] as u16 & 0x03)) as f64 / 1024.0;
    let bx = (((raw[31] as u16) << 2) | ((raw[26] as u16 >> 6) & 0x03)) as f64 / 1024.0;
    let by = (((raw[32] as u16) << 2) | ((raw[26] as u16 >> 4) & 0x03)) as f64 / 1024.0;
    let wx = (((raw[33] as u16) << 2) | ((raw[26] as u16 >> 2) & 0x03)) as f64 / 1024.0;
    let wy = (((raw[34] as u16) << 2) | (raw[26] as u16 & 0x03)) as f64 / 1024.0;

    if is_valid_gamut([rx, ry], [gx, gy], [bx, by]) {
        out.gamut = Some(compute_gamut_info(
            [rx, ry],
            [gx, gy],
            [bx, by],
            [wx, wy],
            "EDID",
        ));
    }

    // Bytes 54..126: Four 18-byte descriptor blocks
    let mut got_precise_mm = false;
    for block_idx in 0..4 {
        let offset = 54 + block_idx * 18;
        let blk = &raw[offset..offset + 18];
        if blk[0] == 0 && blk[1] == 0 {
            // Display descriptor
            match blk[3] {
                0xFC => {
                    let s = parse_edid_string(&blk[5..18]);
                    if !s.is_empty() {
                        out.monitor_name = Some(s);
                    }
                }
                0xFF => {
                    let s = parse_edid_string(&blk[5..18]);
                    if !s.is_empty() {
                        out.serial_number = Some(s);
                    }
                }
                _ => {}
            }
        } else if !got_precise_mm {
            // Detailed Timing Descriptor: bytes 12..14 give exact image size in mm!
            let h_mm = (blk[12] as u32) | (((blk[14] as u32 >> 4) & 0x0F) << 8);
            let v_mm = (blk[13] as u32) | ((blk[14] as u32 & 0x0F) << 8);
            // Sanity check: between 50mm and 3000mm and reasonably consistent with cm values if present
            if (50..=3000).contains(&h_mm) && (50..=3000).contains(&v_mm) {
                let consistent = match (out.width_mm, out.height_mm) {
                    (Some(cw), Some(ch)) => {
                        (h_mm as i32 - cw as i32).abs() <= 30
                            && (v_mm as i32 - ch as i32).abs() <= 30
                    }
                    _ => true,
                };
                if consistent {
                    out.width_mm = Some(h_mm);
                    out.height_mm = Some(v_mm);
                    got_precise_mm = true;
                }
            }
        }
    }

    // Parse 128-byte Extension Blocks (CEA-861 audio flag & descriptors)
    let ext_count = raw[126] as usize;
    for ext_idx in 0..ext_count {
        let start = 128 + ext_idx * 128;
        if raw.len() < start + 128 {
            break;
        }
        let ext = &raw[start..start + 128];
        if ext[0] == 0x02 {
            // CEA-861 / CTA-861 Extension Block
            // Byte 3 bit 6 (0x40) indicates Basic Audio support
            if (ext[3] & 0x40) != 0 {
                out.cea_basic_audio = true;
            }
            // Also scan CEA Data Block Collection (bytes 4..dtd_start) for Audio Data Block (tag 1)
            let dtd_start = (ext[2] as usize).min(127);
            if dtd_start > 4 {
                let mut pos = 4;
                while pos < dtd_start {
                    let header = ext[pos];
                    let tag = (header >> 5) & 0x07;
                    let len = (header & 0x1F) as usize;
                    let data_end = (pos + 1 + len).min(dtd_start);
                    let payload = &ext[pos + 1..data_end];
                    if tag == 1 && len >= 3 {
                        out.cea_basic_audio = true;
                    } else if tag == 3 && payload.len() >= 3 {
                        // Vendor-Specific Data Block (OUI in little-endian)
                        let oui = [payload[0], payload[1], payload[2]];
                        if oui == [0x03, 0x0C, 0x00] {
                            // HDMI 1.4 Licensing LLC VSDB
                            out.has_hdmi_vsdb = true;
                            if payload.len() >= 7 && payload[6] > 0 {
                                let mhz = payload[6] as u32 * 5;
                                out.hdmi_max_tmds_mhz = Some(
                                    out.hdmi_max_tmds_mhz.map_or(mhz, |prev| prev.max(mhz)),
                                );
                            }
                        } else if oui == [0xD8, 0x5D, 0xC4] {
                            // HDMI 2.0 / 2.1 Forum VSDB (HF-VSDB)
                            out.has_hf_vsdb = true;
                            if payload.len() >= 5 && payload[4] > 0 {
                                let mhz = payload[4] as u32 * 5;
                                out.hdmi_max_tmds_mhz = Some(
                                    out.hdmi_max_tmds_mhz.map_or(mhz, |prev| prev.max(mhz)),
                                );
                            }
                            if payload.len() >= 7 {
                                let frl = (payload[6] >> 4) & 0x0F;
                                if frl > 0 {
                                    out.hdmi_max_frl_rate = Some(
                                        out.hdmi_max_frl_rate.map_or(frl, |prev| prev.max(frl)),
                                    );
                                }
                            }
                        }
                    }
                    pos += 1 + len;
                }
            }
        }
    }

    Some(out)
}

fn parse_edid_string(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &b in bytes {
        if b == 0x0A || b == 0x00 {
            break;
        }
        if (0x20..=0x7E).contains(&b) {
            s.push(b as char);
        }
    }
    s.trim().to_string()
}

fn is_valid_gamut(r: [f64; 2], g: [f64; 2], b: [f64; 2]) -> bool {
    let pts = [r, g, b];
    for p in pts {
        if p[0] <= 0.01 || p[0] >= 0.99 || p[1] <= 0.01 || p[1] >= 0.99 {
            return false;
        }
    }
    polygon_area(&pts) > 0.02
}

pub fn compute_gamut_info(
    red: [f64; 2],
    green: [f64; 2],
    blue: [f64; 2],
    white: [f64; 2],
    source: &str,
) -> ColorGamutInfo {
    let disp = [red, green, blue];
    let disp_area = polygon_area(&disp);
    let srgb_area = polygon_area(&SRGB_PRIMARIES);

    let srgb_cov = triangle_coverage(&disp, &SRGB_PRIMARIES);
    let p3_cov = triangle_coverage(&disp, &DCI_P3_PRIMARIES);
    let adobe_cov = triangle_coverage(&disp, &ADOBE_RGB_PRIMARIES);
    let rec2020_cov = triangle_coverage(&disp, &REC2020_PRIMARIES);
    let srgb_vol = if srgb_area > 0.0 {
        (disp_area / srgb_area * 100.0 * 10.0).round() / 10.0
    } else {
        0.0
    };

    ColorGamutInfo {
        srgb_coverage: (srgb_cov * 10.0).round() / 10.0,
        dci_p3_coverage: (p3_cov * 10.0).round() / 10.0,
        adobe_rgb_coverage: (adobe_cov * 10.0).round() / 10.0,
        rec2020_coverage: (rec2020_cov * 10.0).round() / 10.0,
        srgb_volume: srgb_vol,
        red_xy: [round4(red[0]), round4(red[1])],
        green_xy: [round4(green[0]), round4(green[1])],
        blue_xy: [round4(blue[0]), round4(blue[1])],
        white_xy: [round4(white[0]), round4(white[1])],
        source: source.to_string(),
    }
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

/// Computes what percentage (0..100) of `target` triangle is covered by `subject` triangle.
pub fn triangle_coverage(subject: &[[f64; 2]; 3], target: &[[f64; 2]; 3]) -> f64 {
    let target_area = polygon_area(target);
    if target_area <= 1e-12 {
        return 0.0;
    }
    let subj_ccw = ensure_ccw(subject);
    let clip_ccw = ensure_ccw(target);
    let clipped = clip_polygon_sutherland_hodgman(&subj_ccw, &clip_ccw);
    let inter_area = polygon_area(&clipped);
    ((inter_area / target_area) * 100.0).clamp(0.0, 100.0)
}

fn signed_area(poly: &[[f64; 2]]) -> f64 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn polygon_area(poly: &[[f64; 2]]) -> f64 {
    signed_area(poly).abs()
}

fn ensure_ccw(tri: &[[f64; 2]; 3]) -> Vec<[f64; 2]> {
    let mut v = tri.to_vec();
    if signed_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

/// Sutherland-Hodgman convex polygon clipping (both polygons CCW).
fn clip_polygon_sutherland_hodgman(subject: &[[f64; 2]], clip: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut output = subject.to_vec();
    for i in 0..clip.len() {
        if output.is_empty() {
            break;
        }
        let cp1 = clip[i];
        let cp2 = clip[(i + 1) % clip.len()];
        let input = output;
        output = Vec::new();
        let mut s = *input.last().unwrap();
        for &e in &input {
            let e_in = is_left(cp1, cp2, e);
            let s_in = is_left(cp1, cp2, s);
            if e_in {
                if !s_in {
                    if let Some(inter) = line_intersection(s, e, cp1, cp2) {
                        output.push(inter);
                    }
                }
                output.push(e);
            } else if s_in {
                if let Some(inter) = line_intersection(s, e, cp1, cp2) {
                    output.push(inter);
                }
            }
            s = e;
        }
    }
    output
}

fn is_left(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> bool {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= -1e-12
}

fn line_intersection(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> Option<[f64; 2]> {
    let a1 = b[1] - a[1];
    let b1 = a[0] - b[0];
    let c1 = a1 * a[0] + b1 * a[1];

    let a2 = d[1] - c[1];
    let b2 = c[0] - d[0];
    let c2 = a2 * c[0] + b2 * c[1];

    let det = a1 * b2 - a2 * b1;
    if det.abs() < 1e-12 {
        return None;
    }
    Some([(b2 * c1 - b1 * c2) / det, (a1 * c2 - a2 * c1) / det])
}

pub fn pnp_manufacturer_name(code: &str) -> &'static str {
    match code {
        "DEL" => "Dell",
        "APP" => "Apple",
        "ACR" => "Acer",
        "AOC" => "AOC",
        "AUS" | "ACI" => "ASUS",
        "BNQ" => "BenQ",
        "GSM" | "LGD" => "LG",
        "SAM" | "SEC" => "Samsung",
        "HPN" | "HWP" => "HP",
        "LEN" => "Lenovo",
        "MSI" => "MSI",
        "PHL" => "Philips",
        "SNY" => "Sony",
        "VSC" => "ViewSonic",
        "NEC" => "NEC",
        "EIZ" | "ENC" => "EIZO",
        "GIG" | "GBT" => "Gigabyte",
        "RTK" => "Realtek",
        "HKC" => "HKC",
        "KTC" => "KTC",
        "XMI" => "Xiaomi",
        "BOE" => "BOE",
        "AUO" => "AU Optronics",
        "CMN" | "CMO" => "Innolux",
        "SHP" => "Sharp",
        "IVM" => "iiyama",
        "MEI" => "Panasonic",
        "TSB" => "Toshiba",
        "HUAWEI" | "HWE" | "HWV" => "Huawei",
        "INL" => "Innolux",
        "SDC" => "Samsung Display",
        "CSO" => "CSOT",
        "TCL" => "TCL",
        "HIS" => "Hisense",
        "WAC" => "Wacom",
        "HUI" => "Huion",
        "XPP" => "XP-Pen",
        "RZR" => "Razer",
        "COR" => "Corsair",
        "EVG" => "EVGA",
        "MJI" => "Mojing",
        _ => "Unknown",
    }
}

/// Estimate video link interface version (e.g. HDMI 2.0 / DisplayPort 1.2+) and bandwidth utilization.
pub fn estimate_link_bandwidth(
    connection_type: &str,
    edid: Option<&ParsedEdid>,
    physical_width: u32,
    physical_height: u32,
    refresh_rate_hz: f64,
    bits_per_channel: Option<u32>,
    color_encoding: Option<&str>,
) -> Option<LinkBandwidthInfo> {
    if physical_width == 0 || physical_height == 0 || refresh_rate_hz <= 1.0 {
        return None;
    }

    let bpc = bits_per_channel.unwrap_or(8).clamp(6, 16) as f64;
    let enc = color_encoding.unwrap_or("RGB");
    let bpp = match enc {
        "YCbCr420" => bpc * 1.5,
        "YCbCr422" => bpc * 2.0,
        _ => bpc * 3.0, // RGB / YCbCr444
    };

    // Standard CVT-R2 / CTA blanking overhead (~7%)
    let payload_gbps =
        (physical_width as f64) * (physical_height as f64) * refresh_rate_hz * 1.07 * bpp / 1e9;

    let conn_low = connection_type.to_ascii_lowercase();
    let (interface_version, max_gbps, required_gbps) = if conn_low.contains("hdmi") {
        let frl = edid.and_then(|e| e.hdmi_max_frl_rate).unwrap_or(0);
        if frl > 0 {
            let max_g = match frl {
                1 => 9.0,
                2 => 18.0,
                3 => 24.0,
                4 => 32.0,
                5 => 40.0,
                _ => 48.0,
            };
            let line_g = payload_gbps * (18.0 / 16.0);
            (format!("HDMI 2.1 ({:.0}G)", max_g), max_g, line_g)
        } else {
            let line_g = payload_gbps * 1.25; // TMDS 8b/10b
            let has_hf = edid.map(|e| e.has_hf_vsdb).unwrap_or(false);
            let has_14 = edid.map(|e| e.has_hdmi_vsdb).unwrap_or(false);
            let max_tmds_mhz = edid.and_then(|e| e.hdmi_max_tmds_mhz);

            if has_hf || max_tmds_mhz.map(|m| m > 340).unwrap_or(false) {
                let mhz = max_tmds_mhz.unwrap_or(600).max(340);
                let max_g = (mhz as f64) * 3.0 * 10.0 / 1000.0; // 600 MHz -> 18.0 Gbps
                ("HDMI 2.0".to_string(), max_g, line_g)
            } else if has_14 {
                let mhz = max_tmds_mhz.unwrap_or(340);
                let max_g = (mhz as f64) * 3.0 * 10.0 / 1000.0; // 340 MHz -> 10.2 Gbps
                ("HDMI 1.4".to_string(), max_g, line_g)
            } else if line_g > 18.0 {
                ("HDMI 2.1".to_string(), 48.0, payload_gbps * (18.0 / 16.0))
            } else if line_g > 10.2 {
                ("HDMI 2.0".to_string(), 18.0, line_g)
            } else {
                ("HDMI 1.4".to_string(), 10.2, line_g)
            }
        }
    } else if conn_low.contains("displayport") || conn_low.contains("edp") {
        let line_g = payload_gbps * 1.25; // DP 8b/10b (HBR/HBR2/HBR3)
        let prefix = if conn_low.contains("edp") { "eDP" } else { "DisplayPort" };
        if line_g > 32.4 {
            (format!("{} 2.0+", prefix), 80.0, payload_gbps * (132.0 / 128.0))
        } else if line_g > 21.6 {
            (format!("{} 1.4", prefix), 32.4, line_g)
        } else {
            (format!("{} 1.2+", prefix), 21.6, line_g)
        }
    } else if conn_low.contains("dvi") {
        let line_g = payload_gbps * 1.25;
        if line_g > 4.95 {
            ("DVI Dual-Link".to_string(), 9.9, line_g)
        } else {
            ("DVI Single-Link".to_string(), 4.95, line_g)
        }
    } else {
        return None;
    };

    let utilization = ((required_gbps / max_gbps) * 100.0 * 10.0).round() / 10.0;
    let required_round = (required_gbps * 100.0).round() / 100.0;
    let max_round = (max_gbps * 10.0).round() / 10.0;
    let near_limit = utilization >= 85.0;

    let note = if near_limit {
        format!(
            "当前信号约 {:.2} / {:.1} Gbps（{:.0}%），已逼近 {} 规格上限，易触发偶发闪屏；建议在显卡控制面板改为 YCbCr 4:2:2、降低刷新率或换用更高规格短线（接口版本由 EDID 估算，不含无源线材 E-Marker 检测）",
            required_round, max_round, utilization, interface_version
        )
    } else {
        format!(
            "当前信号约 {:.2} / {:.1} Gbps（{:.0}%），{} 带宽裕量充足（接口版本由 EDID 与当前信号估算；若实际线材规格低于接口上限仍可能闪屏）",
            required_round, max_round, utilization, interface_version
        )
    };

    Some(LinkBandwidthInfo {
        interface_version,
        max_gbps: max_round,
        required_gbps: required_round,
        utilization_percent: utilization,
        near_limit,
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_srgb_and_dcip3_coverage_math() {
        let srgb = compute_gamut_info(
            SRGB_PRIMARIES[0],
            SRGB_PRIMARIES[1],
            SRGB_PRIMARIES[2],
            [0.3127, 0.3290],
            "test",
        );
        assert!((srgb.srgb_coverage - 100.0).abs() < 0.1);
        assert!(srgb.dci_p3_coverage > 72.0 && srgb.dci_p3_coverage < 76.0);

        let p3 = compute_gamut_info(
            DCI_P3_PRIMARIES[0],
            DCI_P3_PRIMARIES[1],
            DCI_P3_PRIMARIES[2],
            [0.3127, 0.3290],
            "test",
        );
        assert!((p3.dci_p3_coverage - 100.0).abs() < 0.1);
        assert!(p3.srgb_coverage > 99.5);
        assert!(p3.srgb_volume > 125.0);
    }

    #[test]
    fn test_hdmi_bandwidth_and_near_limit() {
        let mut edid = ParsedEdid::default();
        edid.has_hdmi_vsdb = true;
        edid.has_hf_vsdb = true;
        edid.hdmi_max_tmds_mhz = Some(600); // HDMI 2.0 18 Gbps

        let rgb = estimate_link_bandwidth("HDMI", Some(&edid), 3840, 2400, 60.0, Some(8), Some("RGB"))
            .unwrap();
        assert_eq!(rgb.interface_version, "HDMI 2.0");
        assert!((rgb.max_gbps - 18.0).abs() < 0.01);
        assert!(rgb.near_limit);
        assert!(rgb.utilization_percent > 95.0);

        let yuv422 =
            estimate_link_bandwidth("HDMI", Some(&edid), 3840, 2400, 60.0, Some(8), Some("YCbCr422"))
                .unwrap();
        assert!(!yuv422.near_limit);
        assert!(yuv422.utilization_percent < 70.0);
    }

    #[test]
    fn test_parse_minimal_edid() {
        let mut raw = vec![0u8; 256];
        raw[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
        // DEL: D=4, E=5, L=12 => (4<<10)|(5<<5)|12 = 0x10AC
        raw[8] = 0x10;
        raw[9] = 0xAC;
        raw[10] = 0xD0;
        raw[11] = 0x42;
        raw[16] = 20;
        raw[17] = 34; // 2024
        raw[18] = 1;
        raw[19] = 4;
        raw[20] = 0xA5; // digital 8-bit
        raw[21] = 60; // 600mm
        raw[22] = 34; // 340mm
        // sRGB chromaticity roughly encoded
        raw[27] = 164; // ~0.64
        raw[28] = 84; // ~0.33
        raw[29] = 77; // ~0.30
        raw[30] = 154; // ~0.60
        raw[31] = 38; // ~0.15
        raw[32] = 15; // ~0.06
        raw[33] = 80;
        raw[34] = 84;
        // Monitor name descriptor at block 1 (offset 72)
        raw[72..77].copy_from_slice(&[0x00, 0x00, 0x00, 0xFC, 0x00]);
        raw[77..87].copy_from_slice(b"DELL U2723");
        raw[87] = 0x0A;
        // Extension block count = 1, CEA-861 basic audio
        raw[126] = 1;
        raw[128] = 0x02;
        raw[130] = 4;
        raw[131] = 0x40;

        let parsed = parse_edid(&raw).expect("valid EDID");
        assert_eq!(parsed.manufacturer_code, "DEL");
        assert_eq!(parsed.manufacturer_name, "Dell");
        assert_eq!(parsed.product_code, "42D0");
        assert_eq!(parsed.monitor_name.as_deref(), Some("DELL U2723"));
        assert_eq!(parsed.manufacture_year, Some(2024));
        assert_eq!(parsed.width_mm, Some(600));
        assert_eq!(parsed.height_mm, Some(340));
        assert!(parsed.cea_basic_audio);
        let gamut = parsed.gamut.expect("gamut parsed");
        assert!(gamut.srgb_coverage > 95.0);
    }
}
