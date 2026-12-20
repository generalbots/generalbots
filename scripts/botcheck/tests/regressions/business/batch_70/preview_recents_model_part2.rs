use super::*;

impl PreviewRecents {
    pub fn open_file(
        &mut self,
        conversation: &str,
        path: &str,
        files: Option<&[String]>,
        bytes: Result<&[u8], u16>,
    ) {
        let opts = PreparedOptions::default();
        self.reset_state(conversation, path, files, opts);
        match bytes {
            Ok(value) => {
                let signature = format!(
                    "sig:{}",
                    value
                        .iter()
                        .map(|byte| byte.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                );
                self.body_scroll_top = self.state.restore_scroll;
                self.state.restore_scroll = 0;
                self.record(&signature);
                self.status = "Updated · watching for changes".to_string();
            }
            Err(status) => self.handle_fail(status),
        }
    }

    fn handle_fail(&mut self, status: u16) {
        let missing = self.mark_missing(status);
        if missing {
            self.status = "This recent file is no longer available. Remove it from Recent previews or choose another item.".to_string();
        } else {
            self.status = format!("Preview failed: HTTP {status}");
        }
    }

    fn mark_missing(&mut self, status: u16) -> bool {
        if status != 404 {
            return false;
        }
        self.ensure_scope();
        let (origin, file_id) = match self.identity() {
            Some(value) => value,
            None => return false,
        };
        let index = match self.find_index(&origin, &file_id) {
            Some(value) => value,
            None => return false,
        };
        if let Some(entry) = self.entries.get_mut(index) {
            entry.available = false;
            entry.updated = false;
        }
        self.save();
        self.render_list();
        true
    }

    pub fn background_poll_404(&mut self) {
        self.fetch_urls
            .push(format!("/api/agent/vm/file?conversation={}&path={}", self.state.conversation, self.state.path));
        self.mark_missing(404);
    }

    pub fn set_zoom(&mut self, zoom: f64, fit: bool) {
        self.state.fit = fit;
        let clamped = zoom.max(0.25).min(4.0);
        self.state.zoom = clamped;
    }

    pub fn open_entry(&mut self, index: usize) {
        let entry = match self.entries.get(index) {
            Some(value) => value.clone(),
            None => return,
        };
        self.close_panel(false);
        let opts = PreparedOptions::from_options(
            Some(entry.zoom),
            Some(entry.fit),
            Some(entry.scroll_top),
        );
        let files = if entry.files.is_empty() {
            None
        } else {
            Some(entry.files.clone())
        };
        self.reset_state(
            &entry.conversation,
            &entry.path,
            files.as_deref(),
            opts,
        );
        let signature = "sig:1,2,3".to_string();
        self.body_scroll_top = self.state.restore_scroll;
        self.state.restore_scroll = 0;
        self.record(&signature);
        self.status.clear();
    }

    pub fn origin_index(&self, origin: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.origin == origin)
    }

    pub fn remove_at(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        self.entries.remove(index);
        self.save();
        self.render_list();
        self.status = "Removed from recent previews.".to_string();
        self.focus = if self.entries.is_empty() {
            "toggle".to_string()
        } else {
            "open:0".to_string()
        };
    }

    pub fn clear_history(&mut self) {
        self.ensure_scope();
        self.entries.clear();
        self.save();
        self.render_list();
        self.status = "Recent previews cleared. Files were not deleted.".to_string();
    }

    pub fn emit_session_ready(&mut self) {
        self.active_scope = None;
        self.ensure_scope();
        self.render_list();
    }

    pub fn render_list(&mut self) {
        self.ensure_scope();
        if self.entries.is_empty() {
            self.list_text = "No recent previews yet.".to_string();
            return;
        }
        let mut parts = Vec::new();
        for entry in &self.entries {
            let source_label = if entry.source == "drive" {
                "Drive".to_string()
            } else if entry.conversation.is_empty() {
                "Chat".to_string()
            } else {
                format!("Chat · {}", entry.conversation)
            };
            let badge = if !entry.available {
                "Missing"
            } else if entry.updated {
                "Updated version"
            } else {
                ""
            };
            parts.push(format!(
                "{} {} {} {} {}",
                entry.name, source_label, entry.location, "just now", badge
            ));
        }
        self.list_text = parts.join(" | ");
    }

    pub fn toggle_panel(&mut self) {
        if !self.panel_hidden {
            self.close_panel(true);
            return;
        }
        self.ensure_scope();
        self.render_list();
        self.panel_trigger = "toggle".to_string();
        self.panel_hidden = false;
        self.toggle_expanded = true;
        self.focus = if self.entries.is_empty() {
            "toggle".to_string()
        } else {
            "open:0".to_string()
        };
    }

    pub fn close_panel(&mut self, restore_focus: bool) {
        self.panel_hidden = true;
        self.toggle_expanded = false;
        if restore_focus && self.panel_trigger == "toggle" {
            self.focus = "toggle".to_string();
        }
    }

    pub fn key_list(&mut self, key: &str) {
        if self.entries.is_empty() {
            return;
        }
        let last = self.entries.len() - 1;
        let current = self
            .focus
            .strip_prefix("open:")
            .and_then(|value| value.parse::<usize>().ok());
        let next = match key {
            "ArrowDown" => current.map_or(0, |index| (index + 1).min(last)),
            "ArrowUp" => current.map_or(0, |index| index.saturating_sub(1)),
            "Home" => 0,
            "End" => last,
            _ => return,
        };
        self.focus = format!("open:{next}");
    }

    pub fn emit_escape(&mut self) {
        if !self.panel_hidden {
            self.close_panel(true);
        }
        // The panel consumes Escape before the preview close handler runs.
    }
}
