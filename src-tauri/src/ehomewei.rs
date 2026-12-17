//! EHOMEWEI Q3 Pro 私有 OSD 通道（Windows HID，0xEE 读 / 0xEF 写）。
//!
//! 规格来源：EHomeWei-Desktop-Kit/docs/OSD-PROTOCOL.md（固件升级后真机验证）。
//! 设备：VID_056A&PID_8191（兼容 27C6:8191 / 1A2C:2D23），HID usagePage=0xFF00, usage=1，
//! Output Report ID 0x02 64 字节；Input Report ID 0x01 64 字节。
//!
//! 关键约定：
//! - 读整页 `02 EE <page> FF`，只接受 `[1]==0xEE && [2]==page && [3]==0xFF`；
//! - 写菜单项 `02 EF <page> <itemIndex> <value>`，item 是 item index，不是响应字节偏移；
//! - 所有写前先发亮度解锁 `02 0F 01`，写后回读确认（HDR/比例切换可能让 USB 短暂重连）。

use crate::models::{EhomeweiOsdState, EhomeweiStatus};

pub fn query_status() -> EhomeweiStatus {
    #[cfg(target_os = "windows")]
    {
        win::query_status()
    }
    #[cfg(not(target_os = "windows"))]
    {
        EhomeweiStatus {
            platform_supported: false,
            connected: false,
            error: Some("EHOMEWEI 私有 HID 控制目前仅在 Windows 上实现".to_string()),
            ..Default::default()
        }
    }
}

pub fn set_item(page: u8, item: u8, value: u8, confirmed: bool) -> Result<EhomeweiStatus, String> {
    #[cfg(target_os = "windows")]
    {
        win::set_item(page, item, value, confirmed)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (page, item, value, confirmed);
        Err("EHOMEWEI 私有 HID 控制目前仅在 Windows 上实现".to_string())
    }
}

// 协议常量：写菜单项的 item index（来自 menuItemIndexPropertyDict）
pub const PAGE_MAIN: u8 = 1;
pub const PAGE_COLOR: u8 = 2;
pub const PAGE_HDR: u8 = 3;
pub const PAGE_ASPECT: u8 = 4;

pub const ITEM_ROTATION180: u8 = 1;
pub const ITEM_SIGHT: u8 = 2;
pub const ITEM_DCR: u8 = 3;
pub const ITEM_RESET: u8 = 4;
pub const ITEM_PORT: u8 = 5;
pub const ITEM_AUTO_PORT: u8 = 6;
pub const ITEM_MUTE: u8 = 7;
pub const ITEM_DISPLAY_MODE: u8 = 8;
pub const ITEM_VOLUME: u8 = 9;
pub const ITEM_BRIGHTNESS: u8 = 0x0A;
pub const ITEM_CONTRAST: u8 = 0x0B;

pub const ITEM_COLOR_MODE: u8 = 1;
pub const ITEM_HUE: u8 = 2;
pub const ITEM_SATURATION: u8 = 3;

pub const ITEM_HDR_LANGUAGE: u8 = 1;
pub const ITEM_HDR_SWITCH: u8 = 2;
pub const ITEM_MUSIC: u8 = 3;
pub const ITEM_EYESHIELD: u8 = 4;
pub const ITEM_TEXT: u8 = 5;

pub const ITEM_ASPECT_LANGUAGE: u8 = 1;
pub const ITEM_ASPECT_RATIO: u8 = 2;
pub const ITEM_FREESYNC: u8 = 3;

/// 是否属于需要二次确认的破坏性/改变显示输出的操作。
pub fn is_dangerous_item(page: u8, item: u8) -> bool {
    page == PAGE_MAIN && matches!(item, ITEM_RESET | ITEM_PORT | ITEM_AUTO_PORT)
}

#[cfg(target_os = "windows")]
mod win {
    use super::*;
    use parking_lot::Mutex;
    use std::mem::size_of;
    use std::ptr;
    use std::sync::OnceLock;
    use std::thread;
    use std::time::Duration;
    use windows::core::PCWSTR;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS,
    };
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::Threading::{
        CreateEventW, ResetEvent, WaitForSingleObject,
    };

    const REPORT_LEN: usize = 64;
    const RID_IN: u8 = 0x01;
    const RID_OUT: u8 = 0x02;
    const CMD_INFO: u8 = 0x04;
    const CMD_BRIGHTNESS_UNLOCK: u8 = 0x0F;
    const CMD_READ: u8 = 0xEE;
    const CMD_WRITE: u8 = 0xEF;
    const PAGE_MARKER_FULL: u8 = 0xFF;

    const WHITELIST: &[(u16, u16)] = &[
        (0x056A, 0x8191),
        (0x27C6, 0x8191),
        (0x1A2C, 0x2D23),
    ];

    static STATE: OnceLock<Mutex<WinState>> = OnceLock::new();

    #[derive(Default)]
    struct WinState {
        channel: Option<Channel>,
        last_status: Option<EhomeweiStatus>,
    }

    fn state() -> &'static Mutex<WinState> {
        STATE.get_or_init(|| Mutex::new(WinState::default()))
    }

    struct Channel {
        write_handle: HANDLE,
        read_handle: HANDLE,
        read_event: HANDLE,
    }

    unsafe impl Send for Channel {}

    impl Drop for Channel {
        fn drop(&mut self) {
            unsafe {
                if !self.read_handle.is_invalid() {
                    let _ = CloseHandle(self.read_handle);
                }
                if !self.write_handle.is_invalid() {
                    let _ = CloseHandle(self.write_handle);
                }
                if !self.read_event.is_invalid() {
                    let _ = CloseHandle(self.read_event);
                }
            }
        }
    }

    impl Channel {
        fn open_first() -> Result<Self, String> {
            let paths = enumerate_vendor_paths();
            if paths.is_empty() {
                return Err(
                    "未检测到 EHOMEWEI 私有接口（VID_056A&PID_8191 / usagePage=0xFF00, usage=1）。\
请确认显示器已通过 USB 数据线连接（仅接 HDMI 只能出画面，无法控制）。"
                        .to_string(),
                );
            }
            let mut last_err = String::new();
            for path in paths {
                match Self::open(&path) {
                    Ok(ch) => return Ok(ch),
                    Err(e) => last_err = e,
                }
            }
            Err(format!("找到 EHOMEWEI HID 接口但打开失败：{}", last_err))
        }

        fn open(path: &str) -> Result<Self, String> {
            let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
            unsafe {
                let write_handle = CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                )
                .map_err(|e| format!("CreateFileW(write) 失败: {}", e))?;

                let read_handle = CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    GENERIC_READ.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    None,
                )
                .map_err(|e| {
                    let _ = CloseHandle(write_handle);
                    format!("CreateFileW(read) 失败: {}", e)
                })?;

                let read_event = CreateEventW(None, true, false, None).map_err(|e| {
                    let _ = CloseHandle(read_handle);
                    let _ = CloseHandle(write_handle);
                    format!("CreateEventW 失败: {}", e)
                })?;

                Ok(Self {
                    write_handle,
                    read_handle,
                    read_event,
                })
            }
        }

        fn send(&self, opcode: u8, payload: &[u8]) -> Result<(), String> {
            let mut frame = [0u8; REPORT_LEN];
            frame[0] = RID_OUT;
            frame[1] = opcode;
            let n = payload.len().min(REPORT_LEN - 2);
            frame[2..2 + n].copy_from_slice(&payload[..n]);
            unsafe {
                let mut written: u32 = 0;
                WriteFile(
                    self.write_handle,
                    Some(&frame),
                    Some(&mut written),
                    None,
                )
                .map_err(|e| format!("HID WriteFile 失败: {}", e))?;
                if written as usize != REPORT_LEN {
                    return Err(format!(
                        "HID 写入长度异常: {} / {}",
                        written, REPORT_LEN
                    ));
                }
            }
            Ok(())
        }

        fn read(&self, timeout_ms: u32) -> Option<Vec<u8>> {
            unsafe {
                let mut ol = OVERLAPPED::default();
                ol.hEvent = self.read_event;
                let _ = ResetEvent(self.read_event);
                let mut buf = [0u8; REPORT_LEN];
                let res = ReadFile(self.read_handle, Some(&mut buf), None, Some(&mut ol));
                let pending = match &res {
                    Ok(()) => false,
                    Err(e) => {
                        let code = e.code().0 as u32 & 0xFFFF;
                        code == ERROR_IO_PENDING.0
                    }
                };
                if !pending && res.is_err() {
                    return None;
                }
                if pending {
                    let wait = WaitForSingleObject(self.read_event, timeout_ms);
                    if wait != WAIT_OBJECT_0 {
                        let _ = CancelIoEx(self.read_handle, Some(&ol));
                        let mut n: u32 = 0;
                        let _ = GetOverlappedResult(self.read_handle, &ol, &mut n, true);
                        return None;
                    }
                }
                let mut n: u32 = 0;
                if GetOverlappedResult(self.read_handle, &ol, &mut n, false).is_err() {
                    return None;
                }
                let n = (n as usize).min(REPORT_LEN);
                if n > 0 && buf[0] == RID_IN {
                    Some(buf[..n].to_vec())
                } else {
                    None
                }
            }
        }

        fn request(
            &self,
            opcode: u8,
            payload: &[u8],
            expect_opcode: u8,
            timeout_ms: u32,
            attempts: usize,
        ) -> Result<Vec<u8>, String> {
            for _ in 0..attempts {
                self.send(opcode, payload)?;
                let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms as u64);
                while std::time::Instant::now() < deadline {
                    let remain = deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .as_millis()
                        .min(300) as u32;
                    if let Some(frame) = self.read(remain.max(1)) {
                        if frame.len() > 1 && frame[1] == expect_opcode {
                            return Ok(frame);
                        }
                    }
                }
            }
            Err(format!("等待 opcode 0x{:02X} 回包超时", expect_opcode))
        }

        fn get_info(&self) -> Result<Vec<u8>, String> {
            self.request(CMD_INFO, &[], CMD_INFO, 1500, 2)
        }

        fn read_page(&self, page: u8, timeout_ms: u32, attempts: usize) -> Option<Vec<u8>> {
            for _ in 0..attempts {
                if self.send(CMD_READ, &[page, PAGE_MARKER_FULL]).is_err() {
                    return None;
                }
                let deadline =
                    std::time::Instant::now() + Duration::from_millis(timeout_ms as u64);
                while std::time::Instant::now() < deadline {
                    let remain = deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .as_millis()
                        .min(250) as u32;
                    if let Some(frame) = self.read(remain.max(1)) {
                        if frame.len() >= 4
                            && frame[1] == CMD_READ
                            && frame[2] == page
                            && frame[3] == PAGE_MARKER_FULL
                        {
                            return Some(frame);
                        }
                    }
                }
            }
            None
        }

        fn unlock_brightness(&self) -> Result<(), String> {
            self.send(CMD_BRIGHTNESS_UNLOCK, &[0x01])?;
            thread::sleep(Duration::from_millis(120));
            Ok(())
        }
    }

    fn enumerate_vendor_paths() -> Vec<String> {
        let mut paths = Vec::new();
        unsafe {
            let guid = HidD_GetHidGuid();
            let Ok(set) = SetupDiGetClassDevsW(
                Some(&guid),
                PCWSTR::null(),
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            ) else {
                return paths;
            };

            let mut index: u32 = 0;
            loop {
                let mut did = SP_DEVICE_INTERFACE_DATA {
                    cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInterfaces(set, None, &guid, index, &mut did).is_err() {
                    break;
                }
                index += 1;

                let mut needed: u32 = 0;
                let _ = SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &did,
                    None,
                    0,
                    Some(&mut needed),
                    None,
                );
                if needed == 0 {
                    continue;
                }
                let mut buf = vec![0u8; needed as usize];
                let cb_size: u32 = if size_of::<usize>() == 8 { 8 } else { 6 };
                ptr::write_unaligned(buf.as_mut_ptr() as *mut u32, cb_size);
                if SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &did,
                    Some(buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W),
                    needed,
                    Some(&mut needed),
                    None,
                )
                .is_err()
                {
                    continue;
                }
                let path = read_utf16_path(&buf[4..]);
                if path.is_empty() {
                    continue;
                }

                let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
                // 仅查询 HID 属性与 Caps，使用 desired_access=0 避免干扰其他外设或触发独占拒绝
                let Ok(h) = CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                ) else {
                    continue;
                };

                let is_match = (|| -> bool {
                    let mut attr = HIDD_ATTRIBUTES {
                        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                        ..Default::default()
                    };
                    if !HidD_GetAttributes(h, &mut attr).as_bool() {
                        return false;
                    }
                    if !WHITELIST
                        .iter()
                        .any(|&(vid, pid)| vid == attr.VendorID && pid == attr.ProductID)
                    {
                        return false;
                    }
                    let mut preparsed = windows::Win32::Devices::HumanInterfaceDevice::PHIDP_PREPARSED_DATA::default();
                    if !HidD_GetPreparsedData(h, &mut preparsed).as_bool() {
                        return false;
                    }
                    let mut caps = HIDP_CAPS::default();
                    let ok = HidP_GetCaps(preparsed, &mut caps).0 == 0x0011_0000; // HIDP_STATUS_SUCCESS
                    let _ = HidD_FreePreparsedData(preparsed);
                    ok && caps.UsagePage == 0xFF00 && caps.Usage == 1
                })();
                let _ = CloseHandle(h);
                if is_match {
                    paths.push(path);
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
        paths
    }

    fn read_utf16_path(bytes: &[u8]) -> String {
        let mut u16s = Vec::new();
        let mut i = 0;
        while i + 1 < bytes.len() {
            let v = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            if v == 0 {
                break;
            }
            u16s.push(v);
            i += 2;
        }
        String::from_utf16_lossy(&u16s)
    }

    fn parse_state(p1: &[u8], p2: &[u8], p3: &[u8], p4: &[u8]) -> EhomeweiOsdState {
        let b = |page: &[u8], off: usize| -> u8 { page.get(off).copied().unwrap_or(0) };
        EhomeweiOsdState {
            rotation180: b(p1, 4),
            sight: b(p1, 5),
            dcr: b(p1, 6),
            reset: b(p1, 7),
            port: b(p1, 8),
            auto_port: b(p1, 9),
            mute: b(p1, 0x0A),
            display_mode: b(p1, 0x0B),
            volume: b(p1, 0x0C),
            brightness: b(p1, 0x0D),
            contrast: b(p1, 0x0E),
            red: b(p2, 4),
            green: b(p2, 5),
            blue: b(p2, 6),
            color_mode: b(p2, 7),
            hue: b(p2, 8),
            saturation: b(p2, 9),
            language: b(p3, 4),
            hdr_switch: b(p3, 5),
            hdr_status: b(p3, 6),
            music: b(p3, 7),
            eyeshield: b(p3, 8),
            text: b(p3, 9),
            aspect_ratio: b(p4, 5),
            free_sync: b(p4, 6),
        }
    }

    fn read_full_status(ch: &Channel) -> Result<EhomeweiStatus, String> {
        let info = ch.get_info()?;
        if info.len() < 10 || &info[2..10] != b"EHOMEWEI" {
            return Err("0x04 回包不是 EHOMEWEI 设备".to_string());
        }
        let magic = String::from_utf8_lossy(&info[2..10]).to_string();
        let model = {
            let end = info[16..]
                .iter()
                .position(|&c| c == 0)
                .map(|p| p + 16)
                .unwrap_or(info.len());
            let s = String::from_utf8_lossy(&info[16..end]).trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        };
        let device_type = if info.len() > 15 {
            Some(vec![info[14], info[15]])
        } else {
            None
        };

        let p1 = ch.read_page(1, 1200, 3);
        let p2 = ch.read_page(2, 1200, 2);
        let p3 = ch.read_page(3, 1200, 2);
        let p4 = ch.read_page(4, 1200, 2);

        let Some(ref page1) = p1 else {
            return Err("读取主菜单页 (page 1) 超时；设备可能正在重连，请稍后刷新".to_string());
        };
        let empty: Vec<u8> = Vec::new();
        let state = parse_state(
            page1,
            p2.as_ref().unwrap_or(&empty),
            p3.as_ref().unwrap_or(&empty),
            p4.as_ref().unwrap_or(&empty),
        );
        let partial = p2.is_none() || p3.is_none() || p4.is_none();
        Ok(EhomeweiStatus {
            platform_supported: true,
            connected: true,
            magic: Some(magic),
            model,
            device_type,
            error: if partial {
                Some("部分菜单页读取超时，已显示读取成功的部分".to_string())
            } else {
                None
            },
            state: Some(state),
        })
    }

    pub fn query_status() -> EhomeweiStatus {
        let mut guard = state().lock();
        let needs_open = guard.channel.is_none();
        if needs_open {
            match Channel::open_first() {
                Ok(ch) => guard.channel = Some(ch),
                Err(e) => {
                    return EhomeweiStatus {
                        platform_supported: true,
                        connected: false,
                        error: Some(e),
                        ..Default::default()
                    };
                }
            }
        }
        let result = {
            let ch = guard.channel.as_ref().unwrap();
            read_full_status(ch)
        };
        match result {
            Ok(st) => {
                guard.last_status = Some(st.clone());
                st
            }
            Err(e) => {
                // 可能刚拔插：下次调用重新枚举
                guard.channel = None;
                EhomeweiStatus {
                    platform_supported: true,
                    connected: false,
                    error: Some(e),
                    ..Default::default()
                }
            }
        }
    }

    fn response_offset(page: u8, item: u8) -> Option<usize> {
        match (page, item) {
            (1, 1) => Some(4),
            (1, 2) => Some(5),
            (1, 3) => Some(6),
            (1, 4) => Some(7),
            (1, 5) => Some(8),
            (1, 6 | 0x0C) => Some(9),
            (1, 7) => Some(0x0A),
            (1, 8) => Some(0x0B),
            (1, 9) => Some(0x0C),
            (1, 0x0A) => Some(0x0D),
            (1, 0x0B) => Some(0x0E),
            (2, 1) => Some(7),
            (2, 2) => Some(8),
            (2, 3) => Some(9),
            (3, 1) => Some(4),
            (3, 2) => Some(5),
            (3, 3) => Some(7),
            (3, 4) => Some(8),
            (3, 5) => Some(9),
            (4, 1) => Some(4),
            (4, 2) => Some(5),
            (4, 3) => Some(6),
            _ => None,
        }
    }

    fn validate_item(page: u8, item: u8) -> Result<(), String> {
        if response_offset(page, item).is_none() {
            return Err(format!(
                "未验证的写项目 (page {}, item 0x{:02X})；为避免误写已拒绝",
                page, item
            ));
        }
        Ok(())
    }

    fn ensure_open(guard: &mut WinState, wait_ms: u64) -> Result<(), String> {
        let deadline = std::time::Instant::now() + Duration::from_millis(wait_ms);
        loop {
            if guard.channel.is_some() {
                return Ok(());
            }
            match Channel::open_first() {
                Ok(ch) => {
                    guard.channel = Some(ch);
                    return Ok(());
                }
                Err(e) => {
                    if std::time::Instant::now() >= deadline {
                        return Err(e);
                    }
                    thread::sleep(Duration::from_millis(300));
                }
            }
        }
    }

    fn set_optimistic_field(st: &mut EhomeweiOsdState, page: u8, item: u8, value: u8) {
        match (page, item) {
            (1, 1) => st.rotation180 = value,
            (1, 2) => st.sight = value,
            (1, 3) => st.dcr = value,
            (1, 4) => st.reset = value,
            (1, 5) => st.port = value,
            (1, 6 | 0x0C) => st.auto_port = value,
            (1, 7) => st.mute = value,
            (1, 8) => st.display_mode = value,
            (1, 9) => st.volume = value,
            (1, 0x0A) => st.brightness = value,
            (1, 0x0B) => st.contrast = value,
            (2, 1) => st.color_mode = value,
            (2, 2) => st.hue = value,
            (2, 3) => st.saturation = value,
            (3, 1) => st.language = value,
            (3, 2) => st.hdr_switch = value,
            (3, 3) => st.music = value,
            (3, 4) => st.eyeshield = value,
            (3, 5) => st.text = value,
            (4, 1) => st.language = value,
            (4, 2) => st.aspect_ratio = value,
            (4, 3) => st.free_sync = value,
            _ => {}
        }
    }

    pub fn set_item(
        page: u8,
        item: u8,
        value: u8,
        confirmed: bool,
    ) -> Result<EhomeweiStatus, String> {
        validate_item(page, item)?;
        if is_dangerous_item(page, item) && !confirmed {
            return Err("该操作会复位显示器或切换输入端口，需要二次确认".to_string());
        }

        // 会改变 HDMI/面板状态、可能触发面板重启的项目：
        // 这类命令发送成功一次后绝不再重发，只等待重连并读取状态。
        let critical = matches!(
            (page, item),
            (1, 1) | (1, 4) | (1, 5) | (1, 6) | (3, 2) | (4, 2)
        );
        let is_brightness = page == 1 && item == 0x0A;

        let mut guard = state().lock();
        let had_cached_handle = guard.channel.is_some();
        ensure_open(&mut guard, 1500)?;

        let try_send = |ch: &Channel| -> Result<(), String> {
            // 只有写亮度需要先发 0x0F 01 解锁；其他项目不额外发送，避免多余报文干扰面板
            if is_brightness {
                ch.unlock_brightness()?;
            }
            ch.send(CMD_WRITE, &[page, item, value])
        };

        let mut send_res = try_send(guard.channel.as_ref().unwrap());
        // 若复用的旧句柄已失效（如显示器休眠唤醒或 USB 重连过），且为非关键项，重开一次句柄再发
        if send_res.is_err() && had_cached_handle && !critical {
            guard.channel = None;
            if ensure_open(&mut guard, 1500).is_ok() {
                send_res = try_send(guard.channel.as_ref().unwrap());
            }
        }
        if let Err(e) = send_res {
            guard.channel = None;
            return Err(format!(
                "写入命令发送失败 (0xEF {:02X} {:02X} {:02X})：{}。未自动重发，请稍后刷新确认",
                page, item, value, e
            ));
        }

        if !critical {
            // 普通滑条/开关项：发送成功后立即返回乐观状态，不再连续回读或重开 HID，
            // 避免对面板造成额外轮询压力。
            std::thread::sleep(Duration::from_millis(80));
            let mut st = guard.last_status.clone().unwrap_or_else(|| EhomeweiStatus {
                platform_supported: true,
                connected: true,
                magic: Some("EHOMEWEI".into()),
                model: None,
                device_type: None,
                error: None,
                state: Some(EhomeweiOsdState::default()),
            });
            st.connected = true;
            st.error = None;
            if let Some(ref mut osd) = st.state {
                set_optimistic_field(osd, page, item, value);
            }
            guard.last_status = Some(st.clone());
            return Ok(st);
        }

        // 关键项：只发一次，之后仅等待重连并读取状态，绝不重发写命令。
        let deadline = std::time::Instant::now() + Duration::from_millis(10_000);
        let mut last_err = String::new();
        std::thread::sleep(Duration::from_millis(500));
        while std::time::Instant::now() < deadline {
            if ensure_open(&mut guard, 800).is_err() {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            let res = guard.channel.as_ref().map(|ch| read_full_status(ch));
            match res {
                Some(Ok(st)) => {
                    guard.last_status = Some(st.clone());
                    return Ok(st);
                }
                Some(Err(e)) => {
                    last_err = e;
                }
                None => {}
            }
            guard.channel = None;
            std::thread::sleep(Duration::from_millis(400));
        }
        Err(if last_err.is_empty() {
            "命令已发送，设备尚未恢复响应；请稍后刷新状态确认".to_string()
        } else {
            last_err
        })
    }
}
