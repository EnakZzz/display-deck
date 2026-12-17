use crate::barrier::{BarrierEngine, MoveDecision};
use crate::models::UnlockModifier;
use std::sync::{Arc, OnceLock};
use std::thread;
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, SetCursorPos, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE,
};

const LLMHF_INJECTED: u32 = 0x00000001;

static BARRIER_ENGINE: OnceLock<Arc<BarrierEngine>> = OnceLock::new();
static HOOK_STARTED: OnceLock<()> = OnceLock::new();

pub fn start_mouse_barrier(engine: Arc<BarrierEngine>) -> Result<(), String> {
    let _ = BARRIER_ENGINE.set(engine.clone());

    if HOOK_STARTED.set(()).is_err() {
        return Ok(());
    }

    // Seed initial cursor position
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            engine.set_cursor_anchor(pt.x, pt.y);
        }
    }

    thread::Builder::new()
        .name("displaydeck-mouse-hook".to_string())
        .spawn(move || unsafe {
            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0);
            if let Ok(hhook) = hook {
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hhook);
            }
        })
        .map_err(|e| format!("Failed to spawn mouse hook thread: {}", e))?;

    Ok(())
}

pub fn warp_cursor(x: i32, y: i32) -> Result<(), String> {
    if let Some(engine) = BARRIER_ENGINE.get() {
        engine.set_cursor_anchor(x, y);
    }
    unsafe {
        SetCursorPos(x, y).map_err(|e| format!("SetCursorPos failed: {}", e))?;
    }
    Ok(())
}

unsafe fn is_key_down(vk: u16) -> bool {
    (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0
}

unsafe fn is_unlock_modifier_held(modifier: UnlockModifier) -> bool {
    match modifier {
        UnlockModifier::Ctrl => is_key_down(VK_CONTROL.0),
        UnlockModifier::Alt => is_key_down(VK_MENU.0),
        UnlockModifier::Shift => is_key_down(VK_SHIFT.0),
        UnlockModifier::Meta => is_key_down(VK_LWIN.0) || is_key_down(VK_RWIN.0),
        UnlockModifier::CtrlShift => is_key_down(VK_CONTROL.0) && is_key_down(VK_SHIFT.0),
        UnlockModifier::AltShift => is_key_down(VK_MENU.0) && is_key_down(VK_SHIFT.0),
    }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);

        // Edge swipe gesture recognizer (accepts both real mouse drag & touch-synthesized pointer moves)
        match msg {
            WM_LBUTTONDOWN => crate::gesture::on_pointer_down(info.pt.x, info.pt.y),
            WM_MOUSEMOVE => crate::gesture::on_pointer_move(info.pt.x, info.pt.y),
            WM_LBUTTONUP => crate::gesture::on_pointer_up(),
            _ => {}
        }

        if msg == WM_MOUSEMOVE {
            // Never intercept our own synthetic clamp or warp events
            if (info.flags & LLMHF_INJECTED) == 0 {
                if let Some(engine) = BARRIER_ENGINE.get() {
                    let unlock_held = is_unlock_modifier_held(engine.unlock_modifier());
                    match engine.evaluate_move(info.pt.x, info.pt.y, unlock_held) {
                        MoveDecision::Allow => {}
                        MoveDecision::Clamp(cx, cy) => {
                            let _ = SetCursorPos(cx, cy);
                            return LRESULT(1);
                        }
                    }
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}
