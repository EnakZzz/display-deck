use crate::models::{BarrierConfig, Rect, UnlockModifier};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Debug, Clone)]
pub struct MonitorRectEntry {
    pub display_id: String,
    pub rect: Rect,
    pub group: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDecision {
    Allow,
    Clamp(i32, i32),
}

pub struct BarrierEngine {
    pub config: RwLock<BarrierConfig>,
    pub monitors: RwLock<Vec<MonitorRectEntry>>,
    pub last_pos: RwLock<Option<(i32, i32)>>,
    pub active_display_id: RwLock<Option<String>>,
    pub active_group: RwLock<Option<u32>>,
    pub unlock_held: AtomicBool,
    pub blocked_count: AtomicU64,
}

impl BarrierEngine {
    pub fn new(config: BarrierConfig) -> Self {
        Self {
            config: RwLock::new(config),
            monitors: RwLock::new(Vec::new()),
            last_pos: RwLock::new(None),
            active_display_id: RwLock::new(None),
            active_group: RwLock::new(None),
            unlock_held: AtomicBool::new(false),
            blocked_count: AtomicU64::new(0),
        }
    }

    pub fn update_config(&self, config: BarrierConfig) {
        {
            let mut cfg = self.config.write();
            *cfg = config.clone();
        }
        // Re-sync group IDs on existing monitors
        let mut mons = self.monitors.write();
        for m in mons.iter_mut() {
            m.group = *config.groups.get(&m.display_id).unwrap_or(&1);
        }
    }

    pub fn update_monitors(&self, raw: Vec<(String, Rect)>) {
        let cfg = self.config.read().clone();
        let entries: Vec<MonitorRectEntry> = raw
            .into_iter()
            .map(|(display_id, rect)| {
                let group = *cfg.groups.get(&display_id).unwrap_or(&1);
                MonitorRectEntry {
                    display_id,
                    rect,
                    group,
                }
            })
            .collect();
        let mut mons = self.monitors.write();
        *mons = entries;
    }

    pub fn is_enabled(&self) -> bool {
        self.config.read().enabled
    }

    pub fn unlock_modifier(&self) -> UnlockModifier {
        self.config.read().unlock_modifier
    }

    pub fn set_cursor_anchor(&self, x: i32, y: i32) {
        let mons = self.monitors.read();
        if let Some(m) = find_monitor_for_point(&mons, x, y) {
            *self.active_display_id.write() = Some(m.display_id.clone());
            *self.active_group.write() = Some(m.group);
        }
        *self.last_pos.write() = Some((x, y));
    }

    pub fn evaluate_move(&self, next_x: i32, next_y: i32, unlock_held: bool) -> MoveDecision {
        self.unlock_held.store(unlock_held, Ordering::Relaxed);

        let enabled = self.config.read().enabled;
        let mons = self.monitors.read();
        if mons.len() <= 1 {
            *self.last_pos.write() = Some((next_x, next_y));
            if let Some(m) = mons.first() {
                *self.active_display_id.write() = Some(m.display_id.clone());
                *self.active_group.write() = Some(m.group);
            }
            return MoveDecision::Allow;
        }

        let prev = *self.last_pos.read();
        let decision = evaluate_move_pure(prev, (next_x, next_y), &mons, enabled, unlock_held);

        match decision {
            MoveDecision::Allow => {
                *self.last_pos.write() = Some((next_x, next_y));
                if let Some(m) = find_monitor_for_point(&mons, next_x, next_y) {
                    *self.active_display_id.write() = Some(m.display_id.clone());
                    *self.active_group.write() = Some(m.group);
                }
            }
            MoveDecision::Clamp(cx, cy) => {
                self.blocked_count.fetch_add(1, Ordering::Relaxed);
                *self.last_pos.write() = Some((cx, cy));
            }
        }

        decision
    }

    pub fn get_monitor_center(&self, display_id: &str) -> Option<(i32, i32)> {
        let mons = self.monitors.read();
        mons.iter()
            .find(|m| m.display_id == display_id)
            .map(|m| m.rect.center())
    }

    pub fn group_map(&self) -> HashMap<String, u32> {
        self.config.read().groups.clone()
    }
}

pub fn evaluate_move_pure(
    prev: Option<(i32, i32)>,
    next: (i32, i32),
    monitors: &[MonitorRectEntry],
    enabled: bool,
    unlock_held: bool,
) -> MoveDecision {
    if !enabled || unlock_held || monitors.len() <= 1 {
        return MoveDecision::Allow;
    }

    let Some((px, py)) = prev else {
        return MoveDecision::Allow;
    };

    let Some(prev_mon) = find_monitor_for_point(monitors, px, py) else {
        return MoveDecision::Allow;
    };

    let next_mon = find_monitor_containing(monitors, next.0, next.1);

    match next_mon {
        Some(nm) if nm.group == prev_mon.group => MoveDecision::Allow,
        Some(_) => {
            // Attempting to cross into a monitor belonging to a different group!
            let (cx, cy) = clamp_to_group_union(next.0, next.1, prev_mon.group, monitors);
            MoveDecision::Clamp(cx, cy)
        }
        None => {
            // Target coordinate is outside all monitors (dead corner):
            // Check nearest monitor; if nearest belongs to another group, clamp to current group.
            if let Some(nearest) = find_monitor_for_point(monitors, next.0, next.1) {
                if nearest.group != prev_mon.group {
                    let (cx, cy) = clamp_to_group_union(next.0, next.1, prev_mon.group, monitors);
                    return MoveDecision::Clamp(cx, cy);
                }
            }
            MoveDecision::Allow
        }
    }
}

fn find_monitor_containing(
    monitors: &[MonitorRectEntry],
    x: i32,
    y: i32,
) -> Option<&MonitorRectEntry> {
    monitors.iter().find(|m| m.rect.contains(x, y))
}

fn find_monitor_for_point(
    monitors: &[MonitorRectEntry],
    x: i32,
    y: i32,
) -> Option<&MonitorRectEntry> {
    if let Some(m) = find_monitor_containing(monitors, x, y) {
        return Some(m);
    }
    monitors.iter().min_by_key(|m| dist_sq_to_rect(x, y, &m.rect))
}

fn clamp_point_to_rect(x: i32, y: i32, r: &Rect) -> (i32, i32) {
    let max_x = (r.right() - 1).max(r.left());
    let max_y = (r.bottom() - 1).max(r.top());
    (x.clamp(r.left(), max_x), y.clamp(r.top(), max_y))
}

fn dist_sq_to_rect(x: i32, y: i32, r: &Rect) -> i64 {
    let (cx, cy) = clamp_point_to_rect(x, y, r);
    let dx = (x - cx) as i64;
    let dy = (y - cy) as i64;
    dx * dx + dy * dy
}

fn clamp_to_group_union(x: i32, y: i32, group: u32, monitors: &[MonitorRectEntry]) -> (i32, i32) {
    let mut best_pt = (x, y);
    let mut best_dist = i64::MAX;
    for m in monitors.iter().filter(|m| m.group == group) {
        let candidate = clamp_point_to_rect(x, y, &m.rect);
        let dx = (x - candidate.0) as i64;
        let dy = (y - candidate.1) as i64;
        let d = dx * dx + dy * dy;
        if d < best_dist {
            best_dist = d;
            best_pt = candidate;
        }
    }
    best_pt
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_three_monitors() -> Vec<MonitorRectEntry> {
        vec![
            MonitorRectEntry {
                display_id: "m1".into(),
                rect: Rect {
                    x: 0,
                    y: 0,
                    width: 2560,
                    height: 1440,
                },
                group: 1,
            },
            MonitorRectEntry {
                display_id: "m2".into(),
                rect: Rect {
                    x: 2560,
                    y: 0,
                    width: 2560,
                    height: 1440,
                },
                group: 1,
            },
            MonitorRectEntry {
                display_id: "m3".into(),
                rect: Rect {
                    x: 5120,
                    y: 180,
                    width: 1920,
                    height: 1080,
                },
                group: 2,
            },
        ]
    }

    #[test]
    fn test_same_group_passes_freely() {
        let mons = sample_three_monitors();
        assert_eq!(
            evaluate_move_pure(Some((2555, 500)), (2570, 500), &mons, true, false),
            MoveDecision::Allow
        );
    }

    #[test]
    fn test_different_group_blocks_and_clamps_smoothly() {
        let mons = sample_three_monitors();
        // Moving from monitor 2 (group 1) into monitor 3 (group 2) without modifier
        assert_eq!(
            evaluate_move_pure(Some((5115, 600)), (5130, 610), &mons, true, false),
            MoveDecision::Clamp(5119, 610)
        );
        // Moving from monitor 3 (group 2) back into monitor 2 (group 1) without modifier
        assert_eq!(
            evaluate_move_pure(Some((5125, 600)), (5100, 605), &mons, true, false),
            MoveDecision::Clamp(5120, 605)
        );
    }

    #[test]
    fn test_unlock_modifier_allows_crossing() {
        let mons = sample_three_monitors();
        assert_eq!(
            evaluate_move_pure(Some((5115, 600)), (5130, 610), &mons, true, true),
            MoveDecision::Allow
        );
    }
}
