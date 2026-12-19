use super::snap_geometry::{SnapBounds, SnapRect};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
pub struct Style {
    pub left: String,
    pub top: String,
    pub width: String,
    pub height: String,
    pub max_width: String,
    pub max_height: String,
    pub border_radius: String,
}

#[derive(Clone)]
pub struct Win {
    pub id: String,
    pub style: Style,
    pub classes: BTreeSet<String>,
    pub is_maximized: bool,
    pub is_minimized: bool,
    pub is_fullscreen: bool,
    pub no_maximize: bool,
    pub tool: bool,
    pub snap_layout: Option<String>,
    pub floating_state: Option<Style>,
    pub previous_state: Option<Style>,
    pub restore_snap_on_desktop: bool,
}

impl Win {
    pub fn new(id: &str, style: Style) -> Self {
        Self {
            id: id.to_string(),
            style,
            classes: BTreeSet::new(),
            is_maximized: false,
            is_minimized: false,
            is_fullscreen: false,
            no_maximize: false,
            tool: false,
            snap_layout: None,
            floating_state: None,
            previous_state: None,
            restore_snap_on_desktop: false,
        }
    }

    pub fn has_class(&self, name: &str) -> bool {
        self.classes.contains(name)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BoundsRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub right: f64,
    pub bottom: f64,
}

pub fn bounds_rect(left: f64, top: f64, width: f64, height: f64) -> BoundsRect {
    BoundsRect {
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ViewBounds {
    pub margin: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub snap: SnapBounds,
}

pub(crate) struct DesktopBounds {
    pub(crate) left: String,
    pub(crate) top: String,
    pub(crate) width: String,
    pub(crate) height: String,
}

pub struct Manager {
    pub width: i64,
    pub height: i64,
    pub windows: Vec<Win>,
    pub active_window_id: Option<String>,
    pub workspace: Option<BoundsRect>,
    pub taskbar_top: Option<i64>,
    pub stub_bounds: bool,
    pub app_minimums: bool,
    pub override_snap: Option<SnapBounds>,
    pub(crate) desktop_bounds: BTreeMap<String, DesktopBounds>,
}

pub fn css_length(value: &str) -> f64 {
    let text = value.trim();
    let digits = text.strip_suffix("px").unwrap_or("");
    digits.parse::<f64>().unwrap_or(0.0)
}

pub fn px(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}px", value as i64)
    } else {
        format!("{value}px")
    }
}

fn int_px(value: i64) -> String {
    format!("{value}px")
}

impl Manager {
    pub fn new(width: i64, height: i64) -> Self {
        Self {
            width,
            height,
            windows: Vec::new(),
            active_window_id: None,
            workspace: None,
            taskbar_top: None,
            stub_bounds: false,
            app_minimums: true,
            override_snap: None,
            desktop_bounds: BTreeMap::new(),
        }
    }

    pub fn add_window(&mut self, id: &str, style: Style) -> usize {
        self.windows.push(Win::new(id, style));
        self.windows.len() - 1
    }

    pub fn win(&self, id: &str) -> Option<&Win> {
        self.windows.iter().find(|win| win.id == id)
    }

    pub fn win_mut(&mut self, id: &str) -> Option<&mut Win> {
        self.windows.iter_mut().find(|win| win.id == id)
    }

    pub fn resize(&mut self, width: i64, height: i64) {
        self.width = width;
        self.height = height;
        if let Some(ws) = self.workspace.as_mut() {
            ws.left = 0.0;
            ws.top = 0.0;
            ws.width = width as f64;
            ws.height = height as f64;
            ws.right = width as f64;
            ws.bottom = height as f64;
        }
    }

    pub fn is_sheet_mode(&self) -> bool {
        self.width < 768
    }

    pub fn viewport_bounds(&self) -> ViewBounds {
        let margin = 8.0;
        let vw = (self.width as f64).max(160.0);
        let vh = self.height as f64;
        let offset_top = 0.0;
        let mut left = 0.0;
        let mut top = 0.0;
        let mut right = vw;
        let mut bottom = offset_top + vh;
        if let Some(ws) = self.workspace {
            if ws.width > 0.0 && ws.height > 0.0 {
                left = ws.left;
                top = ws.top;
                right = (left + ws.width).min(vw);
                bottom = (top + ws.height).min(bottom);
            }
        }
        if let Some(taskbar) = self.taskbar_top {
            if taskbar > 0 {
                bottom = bottom.min(taskbar as f64);
            }
        }
        let visible_top = top.max(offset_top);
        let visible_left = left.max(0.0);
        let width = (right - left).max(0.0);
        let height = (bottom - visible_top - margin * 2.0).max(120.0);
        let snap = SnapBounds {
            left: (visible_left - left) as i64,
            top: (visible_top - top) as i64,
            width: (right - visible_left).max(0.0) as i64,
            height: (bottom - visible_top).max(0.0) as i64,
            origin_left: left as i64,
            origin_top: top as i64,
        };
        ViewBounds {
            margin,
            top: margin,
            width,
            height,
            snap,
        }
    }

    pub fn usable_snap_bounds(&self) -> SnapBounds {
        if let Some(bounds) = self.override_snap {
            return bounds;
        }
        if self.stub_bounds {
            return SnapBounds {
                left: 0,
                top: 0,
                width: self.width,
                height: self.height,
                origin_left: 0,
                origin_top: 0,
            };
        }
        self.viewport_bounds().snap
    }

    fn minimum_for(&self, id: Option<&str>) -> (i64, i64) {
        if !self.app_minimums {
            return (320, 240);
        }
        let base = id.unwrap_or("").split('-').next().unwrap_or("");
        match base {
            "chat" => (320, 380),
            "docs" | "mail" | "xrm" => (360, 380),
            "drive" => (360, 360),
            "sheet" => (420, 360),
            "settings" | "admin" => (480, 420),
            _ => (320, 240),
        }
    }

    pub fn resolve_snap_rect(&self, layout: &str, id: Option<&str>) -> Option<SnapRect> {
        let bounds = self.usable_snap_bounds();
        let (min_w, min_h) = self.minimum_for(id);
        super::snap_geometry::resolve_snap_rect(layout, bounds, min_w, min_h)
    }

    pub fn snap_mode_available(&self) -> bool {
        !self.is_sheet_mode()
    }

    fn can_snap(&self, win: &Win) -> bool {
        self.snap_mode_available()
            && !win.is_minimized
            && !win.no_maximize
            && !win.is_fullscreen
            && !win.tool
            && !win.has_class("window-popup")
            && !win.has_class("window-settings-modal")
    }

    pub fn read_floating_state(win: &Win) -> Style {
        Style {
            left: win.style.left.clone(),
            top: win.style.top.clone(),
            width: win.style.width.clone(),
            height: win.style.height.clone(),
            border_radius: win.style.border_radius.clone(),
            ..Style::default()
        }
    }

    fn apply_snap_rect(win: &mut Win, rect: SnapRect) {
        win.style.left = int_px(rect.left);
        win.style.top = int_px(rect.top);
        win.style.width = int_px(rect.width);
        win.style.height = int_px(rect.height);
        win.style.border_radius = "0".into();
        win.classes.insert("gb-window-snapped".into());
        win.style.max_width.clear();
        win.style.max_height.clear();
    }

    pub(crate) fn restore_floating_state(win: &mut Win, saved: Option<Style>) {
        win.classes.remove("gb-window-snapped");
        match saved {
            Some(saved) => {
                win.style.left = saved.left;
                win.style.top = saved.top;
                win.style.width = saved.width;
                win.style.height = saved.height;
                win.style.border_radius = saved.border_radius;
                win.style.max_width.clear();
                win.style.max_height.clear();
            }
            None => {
                win.style.border_radius.clear();
            }
        }
    }

    pub fn snap_window(&mut self, id: &str, layout: &str, drag_floating: Option<Style>) -> bool {
        let Some(index) = self.windows.iter().position(|win| win.id == id) else {
            return false;
        };
        if !self.can_snap(&self.windows[index]) {
            return false;
        }
        let Some(rect) = self.resolve_snap_rect(layout, Some(id)) else {
            return false;
        };
        if self.windows[index].is_maximized {
            self.toggle_maximize(id);
        }
        let index = self.windows.iter().position(|win| win.id == id).unwrap_or(index);
        if self.windows[index].restore_snap_on_desktop
            || self.windows[index].has_class("gb-window-sheet")
        {
            self.clamp_window_into_view(id);
        }
        let index = self.windows.iter().position(|win| win.id == id).unwrap_or(index);
        if self.windows[index].floating_state.is_none() {
            let saved = drag_floating.unwrap_or_else(|| Self::read_floating_state(&self.windows[index]));
            self.windows[index].floating_state = Some(saved);
        }
        Self::apply_snap_rect(&mut self.windows[index], rect);
        self.windows[index].snap_layout = Some(layout.to_string());
        self.active_window_id = Some(id.to_string());
        true
    }

    pub fn restore_window(&mut self, id: &str) {
        let Some(index) = self.windows.iter().position(|win| win.id == id) else {
            return;
        };
        if self.windows[index].is_minimized {
            self.toggle_minimize(id);
        }
        let index = self.windows.iter().position(|win| win.id == id).unwrap_or(index);
        if self.windows[index].is_maximized {
            self.toggle_maximize(id);
        }
        let index = self.windows.iter().position(|win| win.id == id).unwrap_or(index);
        if self.windows[index].snap_layout.is_some() {
            let can_restore = self.snap_mode_available()
                && !self.windows[index].has_class("gb-window-sheet");
            if can_restore {
                let saved = self.windows[index].floating_state.clone();
                Self::restore_floating_state(&mut self.windows[index], saved);
                self.windows[index].floating_state = None;
            } else {
                self.windows[index].restore_snap_on_desktop = true;
            }
            self.windows[index].snap_layout = None;
        }
        self.clamp_window_into_view(id);
        self.active_window_id = Some(id.to_string());
    }

    pub fn reflow_snapped_windows(&mut self) {
        if !self.snap_mode_available() {
            return;
        }
        let count = self.windows.len();
        for index in 0..count {
            if self.windows[index].is_maximized
                || self.windows[index].is_minimized
                || self.windows[index].is_fullscreen
            {
                continue;
            }
            let Some(layout) = self.windows[index].snap_layout.clone() else {
                continue;
            };
            let id = self.windows[index].id.clone();
            if self.windows[index].has_class("gb-window-sheet") {
                self.base_clamp(&id);
            }
            if let Some(rect) = self.resolve_snap_rect(&layout, Some(&id)) {
                if let Some(win) = self.windows.iter_mut().find(|win| win.id == id) {
                    Self::apply_snap_rect(win, rect);
                }
            }
        }
    }

}
