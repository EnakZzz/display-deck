use crate::models::TouchCapability;
use crate::platform::windows::display::utf16_cstr;
use std::collections::HashMap;
use windows::Win32::UI::Controls::{
    POINTER_DEVICE_INFO, POINTER_DEVICE_TYPE_EXTERNAL_PEN,
    POINTER_DEVICE_TYPE_INTEGRATED_PEN, POINTER_DEVICE_TYPE_TOUCH,
};
use windows::Win32::UI::Input::Pointer::GetPointerDevices;

pub fn get_touch_capabilities() -> HashMap<isize, TouchCapability> {
    let mut map: HashMap<isize, TouchCapability> = HashMap::new();
    unsafe {
        let mut count: u32 = 0;
        if GetPointerDevices(&mut count, None).is_err() || count == 0 {
            return map;
        }
        let mut devices = vec![POINTER_DEVICE_INFO::default(); count as usize];
        if GetPointerDevices(&mut count, Some(devices.as_mut_ptr())).is_err() {
            return map;
        }

        for dev in devices.iter().take(count as usize) {
            let hmon = dev.monitor.0 as isize;
            if hmon == 0 {
                continue;
            }
            let entry = map.entry(hmon).or_default();
            let name = utf16_cstr(&dev.productString);

            match dev.pointerDeviceType {
                POINTER_DEVICE_TYPE_TOUCH => {
                    entry.supported = true;
                    entry.max_contacts = entry.max_contacts.max(dev.maxActiveContacts as u32);
                    if !name.is_empty() && !entry.device_names.contains(&name) {
                        entry.device_names.push(name);
                    }
                }
                POINTER_DEVICE_TYPE_INTEGRATED_PEN | POINTER_DEVICE_TYPE_EXTERNAL_PEN => {
                    entry.pen_supported = true;
                    if !name.is_empty() && !entry.device_names.contains(&name) {
                        entry.device_names.push(name);
                    }
                }
                _ => {}
            }
        }
    }
    map
}
