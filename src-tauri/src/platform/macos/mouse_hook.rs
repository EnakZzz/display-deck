use crate::barrier::{BarrierEngine, MoveDecision};
use crate::models::UnlockModifier;
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoopAddSource, CFRunLoopGetCurrent, CFRunLoopRun};
use core_graphics::geometry::CGPoint;
use std::ffi::c_void;
use std::sync::{Arc, OnceLock};
use std::thread;

type CGEventRef = *mut c_void;
type CGEventTapProxy = *mut c_void;
type CFMachPortRef = *mut c_void;
type CFRunLoopSourceRef = *mut c_void;

const K_CG_SESSION_EVENT_TAP: u32 = 1;
const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
const K_CG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;

const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
const K_CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
const K_CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7;
const K_CG_EVENT_OTHER_MOUSE_DRAGGED: u32 = 27;
const K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFFFFFE;

const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 0x00020000;
const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 0x00040000;
const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 0x00080000;
const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x00100000;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef,
        user_info: *mut c_void,
    ) -> CFMachPortRef;
    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CGWarpMouseCursorPosition(new_cursor_position: CGPoint) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: bool) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: CFMachPortRef,
        order: isize,
    ) -> CFRunLoopSourceRef;
}

static BARRIER_ENGINE: OnceLock<Arc<BarrierEngine>> = OnceLock::new();
static TAP_STARTED: OnceLock<()> = OnceLock::new();

pub fn is_accessibility_granted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

pub fn start_mouse_barrier(engine: Arc<BarrierEngine>) -> Result<(), String> {
    let _ = BARRIER_ENGINE.set(engine);
    if TAP_STARTED.set(()).is_err() {
        return Ok(());
    }

    thread::Builder::new()
        .name("displaydeck-cg-event-tap".into())
        .spawn(move || unsafe {
            let mask: u64 = (1 << K_CG_EVENT_MOUSE_MOVED)
                | (1 << K_CG_EVENT_LEFT_MOUSE_DRAGGED)
                | (1 << K_CG_EVENT_RIGHT_MOUSE_DRAGGED)
                | (1 << K_CG_EVENT_OTHER_MOUSE_DRAGGED);

            let tap = CGEventTapCreate(
                K_CG_SESSION_EVENT_TAP,
                K_CG_HEAD_INSERT_EVENT_TAP,
                K_CG_EVENT_TAP_OPTION_DEFAULT,
                mask,
                event_tap_callback,
                std::ptr::null_mut(),
            );
            if tap.is_null() {
                return;
            }
            let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
            if source.is_null() {
                return;
            }
            let rl = CFRunLoopGetCurrent();
            CFRunLoopAddSource(rl, source as *mut _, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            CFRunLoopRun();
        })
        .map_err(|e| format!("Failed to spawn CGEventTap thread: {}", e))?;

    Ok(())
}

pub fn warp_cursor(x: i32, y: i32) -> Result<(), String> {
    if let Some(engine) = BARRIER_ENGINE.get() {
        engine.set_cursor_anchor(x, y);
    }
    unsafe {
        let _ = CGAssociateMouseAndMouseCursorPosition(true);
        let rc = CGWarpMouseCursorPosition(CGPoint::new(x as f64, y as f64));
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("CGWarpMouseCursorPosition failed: {}", rc))
        }
    }
}

fn is_unlock_held(flags: u64, modifier: UnlockModifier) -> bool {
    match modifier {
        UnlockModifier::Ctrl => (flags & K_CG_EVENT_FLAG_MASK_CONTROL) != 0,
        UnlockModifier::Alt => (flags & K_CG_EVENT_FLAG_MASK_ALTERNATE) != 0,
        UnlockModifier::Shift => (flags & K_CG_EVENT_FLAG_MASK_SHIFT) != 0,
        UnlockModifier::Meta => (flags & K_CG_EVENT_FLAG_MASK_COMMAND) != 0,
        UnlockModifier::CtrlShift => {
            (flags & K_CG_EVENT_FLAG_MASK_CONTROL) != 0
                && (flags & K_CG_EVENT_FLAG_MASK_SHIFT) != 0
        }
        UnlockModifier::AltShift => {
            (flags & K_CG_EVENT_FLAG_MASK_ALTERNATE) != 0
                && (flags & K_CG_EVENT_FLAG_MASK_SHIFT) != 0
        }
    }
}

extern "C" fn event_tap_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    _user_info: *mut c_void,
) -> CGEventRef {
    if event_type == K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT {
        return event;
    }
    if let Some(engine) = BARRIER_ENGINE.get() {
        unsafe {
            let loc = CGEventGetLocation(event);
            let flags = CGEventGetFlags(event);
            let unlock = is_unlock_held(flags, engine.unlock_modifier());
            match engine.evaluate_move(loc.x.round() as i32, loc.y.round() as i32, unlock) {
                MoveDecision::Allow => event,
                MoveDecision::Clamp(cx, cy) => {
                    let _ = CGWarpMouseCursorPosition(CGPoint::new(cx as f64, cy as f64));
                    std::ptr::null_mut()
                }
            }
        }
    } else {
        event
    }
}
