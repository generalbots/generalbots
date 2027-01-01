use super::*;

impl Fixture {
    pub(super) fn render(&mut self) {
        let panel = self.panel;
        let btn = self.btn;
        let state = self.get_state();
        if self.doc.by_id("chatControlsBtn").is_some() {
            if self.doc.query(btn, ".chat-controls-label").is_none() {
                let label = self.doc.create_element("span");
                self.doc.set_class_name(label, "chat-controls-label");
                self.doc.append_child(btn, label);
            }
            if let Some(label) = self.doc.query(btn, ".chat-controls-label") {
                self.doc.set_text(label, "Options");
            }
            if self.doc.query(btn, ".chat-controls-summary").is_none() {
                let summary = self.doc.create_element("span");
                self.doc.set_class_name(summary, "chat-controls-summary");
                self.doc.append_child(btn, summary);
            }
            let mut parts = Vec::new();
            if state.web {
                parts.push("Web");
            }
            if state.agent {
                parts.push("Agent");
            }
            if state.app_automation {
                parts.push("Live");
            }
            let active = parts.join(" · ");
            if let Some(summary) = self.doc.query(btn, ".chat-controls-summary") {
                self.doc.set_text(summary, &active);
                self.doc.set_hidden(summary, active.is_empty());
            }
            let title = if active.is_empty() {
                "Chat controls: Options".to_string()
            } else {
                format!("Chat controls: {active}")
            };
            self.doc.set_attr(btn, "title", &title);
            let label = if active.is_empty() {
                "Chat controls — Options".to_string()
            } else {
                format!("Chat controls — Options: {active}")
            };
            self.doc.set_attr(btn, "aria-label", &label);
            let expanded = if self.doc.nodes[panel].hidden { "false" } else { "true" };
            self.doc.set_attr(btn, "aria-expanded", expanded);
            self.doc.set_attr(btn, "aria-controls", "chatControlsPanel");
            self.doc.toggle_class(btn, "has-agent", Some(state.agent));
            if let Some(badge) = self.doc.query(btn, ".chat-controls-badge") {
                if let Some(parent) = self.doc.parent(badge) {
                    self.doc.remove_child(parent, badge);
                }
            }
        }
        if self.doc.by_id("chatControlsPanel").is_none() {
            return;
        }
        self.ensure_structure();
        self.render_model();
        if let Some(web) = self.doc.query(panel, "#cc-web") {
            self.doc.nodes[web].checked = state.web;
        }
        if let Some(agent) = self.doc.query(panel, "#cc-agent") {
            self.doc.nodes[agent].checked = state.agent;
        }
        if let Some(app) = self.doc.query(panel, "#cc-app") {
            self.doc.nodes[app].checked = state.app_automation;
            self.doc.nodes[app].disabled = !state.agent;
            let row = self.doc.closest(app, ".chat-controls-row");
            if let Some(row) = row {
                if let Some(hint) = self.doc.query(row, "small") {
                    let text = if state.agent {
                        "Generate in apps (docs/canvas) via UI hints"
                    } else {
                        "Requires Agent (VM) — disabled while the VM is off"
                    };
                    self.doc.set_text(hint, text);
                }
            }
        }
        if let Some(media) = self.doc.query(panel, "#cc-media") {
            self.doc.nodes[media].value = state.media_type;
        }
    }

    pub(super) fn set_sheet(&mut self, open: bool) {
        let panel = self.panel;
        let small = open && self.is_sheet();
        self.doc.toggle_class(panel, "is-sheet", Some(small));
        if small {
            self.doc.set_attr(panel, "aria-modal", "true");
        } else {
            self.doc.remove_attr(panel, "aria-modal");
        }
        if let Some(scrim) = self.scrim {
            self.doc.set_hidden(scrim, !small);
        }
    }

    pub(super) fn register(&mut self, on: bool) {
        let panel = self.panel;
        if on {
            if !self.keyboard_overlays.contains(&panel) {
                self.keyboard_overlays.push(panel);
            }
        } else {
            self.keyboard_overlays.retain(|&node| node != panel);
        }
    }

    pub(super) fn close_panel(&mut self, return_focus: bool) {
        let panel = self.panel;
        let btn = self.btn;
        self.doc.set_hidden(panel, true);
        self.set_sheet(false);
        self.register(false);
        self.doc.set_attr(btn, "aria-expanded", "false");
        if return_focus {
            self.doc.focus(btn);
        }
    }

    pub(super) fn focus_current(&mut self) {
        let panel = self.panel;
        let boxes = self.doc.query_all(panel, r#"input[type="checkbox"]"#);
        for node in boxes {
            if self.doc.nodes[node].checked && !self.doc.nodes[node].disabled {
                self.doc.focus(node);
                return;
            }
        }
        let target = self
            .doc
            .query(panel, "#cc-media")
            .or_else(|| self.doc.query(panel, "#cc-model-change"))
            .or_else(|| focusable(&self.doc, panel).first().copied());
        if let Some(node) = target {
            self.doc.focus(node);
        }
    }

    pub(super) fn open_panel(&mut self, from_keyboard: bool) {
        let panel = self.panel;
        let btn = self.btn;
        if !self.doc.nodes[panel].hidden {
            return;
        }
        self.ensure_structure();
        self.render();
        self.doc.set_hidden(panel, false);
        self.doc.set_attr(btn, "aria-expanded", "true");
        self.register(true);
        self.set_sheet(true);
        if from_keyboard || self.is_sheet() {
            self.focus_current();
        }
    }

    pub(super) fn toggle_panel(&mut self, from_keyboard: bool) {
        let panel = self.panel;
        if self.doc.nodes[panel].hidden {
            self.open_panel(from_keyboard);
        } else {
            self.close_panel(true);
        }
    }

    pub(super) fn open_keyboard(&mut self) {
        self.toggle_panel(true);
    }

    pub(super) fn owns_focus(&self, target: usize) -> bool {
        let panel = self.panel;
        let btn = self.btn;
        if self.doc.nodes[panel].hidden {
            return false;
        }
        if self.doc.contains(panel, target)
            || target == btn
            || self.doc.contains(btn, target)
        {
            return true;
        }
        if let Some(active) = self.doc.active_element {
            return self.doc.contains(panel, active)
                || active == btn
                || self.doc.contains(btn, active);
        }
        false
    }

    pub(super) fn key_escape(&mut self, target: usize) -> bool {
        let panel = self.panel;
        if self.doc.nodes[panel].hidden {
            return false;
        }
        if !self.owns_focus(target) {
            return false;
        }
        self.close_panel(true);
        true
    }

    pub(super) fn nested_overlay(&self, target: usize) -> bool {
        self.doc.closest(target, "#gbParityUsageDrawer").is_some()
            || self.doc.closest(target, ".gb-parity-model-menu").is_some()
            || self.doc.closest(target, "[aria-modal='true']").is_some()
    }

    pub(super) fn document_click(&mut self, target: usize) {
        let panel = self.panel;
        let btn = self.btn;
        if self.doc.nodes[panel].hidden {
            return;
        }
        if self.doc.contains(panel, target) || self.doc.contains(btn, target) {
            return;
        }
        if self.nested_overlay(target) {
            return;
        }
        self.close_panel(false);
    }

    pub(super) fn key_tab(&mut self, target: usize, shift: bool) -> bool {
        let panel = self.panel;
        if self.doc.nodes[panel].hidden || !self.is_sheet() {
            return false;
        }
        let items = focusable(&self.doc, panel);
        if items.is_empty() {
            return false;
        }
        let active = self.doc.active_element.unwrap_or(usize::MAX);
        let at = items.iter().position(|&node| node == active);
        if shift && at.map_or(true, |index| index == 0) {
            self.doc.focus(*items.last().unwrap_or(&target));
            return true;
        }
        if !shift && at.map_or(true, |index| index == items.len() - 1) {
            self.doc.focus(items[0]);
            return true;
        }
        false
    }

    pub(super) fn panel_key_enter(&mut self, target: usize) -> bool {
        let tag = self.doc.tag(target).to_ascii_uppercase();
        if matches!(tag.as_str(), "BUTTON" | "A" | "SELECT" | "TEXTAREA") {
            return false;
        }
        true
    }

    pub(super) fn change_control(&mut self, id: &str, checked: bool) {
        let panel = self.panel;
        let Some(node) = self.doc.query(panel, &format!("#{id}")) else {
            assert!(false, "control exists: {id}");
            return;
        };
        self.doc.nodes[node].checked = checked;
        if id == "cc-app" {
            if !self.get_state().agent {
                self.doc.nodes[node].checked = false;
                return;
            }
            self.set_state(Patch {
                app_automation: Some(checked),
                ..Patch::default()
            });
        } else if id == "cc-web" {
            self.set_state(Patch {
                web: Some(checked),
                ..Patch::default()
            });
        } else if id == "cc-agent" {
            self.set_state(Patch {
                agent: Some(checked),
                ..Patch::default()
            });
        }
    }

    pub(super) fn click_model_change(&mut self) {
        let panel = self.panel;
        let picker = self
            .doc
            .doc_query(".gb-parity-model-btn")
            .or_else(|| self.doc.by_id("modelPicker"));
        self.close_panel(false);
        if let Some(picker) = picker {
            self.doc.focus(picker);
            if self.doc.tag(picker) == "button" {
                self.doc.click_node(picker);
            }
        }
        let _ = panel;
    }
}
