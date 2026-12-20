use super::{describe, state_for, text_of};

#[derive(Clone, Debug)]
pub(super) struct SenderInput {
    pub(super) loading: bool,
    pub(super) error: Option<String>,
    pub(super) load_failed: bool,
    pub(super) accounts: Vec<String>,
    pub(super) selected: String,
}

pub(super) fn sender_state(input: &SenderInput) -> super::State {
    if input.loading {
        return state_for("loading");
    }
    if input.load_failed || input.error.as_deref() == Some("true") {
        return state_for("load_failed");
    }
    if let Some(error) = &input.error {
        return describe(error);
    }
    if input.accounts.is_empty() {
        return state_for("missing_sender");
    }
    if input.selected.is_empty() {
        return state_for("account_not_selected");
    }
    super::State {
        code: "ready".to_string(),
        tone: "status".to_string(),
        message: String::new(),
        detail: String::new(),
        action: "none".to_string(),
        action_label: String::new(),
    }
}

#[derive(Clone, Debug)]
pub(super) struct Button {
    pub(super) text: String,
    pub(super) action: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Region {
    pub(super) text: String,
    pub(super) children: Vec<Button>,
}

impl Region {
    pub(super) fn set_text(&mut self, value: &str) {
        self.text = value.to_string();
        self.children.clear();
    }
}

fn action_button(s: &super::State) -> Option<Button> {
    if s.action == "none" || s.action_label.is_empty() {
        return None;
    }
    Some(Button {
        text: s.action_label.clone(),
        action: s.action.clone(),
    })
}

pub(super) fn apply_to(region: &mut Region, failure: &str) -> super::State {
    let s = describe(failure);
    region.set_text(&text_of(&s));
    if let Some(button) = action_button(&s) {
        region.children.push(button);
    }
    s
}

fn state_from_text(value: &str) -> Option<super::State> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    for code in [
        "missing_sender",
        "auth_expired",
        "permission",
        "load_failed",
        "server_unreachable",
        "account_not_selected",
        "unknown",
    ] {
        let s = state_for(code);
        let full = text_of(&s);
        if text == s.message.as_str() || text == full.as_str() {
            return Some(s);
        }
    }
    None
}

pub(super) fn decorate_status_region(region: &mut Region) {
    if region.children.iter().any(|button| !button.action.is_empty()) {
        return;
    }
    if let Some(s) = state_from_text(&region.text) {
        if let Some(button) = action_button(&s) {
            region.children.push(button);
        }
    }
}
