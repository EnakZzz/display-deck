use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_ContainerId, PKEY_Device_FriendlyName,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE,
    DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED, DEVICE_STATE_UNPLUGGED,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantToBSTR, PropVariantToGUID};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};

#[derive(Debug, Clone)]
pub struct AudioEndpointInfo {
    pub id: String,
    pub friendly_name: String,
    pub container_id: Option<String>,
    pub is_active: bool,
    pub is_default: bool,
    pub volume_percent: Option<u32>,
    pub muted: Option<bool>,
}

pub fn enumerate_audio_endpoints() -> Vec<AudioEndpointInfo> {
    let mut results = Vec::new();
    unsafe {
        let com_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = com_init.is_ok();

        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()
                .and_then(|d| get_device_id(&d));

            if let Ok(collection) = enumerator.EnumAudioEndpoints(
                eRender,
                DEVICE_STATE(
                    DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0 | DEVICE_STATE_UNPLUGGED.0,
                ),
            ) {
                let count = collection.GetCount().unwrap_or(0);
                for i in 0..count {
                    if let Ok(device) = collection.Item(i) {
                        if let Some(info) = read_endpoint_info(&device, default_id.as_deref()) {
                            results.push(info);
                        }
                    }
                }
            }
        }

        if should_uninit {
            CoUninitialize();
        }
    }
    results
}

pub fn set_audio_volume(
    endpoint_id: &str,
    volume_percent: u32,
    muted: Option<bool>,
) -> Result<(), String> {
    unsafe {
        let com_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = com_init.is_ok();

        let res = (|| -> Result<(), String> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator failed: {}", e))?;
            let id_w: Vec<u16> = endpoint_id.encode_utf16().chain(Some(0)).collect();
            let device = enumerator
                .GetDevice(PCWSTR(id_w.as_ptr()))
                .map_err(|e| format!("Audio endpoint not found: {}", e))?;
            let vol: IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("Activate IAudioEndpointVolume failed: {}", e))?;

            let scalar = (volume_percent.min(100) as f32) / 100.0;
            vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null())
                .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {}", e))?;

            if let Some(m) = muted {
                vol.SetMute(m, std::ptr::null())
                    .map_err(|e| format!("SetMute failed: {}", e))?;
            }
            Ok(())
        })();

        if should_uninit {
            CoUninitialize();
        }
        res
    }
}

unsafe fn get_device_id(device: &IMMDevice) -> Option<String> {
    let pw = device.GetId().ok()?;
    let s = pw.to_string().ok();
    CoTaskMemFree(Some(pw.0 as *const _));
    s
}

unsafe fn read_endpoint_info(
    device: &IMMDevice,
    default_id: Option<&str>,
) -> Option<AudioEndpointInfo> {
    let id = get_device_id(device)?;
    let state = device.GetState().ok()?;
    let is_active = state == DEVICE_STATE_ACTIVE;
    let is_default = default_id.map(|d| d == id).unwrap_or(false);

    let store = device.OpenPropertyStore(STGM_READ).ok()?;

    let mut friendly_name = String::new();
    if let Ok(pv) = store.GetValue(&PKEY_Device_FriendlyName) {
        if let Ok(bstr) = PropVariantToBSTR(&pv) {
            friendly_name = bstr.to_string();
        }
    }

    let mut container_id = None;
    if let Ok(pv) = store.GetValue(&PKEY_Device_ContainerId) {
        if let Ok(g) = PropVariantToGUID(&pv) {
            let g: GUID = g;
            container_id = Some(format!(
                "{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
                g.data1,
                g.data2,
                g.data3,
                g.data4[0],
                g.data4[1],
                g.data4[2],
                g.data4[3],
                g.data4[4],
                g.data4[5],
                g.data4[6],
                g.data4[7],
            ));
        }
    }

    let (volume_percent, muted) = if is_active {
        if let Ok(vol) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
            let v = vol
                .GetMasterVolumeLevelScalar()
                .ok()
                .map(|s| (s * 100.0).round().clamp(0.0, 100.0) as u32);
            let m = vol.GetMute().ok().map(|b| b.as_bool());
            (v, m)
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    Some(AudioEndpointInfo {
        id,
        friendly_name,
        container_id,
        is_active,
        is_default,
        volume_percent,
        muted,
    })
}
