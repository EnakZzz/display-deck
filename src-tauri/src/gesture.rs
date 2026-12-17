use crate::models::{GestureConfig, Rect};
use parking_lot::Mutex;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeGesture {
    LeftSwipeIn,
    BottomSwipeUp,
    TopSwipeDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackedEdge {
    Left,
    Bottom,
    Top,
}

struct ActiveTrack {
    edge: TrackedEdge,
    start_x: i32,
    start_y: i32,
    started_at: Instant,
    triggered: bool,
}

struct GestureInner {
    config: GestureConfig,
    target_rect: Option<Rect>,
    track: Option<ActiveTrack>,
    last_trigger: Option<Instant>,
    sender: Option<Sender<EdgeGesture>>,
}

static GESTURE_ENGINE: OnceLock<Mutex<GestureInner>> = OnceLock::new();

fn inner() -> &'static Mutex<GestureInner> {
    GESTURE_ENGINE.get_or_init(|| {
        Mutex::new(GestureInner {
            config: GestureConfig::default(),
            target_rect: None,
            track: None,
            last_trigger: None,
            sender: None,
        })
    })
}

pub fn set_sender(tx: Sender<EdgeGesture>) {
    inner().lock().sender = Some(tx);
}

pub fn update_state(config: GestureConfig, target_rect: Option<Rect>) {
    let mut g = inner().lock();
    g.config = config;
    g.target_rect = target_rect;
    g.track = None;
}

pub fn on_pointer_down(x: i32, y: i32) {
    let mut g = inner().lock();
    g.track = None;
    if !g.config.enabled {
        return;
    }
    let Some(rect) = g.target_rect else {
        return;
    };
    if !rect.contains(x, y) {
        return;
    }
    let base_edge = g.config.edge_zone_px.clamp(16, 280);
    // On high-res 4K touchscreens (e.g. 3840px wide), 36px is only ~5mm; ensure comfortable edge zone.
    let edge_px = base_edge.max(rect.width / 32);

    let edge = if g.config.left_swipe_dock && (x - rect.left()) <= edge_px {
        Some(TrackedEdge::Left)
    } else if g.config.bottom_swipe_desktop && (rect.bottom() - y) <= edge_px {
        Some(TrackedEdge::Bottom)
    } else if g.config.top_swipe_screensaver && (y - rect.top()) <= edge_px {
        Some(TrackedEdge::Top)
    } else {
        None
    };

    if let Some(edge) = edge {
        g.track = Some(ActiveTrack {
            edge,
            start_x: x,
            start_y: y,
            started_at: Instant::now(),
            triggered: false,
        });
    }
}

pub fn on_pointer_move(x: i32, y: i32) {
    let maybe_event: Option<(Sender<EdgeGesture>, EdgeGesture)> = {
        let mut g = inner().lock();
        let swipe_px = g.config.swipe_distance_px.clamp(40, 320);
        let in_cooldown = g
            .last_trigger
            .map(|t| t.elapsed() < Duration::from_millis(650))
            .unwrap_or(false);

        let Some(ref mut tr) = g.track else {
            return;
        };
        if tr.triggered || in_cooldown {
            return;
        }
        if tr.started_at.elapsed() > Duration::from_millis(850) {
            g.track = None;
            return;
        }

        let dx = x - tr.start_x;
        let dy = y - tr.start_y;
        let matched = match tr.edge {
            TrackedEdge::Left => dx >= swipe_px && dx > dy.abs() * 3 / 2,
            TrackedEdge::Bottom => -dy >= swipe_px && -dy > dx.abs() * 3 / 2,
            TrackedEdge::Top => dy >= swipe_px && dy > dx.abs() * 3 / 2,
        };

        if matched {
            tr.triggered = true;
            let ev = match tr.edge {
                TrackedEdge::Left => EdgeGesture::LeftSwipeIn,
                TrackedEdge::Bottom => EdgeGesture::BottomSwipeUp,
                TrackedEdge::Top => EdgeGesture::TopSwipeDown,
            };
            g.last_trigger = Some(Instant::now());
            g.sender.clone().map(|tx| (tx, ev))
        } else {
            None
        }
    };

    if let Some((tx, ev)) = maybe_event {
        let _ = tx.send(ev);
    }
}

pub fn on_pointer_up() {
    inner().lock().track = None;
}

/// Map normalized touch digitizer coordinates `(0.0..1.0, 0.0..1.0)` onto the configured target display rect.
pub fn on_normalized_touch_down(nx: f64, ny: f64) {
    let rect_opt = inner().lock().target_rect;
    if let Some(rect) = rect_opt {
        let x = rect.x + (nx.clamp(0.0, 1.0) * (rect.width.max(1) - 1) as f64).round() as i32;
        let y = rect.y + (ny.clamp(0.0, 1.0) * (rect.height.max(1) - 1) as f64).round() as i32;
        on_pointer_down(x, y);
    }
}

pub fn on_normalized_touch_move(nx: f64, ny: f64) {
    let rect_opt = inner().lock().target_rect;
    if let Some(rect) = rect_opt {
        let x = rect.x + (nx.clamp(0.0, 1.0) * (rect.width.max(1) - 1) as f64).round() as i32;
        let y = rect.y + (ny.clamp(0.0, 1.0) * (rect.height.max(1) - 1) as f64).round() as i32;
        on_pointer_move(x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn test_three_edge_swipes() {
        let (tx, rx) = mpsc::channel();
        set_sender(tx);
        let cfg = GestureConfig {
            enabled: true,
            target_display_id: Some("disp3".into()),
            left_swipe_dock: true,
            bottom_swipe_desktop: true,
            top_swipe_screensaver: true,
            edge_zone_px: 40,
            swipe_distance_px: 80,
        };
        let rect = Rect {
            x: -3840,
            y: 0,
            width: 3840,
            height: 2400,
        };
        update_state(cfg, Some(rect));

        // Left swipe in
        on_pointer_down(-3830, 1200);
        on_pointer_move(-3700, 1210);
        on_pointer_up();
        assert_eq!(rx.try_recv().ok(), Some(EdgeGesture::LeftSwipeIn));

        // Wait cooldown bypass by resetting last_trigger in test
        inner().lock().last_trigger = None;

        // Bottom swipe up
        on_pointer_down(-2000, 2380);
        on_pointer_move(-1990, 2260);
        on_pointer_up();
        assert_eq!(rx.try_recv().ok(), Some(EdgeGesture::BottomSwipeUp));

        inner().lock().last_trigger = None;

        // Top swipe down
        on_pointer_down(-2000, 10);
        on_pointer_move(-2005, 130);
        on_pointer_up();
        assert_eq!(rx.try_recv().ok(), Some(EdgeGesture::TopSwipeDown));
    }
}
