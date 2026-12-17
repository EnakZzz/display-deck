#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state_id: i32, event_type: u32) -> f64;
}

pub fn get_idle_seconds() -> u64 {
    unsafe {
        // kCGEventSourceStateCombinedSessionState = 0, kCGAnyInputEventType = !0u32
        let secs = CGEventSourceSecondsSinceLastEventType(0, u32::MAX);
        if secs.is_finite() && secs >= 0.0 {
            secs as u64
        } else {
            0
        }
    }
}
