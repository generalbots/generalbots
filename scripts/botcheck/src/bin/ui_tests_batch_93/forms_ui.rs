use std::collections::BTreeMap;

use super::forms_state::{focus_move, uid, FocusResult};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiNode {
    pub tag_name: String,
    pub class_name: String,
    pub attrs: BTreeMap<String, String>,
    pub text_content: String,
    pub placeholder: String,
    pub value: String,
    pub children: Vec<UiNode>,
}

impl UiNode {
    pub fn new(tag: &str, class_name: &str) -> Self {
        Self {
            tag_name: tag.to_uppercase(),
            class_name: class_name.to_string(),
            attrs: BTreeMap::new(),
            text_content: String::new(),
            placeholder: String::new(),
            value: String::new(),
            children: Vec::new(),
        }
    }

    pub fn set_attribute(&mut self, name: &str, value: &str) {
        self.attrs.insert(name.to_string(), value.to_string());
    }

    pub fn get_attribute(&self, name: &str) -> Option<String> {
        self.attrs.get(name).cloned()
    }
}

pub fn dialog_el(tag: &str, class_name: &str) -> UiNode {
    UiNode::new(tag, class_name)
}

pub fn dialog_i18n(node: &mut UiNode, key: &str, fallback: &str) {
    node.set_attribute("data-i18n", key);
    node.text_content = fallback.to_string();
}

pub fn dialog_button(key: &str, fallback: &str, primary: bool) -> UiNode {
    let class_name = if primary {
        "gb-forms-btn gb-forms-btn-primary"
    } else {
        "gb-forms-btn"
    };
    let mut button = dialog_el("button", class_name);
    button.set_attribute("type", "button");
    dialog_i18n(&mut button, key, fallback);
    button
}

pub fn dialog_input(tag: &str, key: &str, fallback: &str, value: Option<&str>) -> UiNode {
    let mut input = dialog_el(tag, "gb-forms-input");
    if tag == "textarea" {
        input.set_attribute("data-i18n-placeholder", key);
        input.placeholder = fallback.to_string();
    } else {
        input.set_attribute("type", "text");
        input.set_attribute("data-i18n-placeholder", key);
        input.placeholder = fallback.to_string();
    }
    if let Some(value) = value {
        input.value = value.to_string();
    }
    input
}

pub fn dialog_field(key: &str, fallback: &str, input: UiNode) -> UiNode {
    let mut label = dialog_el("label", "gb-forms-field");
    dialog_i18n(&mut label, key, fallback);
    label.children.push(input);
    label
}

#[derive(Clone, Copy, Debug)]
pub struct ShellOptions {
    pub title_key: &'static str,
    pub title_fallback: &'static str,
    pub preview: bool,
}

pub struct DialogShell {
    pub root: UiNode,
    pub heading: UiNode,
    pub status: UiNode,
    pub backdrop_parent: Option<&'static str>,
    pub body_buttons: Vec<String>,
    pub close_button_id: String,
    pub active_element: Option<String>,
    pub keydown_count: usize,
    pub local_note_count: usize,
    pub preview_note_count: usize,
}

impl DialogShell {
    pub fn new(options: ShellOptions) -> Self {
        let title_id = uid("gb-forms-title", true);
        let mut root = UiNode::new("div", "gb-forms-dialog");
        root.set_attribute("role", "dialog");
        root.set_attribute("aria-modal", "true");
        root.set_attribute("aria-labelledby", &title_id);
        let mut heading = UiNode::new("h3", "gb-forms-dialog-title");
        heading.attrs.insert("id".to_string(), title_id);
        heading.set_attribute("data-i18n", options.title_key);
        heading.text_content = options.title_fallback.to_string();
        let mut status = UiNode::new("div", "gb-forms-status");
        status.set_attribute("role", "status");
        status.set_attribute("aria-live", "polite");
        status.set_attribute("id", "docs-forms-dialog-status");
        let close_button_id = "docs-forms-close".to_string();
        Self {
            root,
            heading,
            status,
            backdrop_parent: Some("body"),
            body_buttons: Vec::new(),
            close_button_id,
            active_element: None,
            keydown_count: 1,
            local_note_count: 1,
            preview_note_count: if options.preview { 1 } else { 0 },
        }
    }

    pub fn append_body_button(&mut self, id: &str) {
        self.body_buttons.push(id.to_string());
    }

    pub fn all_buttons(&self) -> Vec<String> {
        let mut buttons = self.body_buttons.clone();
        buttons.push(self.close_button_id.clone());
        buttons
    }

    pub fn keydown(&mut self, key: &str, shift: bool) {
        let buttons = self.all_buttons();
        let refs: Vec<&str> = buttons.iter().map(String::as_str).collect();
        let current = match &self.active_element {
            Some(value) => value.clone(),
            None => String::new(),
        };
        match focus_move(&refs, &current, key, shift) {
            FocusResult::Close => {
                self.backdrop_parent = None;
            }
            FocusResult::Focus { key: next_key, .. } => {
                self.active_element = Some(next_key);
            }
            FocusResult::None => {}
        }
    }
}

pub struct TemplatesGallery {
    pub cards: Vec<String>,
    pub backdrop_parent: Option<&'static str>,
}

pub fn open_templates_dialog() -> TemplatesGallery {
    TemplatesGallery {
        cards: vec![
            "blank".to_string(),
            "letter".to_string(),
            "meeting".to_string(),
            "report".to_string(),
            "invoice".to_string(),
        ],
        backdrop_parent: Some("body"),
    }
}

impl TemplatesGallery {
    pub fn close(&mut self) {
        self.cards.clear();
        self.backdrop_parent = None;
    }
}

pub struct BootModel {
    pub ready_state: &'static str,
    pub enabled: bool,
    pub listeners: BTreeMap<String, usize>,
    pub toggle_aria_pressed: String,
    pub dialogs: BTreeMap<String, String>,
    pub opened: Option<String>,
}

impl BootModel {
    pub fn new(enabled: bool, ready_state: &'static str) -> Self {
        Self {
            ready_state,
            enabled,
            listeners: BTreeMap::new(),
            toggle_aria_pressed: String::new(),
            dialogs: BTreeMap::new(),
            opened: None,
        }
    }

    pub fn listener_count(&self, name: &str) -> usize {
        match self.listeners.get(name) {
            Some(count) => *count,
            None => 0,
        }
    }

    pub fn add_listener(&mut self, name: &str) {
        let count = self.listener_count(name);
        self.listeners.insert(name.to_string(), count + 1);
    }

    pub fn dom_content_loaded(&mut self) {
        if self.ready_state == "loading" {
            self.ready_state = "interactive";
            self.toggle_aria_pressed = if self.enabled { "true" } else { "false" }.to_string();
            self.add_listener("click");
            self.add_listener("beforeinput");
            self.add_listener("paste");
        }
    }

    pub fn set_dialog_handler(&mut self, open_name: &str, action: &str) {
        self.dialogs
            .insert(open_name.to_string(), action.to_string());
    }

    pub fn click_trigger(&mut self, action: &str) -> Option<String> {
        if self.listener_count("click") == 0 {
            return None;
        }
        let open_name = expected_dialog(action)?;
        let opened = self.dialogs.get(open_name).cloned();
        self.opened = opened.clone();
        opened
    }
}

pub fn expected_dialog(action: &str) -> Option<&'static str> {
    match action {
        "templates" => Some("openTemplates"),
        "controls" => Some("openControls"),
        "merge" => Some("openMerge"),
        "sign" => Some("openSign"),
        "protect" => Some("openProtect"),
        _ => None,
    }
}
