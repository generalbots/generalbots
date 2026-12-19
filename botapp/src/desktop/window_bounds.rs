//! Pure window-bounds restoration for native Desktop Edition windows (#4179).
//!
//! Bounds are stored in physical pixels so multi-monitor and high-DPI setups
//! keep the same size. Restoration must always land on a visible display: a
//! window from a disconnected monitor is moved onto the primary/available
//! monitor instead of opening off-screen.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl MonitorRect {
    pub fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }

    pub fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }
}

const MIN_VISIBLE_WIDTH: i64 = 96;
const MIN_VISIBLE_HEIGHT: i64 = 64;
const MIN_WINDOW_WIDTH: u32 = 320;
const MIN_WINDOW_HEIGHT: u32 = 240;

fn intersection(width: u32, height: u32, b: &WindowBounds, monitor: &MonitorRect) -> (i64, i64) {
    let left = i64::from(b.x).max(i64::from(monitor.x));
    let top = i64::from(b.y).max(i64::from(monitor.y));
    let right = (i64::from(b.x) + i64::from(width)).min(monitor.right());
    let bottom = (i64::from(b.y) + i64::from(height)).min(monitor.bottom());
    ((right - left).max(0), (bottom - top).max(0))
}

fn visible_on_any(bounds: &WindowBounds, monitors: &[MonitorRect]) -> bool {
    monitors.iter().any(|monitor| {
        let (w, h) = intersection(bounds.width, bounds.height, bounds, monitor);
        w >= MIN_VISIBLE_WIDTH && h >= MIN_VISIBLE_HEIGHT
    })
}

fn clamp_to_monitor(bounds: &WindowBounds, monitor: &MonitorRect) -> WindowBounds {
    let width = bounds
        .width
        .clamp(MIN_WINDOW_WIDTH, monitor.width.max(MIN_WINDOW_WIDTH));
    let height = bounds
        .height
        .clamp(MIN_WINDOW_HEIGHT, monitor.height.max(MIN_WINDOW_HEIGHT));
    let max_x = i64::from(monitor.x) + i64::from(monitor.width) - i64::from(width);
    let max_y = i64::from(monitor.y) + i64::from(monitor.height) - i64::from(height);
    let x = i64::from(bounds.x).clamp(i64::from(monitor.x), max_x.max(i64::from(monitor.x)));
    let y = i64::from(bounds.y).clamp(i64::from(monitor.y), max_y.max(i64::from(monitor.y)));
    WindowBounds {
        x: x as i32,
        y: y as i32,
        width,
        height,
    }
}

fn centered(width: u32, height: u32, monitor: &MonitorRect) -> WindowBounds {
    let width = width.clamp(MIN_WINDOW_WIDTH, monitor.width.max(MIN_WINDOW_WIDTH));
    let height = height.clamp(MIN_WINDOW_HEIGHT, monitor.height.max(MIN_WINDOW_HEIGHT));
    let x = i64::from(monitor.x) + (i64::from(monitor.width) - i64::from(width)) / 2;
    let y = i64::from(monitor.y) + (i64::from(monitor.height) - i64::from(height)) / 2;
    WindowBounds {
        x: x as i32,
        y: y as i32,
        width,
        height,
    }
}

/// Clamp saved bounds to the visible monitors. If the saved position is no
/// longer on a display (unplugged monitor, resolution change), the window is
/// centered on the primary monitor (first entry) with its saved size clamped.
pub fn clamp_bounds(
    saved: Option<WindowBounds>,
    monitors: &[MonitorRect],
    default_size: (u32, u32),
) -> WindowBounds {
    let primary = monitors.first().copied().unwrap_or(MonitorRect {
        x: 0,
        y: 0,
        width: 1280,
        height: 800,
    });
    let Some(bounds) = saved else {
        return centered(default_size.0, default_size.1, &primary);
    };
    if monitors.is_empty() {
        return centered(bounds.width, bounds.height, &primary);
    }
    if !visible_on_any(&bounds, monitors) {
        return centered(bounds.width, bounds.height, &primary);
    }
    let chosen = monitors
        .iter()
        .find(|monitor| {
            let (w, h) = intersection(bounds.width, bounds.height, &bounds, monitor);
            w >= MIN_VISIBLE_WIDTH && h >= MIN_VISIBLE_HEIGHT
        })
        .copied()
        .unwrap_or(primary);
    clamp_to_monitor(&bounds, &chosen)
}

/// Labels and stored bounds are serialized by window label so each app keeps
/// its own position and size.
pub fn load_bounds(raw: &str) -> BTreeMap<String, WindowBounds> {
    serde_json::from_str::<BTreeMap<String, WindowBounds>>(raw).unwrap_or_default()
}

pub fn save_bounds_entry(
    raw: &str,
    label: &str,
    bounds: WindowBounds,
) -> Result<String, serde_json::Error> {
    let mut map = load_bounds(raw);
    map.insert(label.to_string(), bounds);
    serde_json::to_string_pretty(&map)
}

/// A window label is derived from the validated catalog id (`gb-app-<id>`),
/// so it can only contain ASCII lowercase letters, digits and hyphens.
pub fn app_window_label(app_id: &str) -> Result<String, String> {
    if app_id.is_empty()
        || app_id.len() > 64
        || !app_id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return Err("invalid desktop app id for a window label".to_string());
    }
    Ok(format!("gb-app-{app_id}"))
}

pub fn is_owned_window_label(label: &str) -> bool {
    label == "gb-launcher" || label == "gb-settings" || label.starts_with("gb-app-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(x: i32, y: i32, width: u32, height: u32) -> MonitorRect {
        MonitorRect { x, y, width, height }
    }

    #[test]
    fn fresh_window_is_centered_at_its_default_size() {
        let monitors = [monitor(0, 0, 1920, 1080)];
        let bounds = clamp_bounds(None, &monitors, (1000, 700));
        assert_eq!(bounds.width, 1000);
        assert_eq!(bounds.height, 700);
        assert_eq!(bounds.x, 460);
        assert_eq!(bounds.y, 190);
    }

    #[test]
    fn saved_bounds_on_a_visible_monitor_are_preserved() {
        let monitors = [monitor(0, 0, 1920, 1080), monitor(1920, 0, 1920, 1080)];
        let saved = WindowBounds { x: 2000, y: 80, width: 1200, height: 800 };
        assert_eq!(clamp_bounds(Some(saved), &monitors, (1000, 700)), saved);
    }

    #[test]
    fn bounds_from_a_disconnected_monitor_move_to_the_primary_display() {
        let monitors = [monitor(0, 0, 1366, 768)];
        let saved = WindowBounds { x: 2500, y: 120, width: 1600, height: 1000 };
        let restored = clamp_bounds(Some(saved), &monitors, (1000, 700));
        assert!(restored.x >= 0 && restored.x + restored.width as i32 <= 1366);
        assert!(restored.y >= 0 && restored.y + restored.height as i32 <= 768);
        assert_eq!(restored.width, 1366);
        assert_eq!(restored.height, 768);
    }

    #[test]
    fn partially_offscreen_bounds_are_clamped_into_the_display() {
        let monitors = [monitor(0, 0, 1920, 1080)];
        let saved = WindowBounds { x: -400, y: 900, width: 1200, height: 800 };
        let restored = clamp_bounds(Some(saved), &monitors, (1000, 700));
        assert_eq!(restored.x, 0);
        assert_eq!(restored.y, 280);
        assert_eq!(restored.width, 1200);
        assert_eq!(restored.height, 800);
    }

    #[test]
    fn tiny_saved_sizes_are_raised_to_the_minimum() {
        let monitors = [monitor(0, 0, 1920, 1080)];
        let saved = WindowBounds { x: 10, y: 10, width: 10, height: 10 };
        let restored = clamp_bounds(Some(saved), &monitors, (1000, 700));
        assert_eq!(restored.width, MIN_WINDOW_WIDTH);
        assert_eq!(restored.height, MIN_WINDOW_HEIGHT);
    }

    #[test]
    fn missing_monitor_list_still_returns_a_safe_centered_window() {
        let saved = WindowBounds { x: 50, y: 50, width: 800, height: 600 };
        let restored = clamp_bounds(Some(saved), &[], (1000, 700));
        assert_eq!(restored.width, 800);
        assert_eq!(restored.height, 600);
        assert!(restored.x >= 0 && restored.y >= 0);
    }

    #[test]
    fn bounds_round_trip_per_window_label() {
        let first = save_bounds_entry("", "gb-app-docs", WindowBounds { x: 1, y: 2, width: 800, height: 600 })
            .expect("serialize bounds");
        let second = save_bounds_entry(
            &first,
            "gb-app-sheet",
            WindowBounds { x: 30, y: 40, width: 900, height: 700 },
        )
        .expect("serialize bounds");
        let loaded = load_bounds(&second);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.get("gb-app-docs").map(|b| b.x), Some(1));
        assert_eq!(loaded.get("gb-app-sheet").map(|b| b.height), Some(700));
        assert!(load_bounds("not json").is_empty());
    }

    #[test]
    fn labels_only_come_from_catalog_safe_ids() {
        assert_eq!(app_window_label("sheet").as_deref(), Ok("gb-app-sheet"));
        assert!(app_window_label("../../evil").is_err());
        assert!(app_window_label("Docs").is_err());
        assert!(is_owned_window_label("gb-app-docs"));
        assert!(is_owned_window_label("gb-launcher"));
        assert!(!is_owned_window_label("main"));
    }
}
