use core_foundation::base::TCFType;
use core_foundation::string::{CFString, CFStringRef};
use std::ffi::c_void;
use std::mem::size_of;

#[repr(C)]
struct AudioObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

const K_AUDIO_OBJECT_SYSTEM_OBJECT: u32 = 1;
const K_AUDIO_HARDWARE_PROPERTY_DEVICES: u32 = u32::from_be_bytes(*b"dev#");
const K_AUDIO_HARDWARE_PROPERTY_DEFAULT_OUTPUT_DEVICE: u32 = u32::from_be_bytes(*b"dOut");
const K_AUDIO_OBJECT_PROPERTY_NAME: u32 = u32::from_be_bytes(*b"lnam");
const K_AUDIO_DEVICE_PROPERTY_TRANSPORT_TYPE: u32 = u32::from_be_bytes(*b"tran");
const K_AUDIO_DEVICE_PROPERTY_STREAMS: u32 = u32::from_be_bytes(*b"stm#");
const K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR: u32 = u32::from_be_bytes(*b"volm");
const K_AUDIO_DEVICE_PROPERTY_MUTE: u32 = u32::from_be_bytes(*b"mute");

const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: u32 = u32::from_be_bytes(*b"glob");
const K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT: u32 = u32::from_be_bytes(*b"outp");
const K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: u32 = 0;

const TRANSPORT_BUILTIN: u32 = u32::from_be_bytes(*b"bltn");
const TRANSPORT_HDMI: u32 = u32::from_be_bytes(*b"hdmi");
const TRANSPORT_DISPLAYPORT: u32 = u32::from_be_bytes(*b"dprt");
const TRANSPORT_THUNDERBOLT: u32 = u32::from_be_bytes(*b"thun");

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(
        object_id: u32,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        out_data_size: *mut u32,
    ) -> i32;

    fn AudioObjectGetPropertyData(
        object_id: u32,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        io_data_size: *mut u32,
        out_data: *mut c_void,
    ) -> i32;

    fn AudioObjectSetPropertyData(
        object_id: u32,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: u32,
        data: *const c_void,
    ) -> i32;
}

#[derive(Debug, Clone)]
pub struct AudioEndpointInfo {
    pub id: u32,
    pub name: String,
    pub is_builtin: bool,
    pub is_display_transport: bool,
    pub is_default: bool,
    pub volume_percent: Option<u32>,
    pub muted: Option<bool>,
}

pub fn enumerate_audio_endpoints() -> Vec<AudioEndpointInfo> {
    let mut results = Vec::new();
    unsafe {
        let mut default_id: u32 = 0;
        let mut sz = size_of::<u32>() as u32;
        let def_addr = AudioObjectPropertyAddress {
            selector: K_AUDIO_HARDWARE_PROPERTY_DEFAULT_OUTPUT_DEVICE,
            scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        };
        let _ = AudioObjectGetPropertyData(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            &def_addr,
            0,
            std::ptr::null(),
            &mut sz,
            &mut default_id as *mut _ as *mut c_void,
        );

        let dev_addr = AudioObjectPropertyAddress {
            selector: K_AUDIO_HARDWARE_PROPERTY_DEVICES,
            scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        };
        let mut list_size: u32 = 0;
        if AudioObjectGetPropertyDataSize(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            &dev_addr,
            0,
            std::ptr::null(),
            &mut list_size,
        ) != 0
            || list_size == 0
        {
            return results;
        }
        let count = list_size as usize / size_of::<u32>();
        let mut devices = vec![0u32; count];
        if AudioObjectGetPropertyData(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            &dev_addr,
            0,
            std::ptr::null(),
            &mut list_size,
            devices.as_mut_ptr() as *mut c_void,
        ) != 0
        {
            return results;
        }

        for dev_id in devices {
            // Keep only output devices (has output streams)
            let stream_addr = AudioObjectPropertyAddress {
                selector: K_AUDIO_DEVICE_PROPERTY_STREAMS,
                scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let mut stream_sz: u32 = 0;
            if AudioObjectGetPropertyDataSize(dev_id, &stream_addr, 0, std::ptr::null(), &mut stream_sz)
                != 0
                || stream_sz == 0
            {
                continue;
            }

            let mut name_ref: CFStringRef = std::ptr::null();
            let mut name_sz = size_of::<CFStringRef>() as u32;
            let name_addr = AudioObjectPropertyAddress {
                selector: K_AUDIO_OBJECT_PROPERTY_NAME,
                scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let name = if AudioObjectGetPropertyData(
                dev_id,
                &name_addr,
                0,
                std::ptr::null(),
                &mut name_sz,
                &mut name_ref as *mut _ as *mut c_void,
            ) == 0
                && !name_ref.is_null()
            {
                CFString::wrap_under_create_rule(name_ref).to_string()
            } else {
                format!("Audio Device {}", dev_id)
            };

            let mut transport: u32 = 0;
            let mut tr_sz = size_of::<u32>() as u32;
            let tr_addr = AudioObjectPropertyAddress {
                selector: K_AUDIO_DEVICE_PROPERTY_TRANSPORT_TYPE,
                scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let _ = AudioObjectGetPropertyData(
                dev_id,
                &tr_addr,
                0,
                std::ptr::null(),
                &mut tr_sz,
                &mut transport as *mut _ as *mut c_void,
            );

            let mut vol: f32 = 0.0;
            let mut vol_sz = size_of::<f32>() as u32;
            let vol_addr = AudioObjectPropertyAddress {
                selector: K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR,
                scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let volume_percent = if AudioObjectGetPropertyData(
                dev_id,
                &vol_addr,
                0,
                std::ptr::null(),
                &mut vol_sz,
                &mut vol as *mut _ as *mut c_void,
            ) == 0
            {
                Some((vol * 100.0).round().clamp(0.0, 100.0) as u32)
            } else {
                None
            };

            let mut mute_val: u32 = 0;
            let mut mute_sz = size_of::<u32>() as u32;
            let mute_addr = AudioObjectPropertyAddress {
                selector: K_AUDIO_DEVICE_PROPERTY_MUTE,
                scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let muted = if AudioObjectGetPropertyData(
                dev_id,
                &mute_addr,
                0,
                std::ptr::null(),
                &mut mute_sz,
                &mut mute_val as *mut _ as *mut c_void,
            ) == 0
            {
                Some(mute_val != 0)
            } else {
                None
            };

            results.push(AudioEndpointInfo {
                id: dev_id,
                name,
                is_builtin: transport == TRANSPORT_BUILTIN,
                is_display_transport: matches!(
                    transport,
                    TRANSPORT_HDMI | TRANSPORT_DISPLAYPORT | TRANSPORT_THUNDERBOLT
                ),
                is_default: dev_id == default_id,
                volume_percent,
                muted,
            });
        }
    }
    results
}

pub fn set_audio_volume(
    endpoint_id: &str,
    volume: u32,
    muted: Option<bool>,
) -> Result<(), String> {
    let dev_id = endpoint_id
        .parse::<u32>()
        .map_err(|_| format!("Invalid CoreAudio device ID: {}", endpoint_id))?;

    unsafe {
        let scalar: f32 = (volume.min(100) as f32) / 100.0;
        let vol_addr = AudioObjectPropertyAddress {
            selector: K_AUDIO_DEVICE_PROPERTY_VOLUME_SCALAR,
            scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
            element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        };
        let rc = AudioObjectSetPropertyData(
            dev_id,
            &vol_addr,
            0,
            std::ptr::null(),
            size_of::<f32>() as u32,
            &scalar as *const _ as *const c_void,
        );
        if rc != 0 {
            return Err(format!("CoreAudio SetVolume failed (OSStatus {})", rc));
        }

        if let Some(m) = muted {
            let mv: u32 = if m { 1 } else { 0 };
            let mute_addr = AudioObjectPropertyAddress {
                selector: K_AUDIO_DEVICE_PROPERTY_MUTE,
                scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_OUTPUT,
                element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let _ = AudioObjectSetPropertyData(
                dev_id,
                &mute_addr,
                0,
                std::ptr::null(),
                size_of::<u32>() as u32,
                &mv as *const _ as *const c_void,
            );
        }
    }
    Ok(())
}
