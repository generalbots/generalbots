use super::window_model::{
    bounds_rect, css_length, px, DesktopBounds, Manager, Style, Win,
};

impl Manager {
    fn measure_window(&self, win: &Win) -> (f64, f64, f64, f64) {
        let bounds = self.workspace.unwrap_or_else(|| {
            bounds_rect(0.0, 0.0, self.width as f64, self.height as f64)
        });
        let left = bounds.left + win.style.left.parse::<f64>().unwrap_or(0.0);
        let top = bounds.top + win.style.top.parse::<f64>().unwrap_or(0.0);
        (left, top, css_length(&win.style.width), css_length(&win.style.height))
    }

    pub fn snap_inside_workspace(&self, id: &str) -> bool {
        let Some(win) = self.win(id) else {
            return true;
        };
        let Some(ws) = self.workspace else {
            return true;
        };
        let (left, top, width, height) = self.measure_window(win);
        let right = left + width;
        let bottom = top + height;
        left >= ws.left && top >= ws.top && right <= ws.right && bottom <= ws.bottom
    }

    pub(crate) fn base_clamp(&mut self, id: &str) {
        let Some(index) = self.windows.iter().position(|win| win.id == id) else {
            return;
        };
        if self.windows[index].has_class("window-maximized-target") {
            return;
        }
        let b = self.viewport_bounds();
        if self.is_sheet_mode() {
            if !self.desktop_bounds.contains_key(id) {
                self.desktop_bounds.insert(
                    id.to_string(),
                    DesktopBounds {
                        left: self.windows[index].style.left.clone(),
                        top: self.windows[index].style.top.clone(),
                        width: self.windows[index].style.width.clone(),
                        height: self.windows[index].style.height.clone(),
                    },
                );
            }
            let win = &mut self.windows[index];
            win.classes.insert("gb-window-sheet".into());
            let sheet_width = 160.0_f64.max(b.width - b.margin * 2.0);
            let sheet_height = b.height.floor();
            win.style.left = px(b.margin);
            win.style.top = px(b.top);
            win.style.width = px(sheet_width);
            win.style.height = px(sheet_height);
            win.style.max_width = px(sheet_width);
            win.style.max_height = px(sheet_height);
            return;
        }
        {
            let win = &mut self.windows[index];
            win.classes.remove("gb-window-sheet");
            if let Some(saved) = self.desktop_bounds.remove(id) {
                win.style.left = saved.left;
                win.style.top = saved.top;
                win.style.width = saved.width;
                win.style.height = saved.height;
            }
            win.style.max_width.clear();
            win.style.max_height.clear();
        }
        let (rect_left, rect_top, layout_w, layout_h) = self.measure_window(&self.windows[index]);
        let _ = rect_left;
        let _ = rect_top;
        let cur_top = self.windows[index].style.top.parse::<f64>().unwrap_or(0.0);
        let cur_left = self.windows[index].style.left.parse::<f64>().unwrap_or(0.0);
        let avail_w = 160.0_f64.max(b.width - b.margin * 2.0);
        let clamp_h = if layout_h > b.height {
            Some(b.height.floor())
        } else {
            None
        };
        let clamp_w = if layout_w > avail_w {
            Some(avail_w.floor())
        } else {
            None
        };
        let final_h = clamp_h.unwrap_or(layout_h);
        let final_w = clamp_w.unwrap_or(layout_w);
        let mut target_left = cur_left;
        let mut target_top = cur_top;
        if cur_left < b.margin {
            target_left = b.margin;
        }
        if cur_left + final_w > b.width - b.margin {
            target_left = b.width - b.margin - final_w;
        }
        if cur_top < b.margin {
            target_top = b.margin;
        }
        if cur_top + final_h > b.margin + b.height {
            target_top = b.margin + b.height - final_h;
        }
        let left = target_left.max(b.margin);
        let top = target_top.max(b.margin);
        let win = &mut self.windows[index];
        if let Some(height) = clamp_h {
            win.style.height = px(height);
            win.style.max_height = px(height);
        }
        if let Some(width) = clamp_w {
            win.style.width = px(width);
            win.style.max_width = px(width);
        }
        win.style.top = px(top.max(b.margin));
        win.style.left = px(left.max(b.margin));
    }

    pub fn clamp_window_into_view(&mut self, id: &str) {
        let Some(index) = self.windows.iter().position(|win| win.id == id) else {
            return;
        };
        let snapshot = (
            self.windows[index].restore_snap_on_desktop,
            self.windows[index].snap_layout.clone(),
            self.windows[index].is_maximized,
            self.windows[index].has_class("gb-window-sheet"),
        );
        if self.snap_mode_available() {
            if snapshot.0 {
                self.base_clamp(id);
                let saved = self
                    .win_mut(id)
                    .and_then(|win| win.floating_state.take());
                if let Some(win) = self.win_mut(id) {
                    Self::restore_floating_state(win, saved);
                    win.restore_snap_on_desktop = false;
                    win.floating_state = None;
                }
            } else if snapshot.1.is_some()
                && !snapshot.2
                && !snapshot.3
                && self.snap_inside_workspace(id)
            {
                return;
            }
        }
        self.base_clamp(id);
    }

    pub fn toggle_maximize(&mut self, id: &str) {
        let Some(index) = self.windows.iter().position(|win| win.id == id) else {
            return;
        };
        if self.windows[index].no_maximize {
            return;
        }
        if self.windows[index].is_maximized {
            let previous = self.windows[index].previous_state.clone().unwrap_or_default();
            let win = &mut self.windows[index];
            win.style.width = previous.width;
            win.style.height = previous.height;
            win.style.top = previous.top;
            win.style.left = previous.left;
            win.style.border_radius = previous.border_radius;
            win.classes.remove("window-maximized-target");
            win.is_maximized = false;
            self.clamp_window_into_view(id);
        } else {
            let win = &mut self.windows[index];
            win.previous_state = Some(Style {
                width: win.style.width.clone(),
                height: win.style.height.clone(),
                top: win.style.top.clone(),
                left: win.style.left.clone(),
                border_radius: win.style.border_radius.clone(),
                ..Style::default()
            });
            win.style.width = "100%".into();
            win.style.height = "100%".into();
            win.style.top = "0".into();
            win.style.left = "0".into();
            win.style.border_radius = "0".into();
            win.classes.insert("window-maximized-target".into());
            win.is_maximized = true;
        }
        self.active_window_id = Some(id.to_string());
    }

    pub fn toggle_minimize(&mut self, id: &str) {
        let Some(index) = self.windows.iter().position(|win| win.id == id) else {
            return;
        };
        let win = &mut self.windows[index];
        if win.is_minimized {
            win.is_minimized = false;
        } else {
            win.is_minimized = true;
        }
    }
}
