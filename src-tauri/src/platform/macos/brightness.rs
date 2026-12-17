use crate::models::BrightnessCapability;
use crate::platform::macos::display::parse_display_id;
use core_graphics::display::{CGDirectDisplayID, CGDisplayIsBuiltin};
use std::ffi::CString;

type DisplayServicesGetBrightnessFn =
    unsafe extern "C" fn(display: u32, brightness: *mut f32) -> i32;
type DisplayServicesSetBrightnessFn = unsafe extern "C" fn(display: u32, brightness: f32) -> i32;

fn load_display_services() -> Option<(
    DisplayServicesGetBrightnessFn,
    DisplayServicesSetBrightnessFn,
)> {
    unsafe {
        let path = CString::new(
            "/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices",
        )
        .ok()?;
        let handle = libc::dlopen(path.as_ptr(), libc::RTLD_LAZY);
        if handle.is_null() {
            return None;
        }
        let get_sym = CString::new("DisplayServicesGetBrightness").ok()?;
        let set_sym = CString::new("DisplayServicesSetBrightness").ok()?;
        let get_ptr = libc::dlsym(handle, get_sym.as_ptr());
        let set_ptr = libc::dlsym(handle, set_sym.as_ptr());
        if get_ptr.is_null() || set_ptr.is_null() {
            return None;
        }
        Some((
            std::mem::transmute(get_ptr),
            std::mem::transmute(set_ptr),
        ))
    }
}

pub fn query_brightness(disp_id: CGDirectDisplayID, is_builtin: bool) -> BrightnessCapability {
    if let Some((get_fn, _)) = load_display_services() {
        let mut val: f32 = 0.0;
        let rc = unsafe { get_fn(disp_id, &mut val) };
        if rc == 0 {
            let pct = (val * 100.0).round().clamp(0.0, 100.0) as u32;
            return BrightnessCapability {
                supported: true,
                method: if is_builtin {
                    "DisplayServices (Internal)".into()
                } else {
                    "DisplayServices (Apple External)".into()
                },
                current: Some(pct),
                min: 0,
                max: 100,
                contrast_supported: false,
                contrast_current: None,
            };
        }
    }

    // Fallback check for external DDC/CI via m1ddc/ddcctl if installed
    if !is_builtin {
        if let Some(pct) = query_cli_ddc_brightness() {
            return BrightnessCapability {
                supported: true,
                method: "DDC/CI".into(),
                current: Some(pct),
                min: 0,
                max: 100,
                contrast_supported: false,
                contrast_current: None,
            };
        }
    }

    BrightnessCapability {
        supported: false,
        method: "DDC/CI Unavailable".into(),
        current: None,
        min: 0,
        max: 100,
        contrast_supported: false,
        contrast_current: None,
    }
}

pub fn set_brightness(display_id: &str, value: u32) -> Result<(), String> {
    let disp_id = parse_display_id(display_id)
        .ok_or_else(|| format!("Invalid macOS display ID: {}", display_id))?;
    let clamped = value.min(100);

    if let Some((_, set_fn)) = load_display_services() {
        let rc = unsafe { set_fn(disp_id, clamped as f32 / 100.0) };
        if rc == 0 {
            return Ok(());
        }
    }

    let is_builtin = unsafe { CGDisplayIsBuiltin(disp_id) != 0 };
    if !is_builtin && set_cli_ddc_brightness(clamped).is_ok() {
        return Ok(());
    }

    Err("Brightness control unavailable for this display on macOS".into())
}

pub fn set_contrast(_display_id: &str, _value: u32) -> Result<(), String> {
    Err("Contrast DDC/CI control requires Apple Silicon IOAVService / m1ddc".into())
}

fn query_cli_ddc_brightness() -> Option<u32> {
    let out = std::process::Command::new("m1ddc")
        .args(["get", "luminance"])
        .output()
        .ok()?;
    if out.status.success() {
        String::from_utf8_lossy(&out.stdout).trim().parse::<u32>().ok()
    } else {
        None
    }
}

fn set_cli_ddc_brightness(value: u32) -> Result<(), String> {
    let out = std::process::Command::new("m1ddc")
        .args(["set", "luminance", &value.to_string()])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err("m1ddc failed".into())
    }
}
