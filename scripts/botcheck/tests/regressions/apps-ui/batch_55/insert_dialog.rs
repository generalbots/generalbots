use crate::apps_ui::batch_55::folder_root::insert_url::normalize_url;
use crate::apps_ui::batch_55::folder_root::insert_world::{CancelOutcome, KeyOutcome, NodeId, World};

impl World {
    pub fn open(&mut self, kind: &str) -> bool {
        let kind = if kind == "image" { "image" } else { "link" };
        if self.active_kind.is_some() {
            if self.active_kind.as_deref() == Some(kind) {
                if let Some(url) = self.url {
                    self.focus(url);
                }
                return true;
            }
            self.close(false);
        }
        let selected_text = if kind == "link" && !self.selection_collapsed {
            self.selection_text.clone()
        } else {
            String::new()
        };
        self.ensure_style();
        if let Some(stale) = self.get_id("mail-insert-dialog") {
            self.remove_from_parent(stale);
        }
        let layer = self.new_node("div");
        self.set_attr(layer, "id", "mail-insert-dialog");
        self.set_attr(layer, "class", "mail-insert-layer");
        self.set_attr(layer, "data-mail-insert-dialog", kind);
        let form = self.new_node("form");
        self.set_attr(form, "class", "mail-insert-card");
        self.set_attr(form, "role", "dialog");
        self.set_attr(form, "aria-modal", "true");
        self.set_attr(form, "aria-labelledby", "mail-insert-title");
        self.set_attr(form, "novalidate", "");
        let title = self.new_node("h2");
        self.set_attr(title, "class", "mail-insert-title");
        self.set_attr(title, "id", "mail-insert-title");
        self.nodes[title].text = if kind == "image" {
            "Insert image".to_string()
        } else {
            "Insert link".to_string()
        };
        self.append_child(form, title);
        let url_input = self.create_input("mail-insert-url", "url");
        self.nodes[url_input].name = "url".to_string();
        self.nodes[url_input].required = true;
        self.set_attr(url_input, "required", "");
        self.set_attr(url_input, "inputmode", "url");
        self.set_attr(url_input, "placeholder", "https://");
        self.set_attr(url_input, "aria-describedby", "mail-insert-error");
        let url_label = if kind == "image" { "Image URL" } else { "Link address" };
        let url_field = self.create_field(url_label, url_input);
        self.append_child(form, url_field);
        let text_input = self.create_input("mail-insert-text", "text");
        self.nodes[text_input].name = "text".to_string();
        self.nodes[text_input].value = selected_text;
        let text_label = if kind == "image" { "Alt text" } else { "Link label" };
        let text_field = self.create_field(text_label, text_input);
        self.append_child(form, text_field);
        let error = self.new_node("p");
        self.set_attr(error, "class", "mail-insert-error");
        self.set_attr(error, "id", "mail-insert-error");
        self.set_attr(error, "role", "status");
        self.set_attr(error, "aria-live", "polite");
        self.nodes[error].hidden = true;
        self.append_child(form, error);
        let actions = self.new_node("div");
        self.set_attr(actions, "class", "mail-insert-actions");
        let cancel = self.new_node("button");
        self.nodes[cancel].input_type = "button".to_string();
        self.set_attr(cancel, "class", "mail-insert-cancel");
        self.nodes[cancel].text = "Cancel".to_string();
        let confirm = self.new_node("button");
        self.nodes[confirm].input_type = "submit".to_string();
        self.set_attr(confirm, "class", "mail-insert-confirm");
        self.nodes[confirm].text = if kind == "image" {
            "Insert image".to_string()
        } else {
            "Insert link".to_string()
        };
        self.append_child(actions, cancel);
        self.append_child(actions, confirm);
        self.append_child(form, actions);
        self.append_child(layer, form);
        self.nodes[url_input].listeners.insert("input".to_string(), 1);
        self.nodes[form].listeners.insert("submit".to_string(), 1);
        self.nodes[cancel].listeners.insert("click".to_string(), 1);
        self.nodes[layer].listeners.insert("mousedown".to_string(), 1);
        self.nodes[form].listeners.insert("keydown".to_string(), 1);
        if !self.modal_cancel_bound {
            self.modal_cancel_bound = true;
            self.nodes[self.modal].listeners.insert("cancel".to_string(), 1);
            self.nodes[self.modal].listeners.insert("close".to_string(), 1);
        }
        self.append_child(self.modal, layer);
        self.layout(layer, form, url_input, text_input, confirm, cancel);
        self.active_kind = Some(kind.to_string());
        self.url = Some(url_input);
        self.text = Some(text_input);
        self.error = Some(error);
        self.cancel = Some(cancel);
        self.confirm = Some(confirm);
        self.layer = Some(layer);
        self.last_layer = Some(layer);
        self.focus(url_input);
        true
    }

    pub fn close(&mut self, restore_focus: bool) {
        if self.active_kind.is_none() {
            return;
        }
        let layer = self.layer.take();
        if let Some(id) = layer {
            self.remove_from_parent(id);
        }
        self.active_kind = None;
        self.url = None;
        self.text = None;
        self.error = None;
        self.cancel = None;
        self.confirm = None;
        if restore_focus {
            self.focus(self.compose_body);
        }
    }

    pub fn click_cancel(&mut self) {
        self.close(true);
    }

    pub fn show_error(&mut self, message: &str) {
        if let Some(error) = self.error {
            self.nodes[error].hidden = false;
            self.nodes[error].text = message.to_string();
        }
        if let Some(url) = self.url {
            self.set_attr(url, "aria-invalid", "true");
            self.focus(url);
        }
    }

    pub fn clear_error(&mut self) {
        if let Some(error) = self.error {
            self.nodes[error].hidden = true;
            self.nodes[error].text.clear();
        }
        if let Some(url) = self.url {
            self.set_attr(url, "aria-invalid", "false");
        }
    }

    pub fn input_url(&mut self, value: &str) {
        if let Some(url) = self.url {
            self.nodes[url].value = value.to_string();
        }
        self.clear_error();
    }

    pub fn submit(&mut self) -> bool {
        if self.active_kind.is_none() {
            return false;
        }
        let kind = self.active_kind.clone().unwrap_or_else(|| "link".to_string());
        let Some(url_id) = self.url else {
            return false;
        };
        let raw = self.nodes[url_id].value.clone();
        let Some(value) = normalize_url(&raw, &kind) else {
            self.show_error("Please enter a valid URL.");
            return true;
        };
        let had_selection = !self.selection_collapsed;
        let text_value = self
            .text
            .map(|id| self.nodes[id].value.trim().to_string())
            .unwrap_or_default();
        let node: NodeId = if kind == "image" {
            let image = self.new_node("img");
            self.set_attr(image, "src", &value);
            self.set_attr(image, "alt", &text_value);
            self.set_attr(image, "style", "max-inline-size:100%;block-size:auto;");
            self.nodes[image].style_max_width = "100%".to_string();
            image
        } else {
            let link = self.new_node("a");
            self.set_attr(link, "href", &value);
            self.set_attr(link, "target", "_blank");
            self.set_attr(link, "rel", "noopener noreferrer");
            if !had_selection {
                self.nodes[link].text = if text_value.is_empty() {
                    value.clone()
                } else {
                    text_value.clone()
                };
            }
            link
        };
        let editor = self.compose_body;
        self.append_child(editor, node);
        if had_selection && kind == "link" && !text_value.is_empty() {
            self.nodes[node].text = text_value;
        }
        self.close(true);
        true
    }

    pub fn press(&mut self, key: &str, shift: bool) -> KeyOutcome {
        if key == "Escape" {
            self.close(true);
            return KeyOutcome { default_prevented: true, stopped: true };
        }
        if key != "Tab" {
            return KeyOutcome { default_prevented: false, stopped: false };
        }
        let order: Vec<NodeId> = [self.url, self.text, self.cancel, self.confirm]
            .into_iter()
            .flatten()
            .collect();
        if order.is_empty() {
            return KeyOutcome { default_prevented: false, stopped: false };
        }
        let active_index = self
            .active
            .and_then(|active| order.iter().position(|id| *id == active));
        let index = match active_index {
            Some(index) => index,
            None => if shift { 0 } else { order.len() - 1 },
        };
        let len = order.len();
        let next = if shift { (index + len - 1) % len } else { (index + 1) % len };
        self.focus(order[next]);
        KeyOutcome { default_prevented: true, stopped: false }
    }

    pub fn dialog_cancel(&mut self) -> CancelOutcome {
        if self.active_kind.is_none() {
            return CancelOutcome { default_prevented: false, stopped: false };
        }
        self.close(true);
        CancelOutcome { default_prevented: true, stopped: true }
    }
}
