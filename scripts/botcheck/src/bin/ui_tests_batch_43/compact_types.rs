use std::collections::{BTreeMap, BTreeSet};

pub(crate) const EPSILON: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rect {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) right: f64,
    pub(crate) bottom: f64,
}

pub(crate) fn rect_of(left: f64, top: f64, width: f64, height: f64) -> Rect {
    Rect {
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
    }
}

#[derive(Clone, Default)]
pub(crate) struct Style {
    pub(crate) left: String,
    pub(crate) top: String,
    pub(crate) width: String,
    pub(crate) height: String,
    pub(crate) max_width: String,
    pub(crate) max_height: String,
    pub(crate) border_radius: String,
    pub(crate) display: String,
    pub(crate) z_index: String,
}

pub(crate) fn px(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}px", value as i64)
    } else {
        format!("{value}px")
    }
}

pub(crate) fn css_length(value: &str) -> f64 {
    let text = value.trim();
    let digits = text.strip_suffix("px").unwrap_or("");
    digits.parse::<f64>().unwrap_or(0.0)
}

pub(crate) struct Element {
    pub(crate) style: Style,
    pub(crate) classes: BTreeSet<String>,
    pub(crate) aria_hidden: Option<String>,
    pub(crate) inert: bool,
}

impl Element {
    pub(crate) fn with_style(style: Style) -> Self {
        Self {
            style,
            classes: BTreeSet::new(),
            aria_hidden: None,
            inert: false,
        }
    }
}

pub(crate) struct WindowRec {
    pub(crate) id: String,
    pub(crate) snap_layout: Option<String>,
    pub(crate) is_minimized: bool,
    pub(crate) is_maximized: bool,
    pub(crate) is_fullscreen: bool,
    pub(crate) tool: bool,
}

pub(crate) struct CompactState {
    pub(crate) ids: Vec<String>,
    pub(crate) styles: BTreeMap<String, Style>,
    pub(crate) active_id: String,
}

#[derive(Clone)]
pub(crate) struct SwitcherButton {
    pub(crate) app_id: String,
    pub(crate) selected: bool,
}

pub(crate) struct Bounds {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) margin: f64,
}

pub(crate) struct Run {
    pub(crate) viewport_width: f64,
    pub(crate) viewport_height: f64,
    pub(crate) bounds: Rect,
    pub(crate) windows: Vec<WindowRec>,
    pub(crate) els: BTreeMap<String, Element>,
    pub(crate) active_window_id: Option<String>,
    pub(crate) compact: Option<CompactState>,
    pub(crate) switcher: Option<Vec<SwitcherButton>>,
    pub(crate) dataset_gb_layout: Option<String>,
}

pub(crate) fn pane_minimum(id: &str) -> (f64, f64) {
    let base = id.split('-').next().unwrap_or(id);
    match base {
        "chat" => (320.0, 380.0),
        "docs" | "mail" | "xrm" => (360.0, 380.0),
        "drive" => (360.0, 360.0),
        "sheet" => (420.0, 360.0),
        "settings" | "admin" => (480.0, 420.0),
        _ => (300.0, 360.0),
    }
}
