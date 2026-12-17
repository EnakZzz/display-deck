use crate::models::{GpuAdapterInfo, GpuPortInfo, HostHardwareInfo, UsbLinkIssue};
use crate::platform::windows::display::utf16_cstr;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_ADAPTER_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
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
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY, QDC_ALL_PATHS,
};

const PATH_FLAG_ACTIVE: u32 = 0x0000_0001;

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PsProbeOutput {
    motherboard: Option<String>,
    cpu: Option<String>,
    has_dp_alt_type_c: bool,
    gpus: Vec<PsGpu>,
    ehomewei_hid_present: bool,
    ehomewei_touch_present: bool,
    usb_issues: Vec<PsUsbIssue>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PsGpu {
    name: String,
    driver_version: Option<String>,
    pnp_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PsUsbIssue {
    name: String,
    instance_id: String,
    status: String,
}

#[derive(Debug, Clone)]
struct CcdAdapterPorts {
    adapter_path: String,
    ports: Vec<GpuPortInfo>,
}

pub fn get_host_hardware_info() -> HostHardwareInfo {
    let ccd_adapters = query_all_gpu_ports();
    let ps = run_ps_probe().unwrap_or_default();

    // Map CCD physical ports onto physical GPUs from WMI (skip virtual display adapters)
    let mut physical_ccd: Vec<CcdAdapterPorts> = ccd_adapters
        .into_iter()
        .filter(|a| {
            let p = a.adapter_path.to_ascii_uppercase();
            !p.contains("ROOT#DISPLAY")
                && !p.contains("IDD")
                && a.ports.iter().any(|pt| pt.connector_type != "Virtual")
        })
        .collect();

    // Sort physical adapters by number of active ports descending so main discrete GPU comes first
    physical_ccd.sort_by(|a, b| {
        let a_act = a.ports.iter().filter(|p| p.active).count();
        let b_act = b.ports.iter().filter(|p| p.active).count();
        b_act.cmp(&a_act).then_with(|| b.ports.len().cmp(&a.ports.len()))
    });

    let mut gpus: Vec<GpuAdapterInfo> = Vec::new();
    let mut used_ccd = vec![false; physical_ccd.len()];

    for g in ps.gpus {
        let pnp_up = g.pnp_id.clone().unwrap_or_default().to_ascii_uppercase();
        let name_low = g.name.to_ascii_lowercase();
        let is_virtual = pnp_up.starts_with("ROOT\\")
            || name_low.contains("virtual")
            || name_low.contains("idd")
            || name_low.contains("oray")
            || name_low.contains("mumu")
            || name_low.contains("gameviewer")
            || name_low.contains("parsec")
            || name_low.contains("spacedesk");

        if is_virtual {
            continue;
        }

        // Try matching by PCI VEN/DEV substring against adapter_path
        let mut matched_idx = None;
        if let Some(ven_dev) = extract_pci_ven_dev(&pnp_up) {
            for (i, ccd) in physical_ccd.iter().enumerate() {
                if !used_ccd[i] && ccd.adapter_path.to_ascii_uppercase().contains(&ven_dev) {
                    matched_idx = Some(i);
                    break;
                }
            }
        }
        // Fallback: take first unused physical CCD adapter
        if matched_idx.is_none() {
            for (i, _) in physical_ccd.iter().enumerate() {
                if !used_ccd[i] {
                    matched_idx = Some(i);
                    break;
                }
            }
        }

        let ports = if let Some(idx) = matched_idx {
            used_ccd[idx] = true;
            physical_ccd[idx].ports.clone()
        } else {
            Vec::new()
        };

        gpus.push(GpuAdapterInfo {
            name: g.name,
            driver_version: g.driver_version,
            is_virtual: false,
            ports,
        });
    }

    // If WMI returned no physical GPU, still expose CCD adapters directly
    if gpus.is_empty() {
        for ccd in physical_ccd {
            gpus.push(GpuAdapterInfo {
                name: "显示适配器".to_string(),
                driver_version: None,
                is_virtual: false,
                ports: ccd.ports,
            });
        }
    }

    let type_c_note = if ps.has_dp_alt_type_c {
        "检测到雷电 / USB4 / UCSI 控制器，支持 Type-C 视频输出（具体视主板物理口为准）".to_string()
    } else {
        "未检测到雷电 / USB4 / UCSI 控制器，主板 Type-C 口不支持视频一线通（便携屏需接显卡 DP/HDMI，或用单向 DP→Type-C 线）".to_string()
    };

    HostHardwareInfo {
        motherboard: ps.motherboard,
        cpu: ps.cpu,
        has_dp_alt_type_c: ps.has_dp_alt_type_c,
        type_c_note,
        gpus,
        ehomewei_hid_present: ps.ehomewei_hid_present,
        ehomewei_touch_present: ps.ehomewei_touch_present,
        usb_issues: ps
            .usb_issues
            .into_iter()
            .map(|u| UsbLinkIssue {
                name: u.name,
                instance_id: u.instance_id,
                status: u.status,
            })
            .collect(),
    }
}

fn extract_pci_ven_dev(pnp_up: &str) -> Option<String> {
    // e.g. PCI\VEN_10DE&DEV_2709&SUBSYS_... -> VEN_10DE&DEV_2709
    let ven_idx = pnp_up.find("VEN_")?;
    let rest = &pnp_up[ven_idx..];
    let parts: Vec<&str> = rest.split('&').collect();
    if parts.len() >= 2 && parts[1].starts_with("DEV_") {
        Some(format!("{}&{}", parts[0], parts[1]))
    } else {
        None
    }
}

fn query_all_gpu_ports() -> Vec<CcdAdapterPorts> {
    let mut adapter_paths: HashMap<(u32, i32), String> = HashMap::new();
    // (adapter_key) -> BTreeMap<target_id, GpuPortInfo>
    let mut port_map: HashMap<(u32, i32), BTreeMap<u32, GpuPortInfo>> = HashMap::new();

    unsafe {
        let mut path_count: u32 = 0;
        let mut mode_count: u32 = 0;
        if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut path_count, &mut mode_count).0 != 0 {
            return Vec::new();
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(
            QDC_ALL_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
        .0 != 0
        {
            return Vec::new();
        }

        for path in paths.iter().take(path_count as usize) {
            let adapter_id = path.targetInfo.adapterId;
            let key = (adapter_id.LowPart, adapter_id.HighPart);

            adapter_paths.entry(key).or_insert_with(|| {
                let mut an = DISPLAYCONFIG_ADAPTER_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
                        size: size_of::<DISPLAYCONFIG_ADAPTER_NAME>() as u32,
                        adapterId: adapter_id,
                        id: 0,
                    },
                    ..Default::default()
                };
                if DisplayConfigGetDeviceInfo(&mut an.header) == 0 {
                    utf16_cstr(&an.adapterDevicePath)
                } else {
                    String::new()
                }
            });

            let target_id = path.targetInfo.id;
            let is_active = (path.flags & PATH_FLAG_ACTIVE) != 0;

            let mut tgt = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: adapter_id,
                    id: target_id,
                },
                ..Default::default()
            };

            let (connector_type, friendly_name) = if DisplayConfigGetDeviceInfo(&mut tgt.header) == 0 {
                (
                    format_connector(tgt.outputTechnology),
                    utf16_cstr(&tgt.monitorFriendlyDeviceName),
                )
            } else {
                (format_connector(path.targetInfo.outputTechnology), String::new())
            };

            // Filter out Miracast/Virtual targets on physical adapters
            if connector_type == "Miracast" || connector_type == "Virtual" {
                continue;
            }

            let target_name = if !friendly_name.trim().is_empty() {
                Some(friendly_name)
            } else {
                None
            };

            let entry = port_map.entry(key).or_default();
            entry
                .entry(target_id)
                .and_modify(|existing| {
                    if is_active {
                        existing.active = true;
                        if target_name.is_some() {
                            existing.target_name = target_name.clone();
                        }
                    } else if existing.target_name.is_none() && target_name.is_some() {
                        existing.target_name = target_name.clone();
                    }
                })
                .or_insert(GpuPortInfo {
                    connector_type,
                    active: is_active,
                    target_name,
                });
        }
    }

    port_map
        .into_iter()
        .map(|(k, map)| {
            let mut ports: Vec<GpuPortInfo> = map.into_values().collect();
            // Modern NVIDIA/AMD drivers expose inactive DVI virtual targets for DP++/HDMI dual-mode ports.
            // Hide inactive DVI placeholders when the GPU already exposes DisplayPort/HDMI ports.
            let has_modern_port = ports
                .iter()
                .any(|p| p.connector_type == "DisplayPort" || p.connector_type == "HDMI" || p.connector_type == "eDP");
            if has_modern_port {
                ports.retain(|p| p.active || p.connector_type != "DVI");
            }
            // Sort: active first, then connector_type (DisplayPort, HDMI, ...)
            ports.sort_by(|a, b| {
                b.active
                    .cmp(&a.active)
                    .then_with(|| a.connector_type.cmp(&b.connector_type))
            });
            CcdAdapterPorts {
                adapter_path: adapter_paths.remove(&k).unwrap_or_default(),
                ports,
            }
        })
        .collect()
}

fn format_connector(tech: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> String {
    match tech {
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 => "VGA",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_SVIDEO => "S-Video",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPOSITE_VIDEO => "Composite",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPONENT_VIDEO => "Component",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI => "DVI",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI => "HDMI",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS => "LVDS",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL => "DisplayPort",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED => "eDP",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EXTERNAL => "UDI",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED => "UDI (Internal)",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL => "Internal",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED => "USB Display",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL => "Virtual",
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST => "Miracast",
        _ => "Digital",
    }
    .to_string()
}

fn run_ps_probe() -> Option<PsProbeOutput> {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$bb = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
$mb = if ($bb) { ("$($bb.Manufacturer) $($bb.Product)").Trim() } else { $null }
$cpuObj = Get-CimInstance Win32_Processor | Select-Object -First 1
$cpu = if ($cpuObj) { $cpuObj.Name.Trim() } else { $null }
$gpus = @(Get-CimInstance Win32_VideoController | ForEach-Object {
  @{ name = "$($_.Name)"; driverVersion = "$($_.DriverVersion)"; pnpId = "$($_.PNPDeviceID)" }
})
$pnp = @(Get-PnpDevice -PresentOnly)
$hasTypeC = ($pnp | Where-Object { $_.FriendlyName -match 'Thunderbolt|USB4|UCSI|VirtualLink' -or $_.Class -match 'USBConnector|USB4|Thunderbolt' }).Count -gt 0
$ehwHid = ($pnp | Where-Object { $_.Status -eq 'OK' -and $_.InstanceId -match 'VID_056A&PID_8191&MI_01|VID_27C6&PID_8191&MI_01|VID_1A2C&PID_2D23&MI_01' }).Count -gt 0
$ehwTouch = ($pnp | Where-Object { $_.Status -eq 'OK' -and $_.InstanceId -match 'VID_056A&PID_8191&MI_00|VID_27C6&PID_8191&MI_00' }).Count -gt 0
$usbIssues = @($pnp | Where-Object { $_.Class -eq 'USB' -and $_.Status -ne 'OK' } | ForEach-Object {
  @{ name = "$($_.FriendlyName)"; instanceId = "$($_.InstanceId)"; status = "$($_.Status)" }
})
@{
  motherboard = $mb
  cpu = $cpu
  hasDpAltTypeC = [bool]$hasTypeC
  gpus = $gpus
  ehomeweiHidPresent = [bool]$ehwHid
  ehomeweiTouchPresent = [bool]$ehwTouch
  usbIssues = $usbIssues
} | ConvertTo-Json -Depth 4 -Compress
"#;

    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x08000000)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str::<PsProbeOutput>(trimmed).ok()
}
