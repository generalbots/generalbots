use super::support::OrAssert;
use std::collections::BTreeMap;

use super::compact_types::{
    Rect,
    css_length, pane_minimum, px, Bounds, CompactState, Element, Run, Style, SwitcherButton,
    WindowRec, EPSILON,
};

impl Run {
    pub(crate) fn new(viewport_width: f64, viewport_height: f64, bounds: Rect, ids: &[&str]) -> Self {
        let mut run = Self {
            viewport_width,
            viewport_height,
            bounds,
            windows: Vec::new(),
            els: BTreeMap::new(),
            active_window_id: None,
            compact: None,
            switcher: None,
            dataset_gb_layout: None,
        };
        for id in ids {
            run.open(id);
        }
        run
    }

    pub(crate) fn open(&mut self, id: &str) {
        let style = Style {
            left: "8px".into(),
            top: "8px".into(),
            width: "300px".into(),
            height: "400px".into(),
            display: "flex".into(),
            ..Style::default()
        };
        self.els.insert(id.to_string(), Element::with_style(style));
        self.windows.push(WindowRec {
            id: id.to_string(),
            snap_layout: None,
            is_minimized: false,
            is_maximized: false,
            is_fullscreen: false,
            tool: false,
        });
        self.active_window_id = Some(id.to_string());
        self.sync_compact_layout();
    }

    pub(crate) fn bounds_for_layout(&self) -> Bounds {
        let margin = 8.0;
        let vw = self.viewport_width.max(160.0);
        let vh = self.viewport_height;
        let mut left = 0.0;
        let mut top = 0.0;
        let mut right = vw;
        let mut bottom = vh;
        if self.bounds.width > 0.0 && self.bounds.height > 0.0 {
            left = self.bounds.left;
            top = self.bounds.top;
            right = (left + self.bounds.width).min(vw);
            bottom = (top + self.bounds.height).min(bottom);
        }
        Bounds {
            width: (right - left).max(0.0),
            height: (bottom - top - margin * 2.0).max(120.0),
            margin,
        }
    }

    pub(crate) fn is_sheet_mode(&self) -> bool {
        self.viewport_width < 768.0
    }

    pub(crate) fn pair_fits(&self, a: &str, b: &str, bounds: &Bounds) -> bool {
        let (aw, ah) = pane_minimum(a);
        let (bw, bh) = pane_minimum(b);
        let divider = 8.0;
        let space_w = (bounds.width - bounds.margin * 2.0).max(0.0);
        let space_h = bounds.height.max(0.0);
        let side = space_w >= aw + bw + divider && space_h >= ah.max(bh);
        let stack = space_h >= ah + bh + divider && space_w >= aw.max(bw);
        side || stack
    }

    pub(crate) fn compact_capacity(&self, ids: &[String]) -> bool {
        if ids.len() < 2 {
            return false;
        }
        let bounds = self.bounds_for_layout();
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                if self.pair_fits(&ids[i], &ids[j], &bounds) {
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn should_compact(&self, ids: &[String]) -> bool {
        if ids.len() < 2 {
            return false;
        }
        if self.is_sheet_mode() {
            return true;
        }
        !self.compact_capacity(ids)
    }

    pub(crate) fn compact_candidates(&self) -> Vec<String> {
        self.windows
            .iter()
            .filter(|rec| {
                !rec.id.is_empty()
                    && !rec.tool
                    && !rec.is_minimized
                    && !rec.is_maximized
                    && !rec.is_fullscreen
                    && self.els.contains_key(&rec.id)
            })
            .map(|rec| rec.id.clone())
            .collect()
    }

    pub(crate) fn capture_style(&self, id: &str) -> Style {
        self.els
            .get(id)
            .map(|el| el.style.clone())
            .unwrap_or_default()
    }

    pub(crate) fn apply_style(style: &mut Style, saved: &Style) {
        style.left = saved.left.clone();
        style.top = saved.top.clone();
        style.width = saved.width.clone();
        style.height = saved.height.clone();
        style.max_width = saved.max_width.clone();
        style.max_height = saved.max_height.clone();
        style.border_radius = saved.border_radius.clone();
        style.display = saved.display.clone();
        style.z_index = saved.z_index.clone();
    }

    pub(crate) fn restore_compact_window(&mut self, id: &str) {
        let saved = self
            .compact
            .as_ref()
            .and_then(|state| state.styles.get(id))
            .cloned();
        if let Some(el) = self.els.get_mut(id) {
            if let Some(saved) = saved {
                Self::apply_style(&mut el.style, &saved);
            }
            el.classes.remove("gb-window-parked");
            el.classes.remove("gb-window-sheet");
            el.aria_hidden = None;
            el.inert = false;
        }
    }

    pub(crate) fn apply_compact_sheet(&mut self, id: &str) {
        let b = self.bounds_for_layout();
        let sheet_width = 160.0_f64.max(b.width);
        let sheet_height = 160.0_f64.max((b.height + b.margin * 2.0).floor());
        if let Some(el) = self.els.get_mut(id) {
            el.classes.insert("gb-window-sheet".into());
            el.style.left = "0px".into();
            el.style.top = "0px".into();
            el.style.width = px(sheet_width);
            el.style.height = px(sheet_height);
            el.style.max_width = px(sheet_width);
            el.style.max_height = px(sheet_height);
        }
    }

    pub(crate) fn park_compact_window(&mut self, id: &str) {
        if let Some(el) = self.els.get_mut(id) {
            el.style.display = "none".into();
            el.classes.insert("gb-window-parked".into());
            el.aria_hidden = Some("true".into());
            el.inert = true;
        }
    }

    pub(crate) fn show_compact_window(&mut self, id: &str) {
        if let Some(el) = self.els.get_mut(id) {
            el.style.display = "flex".into();
            el.classes.remove("gb-window-parked");
            el.aria_hidden = None;
            el.inert = false;
        }
        self.apply_compact_sheet(id);
    }

    pub(crate) fn update_switcher(&mut self) {
        let Some(state) = self.compact.as_ref() else {
            return;
        };
        let ids = state.ids.clone();
        let active = state.active_id.clone();
        let buttons = ids
            .iter()
            .map(|id| SwitcherButton {
                app_id: id.clone(),
                selected: *id == active,
            })
            .collect();
        self.switcher = Some(buttons);
    }

    pub(crate) fn enter_compact_layout(&mut self, ids: Vec<String>, active_id: &str) {
        let mut state = self.compact.take().unwrap_or(CompactState {
            ids: Vec::new(),
            styles: BTreeMap::new(),
            active_id: String::new(),
        });
        for id in &ids {
            if !state.styles.contains_key(id) {
                let style = self.capture_style(id);
                state.styles.insert(id.clone(), style);
            }
        }
        let removed: Vec<String> = state
            .ids
            .iter()
            .filter(|id| !ids.contains(id))
            .cloned()
            .collect();
        self.compact = Some(state);
        for id in removed {
            self.restore_compact_window(&id);
        }
        let state = self.compact.as_mut().or_assert("compact state");
        state.ids = ids.clone();
        state.active_id = if ids.iter().any(|id| id == active_id) {
            active_id.to_string()
        } else {
            ids.first().cloned().unwrap_or_default()
        };
        let active = state.active_id.clone();
        self.dataset_gb_layout = Some("single".into());
        for id in &ids {
            if *id == active {
                self.show_compact_window(id);
            } else {
                self.park_compact_window(id);
            }
        }
        self.update_switcher();
    }

    pub(crate) fn exit_compact_layout(&mut self) {
        let Some(state) = self.compact.take() else {
            return;
        };
        for id in &state.ids {
            if let Some(el) = self.els.get_mut(id) {
                if let Some(saved) = state.styles.get(id) {
                    Self::apply_style(&mut el.style, saved);
                }
                el.classes.remove("gb-window-parked");
                el.classes.remove("gb-window-sheet");
                el.aria_hidden = None;
                el.inert = false;
            }
        }
        self.compact = None;
        self.dataset_gb_layout = None;
        self.switcher = None;
    }

    pub(crate) fn sync_compact_layout(&mut self) {
        let ids = self.compact_candidates();
        if self.compact.is_some() && !self.should_compact(&ids) {
            self.exit_compact_layout();
            return;
        }
        if !self.should_compact(&ids) {
            return;
        }
        let active = match &self.active_window_id {
            Some(id) if ids.contains(id) => id.clone(),
            _ => ids.first().cloned().unwrap_or_default(),
        };
        self.enter_compact_layout(ids, &active);
    }

    pub(crate) fn is_compact_layout(&self) -> bool {
        self.compact.is_some()
    }

    pub(crate) fn activate_compact_window(&mut self, id: &str) -> bool {
        let Some(state) = self.compact.as_ref() else {
            return false;
        };
        if !state.ids.iter().any(|other| other == id) {
            return false;
        }
        let ids = state.ids.clone();
        if let Some(state) = self.compact.as_mut() {
            state.active_id = id.to_string();
        }
        for other in ids {
            if other == id {
                self.show_compact_window(&other);
            } else {
                self.park_compact_window(&other);
            }
        }
        self.update_switcher();
        self.active_window_id = Some(id.to_string());
        true
    }

    pub(crate) fn toggle_minimize(&mut self, id: &str) {
        let parked = self
            .compact
            .as_ref()
            .map(|state| state.ids.iter().any(|other| other == id) && state.active_id != id)
            .unwrap_or(false);
        if parked {
            self.activate_compact_window(id);
            return;
        }
        if let Some(rec) = self.windows.iter_mut().find(|rec| rec.id == id) {
            if rec.is_minimized {
                rec.is_minimized = false;
                if let Some(el) = self.els.get_mut(id) {
                    el.style.display = "flex".into();
                }
                self.active_window_id = Some(id.to_string());
            } else {
                rec.is_minimized = true;
                if let Some(el) = self.els.get_mut(id) {
                    el.style.display = "none".into();
                }
                if self.active_window_id.as_deref() == Some(id) {
                    self.active_window_id = None;
                }
            }
        }
        self.sync_compact_layout();
        if let Some(state) = self.compact.as_ref() {
            let active = state.active_id.clone();
            if !active.is_empty() && self.active_window_id.as_deref() != Some(active.as_str()) {
                self.activate_compact_window(&active);
            }
        }
    }

    pub(crate) fn resize(&mut self, width: f64, height: f64, left: f64, top: f64) {
        self.viewport_width = width;
        self.viewport_height = height;
        self.bounds.left = left;
        self.bounds.top = top;
        self.bounds.width = width;
        self.bounds.height = height;
        self.bounds.right = left + width;
        self.bounds.bottom = top + height;
    }

    pub(crate) fn visible(&self) -> Vec<String> {
        self.windows
            .iter()
            .filter(|rec| {
                self.els
                    .get(&rec.id)
                    .map(|el| el.style.display != "none")
                    .unwrap_or(false)
            })
            .map(|rec| rec.id.clone())
            .collect()
    }

    pub(crate) fn switcher_buttons(&self) -> &[SwitcherButton] {
        self.switcher.as_deref().unwrap_or(&[])
    }

    pub(crate) fn el(&self, id: &str) -> Option<&Element> {
        self.els.get(id)
    }

    pub(crate) fn window_rec(&self, id: &str) -> Option<&WindowRec> {
        self.windows.iter().find(|rec| rec.id == id)
    }

    pub(crate) fn assert_visible_style(&self, id: &str, saved: &Style, label: &str) {
        let el = self.el(id).unwrap_or_else(|| { assert!(false, "{label}: missing {id}"); loop {} });
        assert_ne!(el.style.display, "none", "{label}: {id} is visible");
        for (key, got, want) in [
            ("left", &el.style.left, &saved.left),
            ("top", &el.style.top, &saved.top),
            ("width", &el.style.width, &saved.width),
            ("height", &el.style.height, &saved.height),
        ] {
            assert!(
                (css_length(got) - css_length(want)).abs() <= EPSILON,
                "{label}: {id} {key} restored {got}px (want {want}px)"
            );
        }
    }
}

pub(crate) fn set_style(run: &mut Run, id: &str, left: &str, top: &str, width: &str, height: &str) {
    if let Some(el) = run.els.get_mut(id) {
        el.style.left = left.into();
        el.style.top = top.into();
        el.style.width = width.into();
        el.style.height = height.into();
        el.style.border_radius = "0".into();
    }
}

