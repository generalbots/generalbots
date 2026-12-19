//! Rust port of the GBModal/GBToasts shared-UI test (3422 member) from
//! botui/ui/suite/tests/3422_3423_shared_ui_test.js.
//!
//! The JS test drives js/gb-modal.js through the tiny DOM shim. This port
//! models the dialog lifecycle directly: promise results, callbacks, focus
//! trap, Escape/Enter handling, pending busy/disabled state and focus restore.
//! It also checks the shared locale keys and the shipped source contracts.


#[derive(Clone, Debug, PartialEq)]
pub(super) enum ModalResult {
    Bool(bool),
    Prompt(Option<String>),
    Undefined,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Callback {
    Yes,
    No,
    PromptOk(Option<String>),
    AlertOk,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Confirm,
    Prompt,
    Alert,
}

#[derive(Clone, Debug)]
pub(super) struct Dialog {
    pub(super) id: usize,
    pub(super) kind: Kind,
    pub(super) message: String,
    pub(super) title: String,
    pub(super) default_value: String,
    pub(super) destructive: bool,
    pub(super) restore_focus: bool,
    pub(super) on_yes: bool,
    pub(super) on_no: bool,
    pub(super) on_ok: bool,
    pub(super) previous_focus: Option<String>,
    pub(super) input_value: String,
    pub(super) settled: bool,
    pub(super) root_busy: bool,
    pub(super) accept_disabled: bool,
    pub(super) cancel_disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RemovalSnapshot {
    pub(super) accept_disabled: bool,
    pub(super) cancel_disabled: bool,
    pub(super) busy: bool,
}

#[derive(Default)]
pub(super) struct Engine {
    pub(super) active: Option<Dialog>,
    pub(super) callbacks: Vec<Callback>,
    pub(super) active_element: Option<String>,
    pub(super) next_id: usize,
    pub(super) native_confirm: usize,
    pub(super) native_prompt: usize,
    pub(super) removals: Vec<RemovalSnapshot>,
    pub(super) last_busy: Option<bool>,
    pub(super) last_result: Option<ModalResult>,
}

impl Engine {
    pub(super) fn focus(&mut self, role: &str) {
        self.active_element = Some(role.to_string());
    }

    pub(super) fn cancel_role(&self) -> String {
        format!("cancel-{}", self.active.as_ref().map(|d| d.id).unwrap_or(0))
    }

    pub(super) fn accept_role(&self) -> String {
        format!("accept-{}", self.active.as_ref().map(|d| d.id).unwrap_or(0))
    }

    pub(super) fn input_role(&self) -> String {
        format!("input-{}", self.active.as_ref().map(|d| d.id).unwrap_or(0))
    }

    pub(super) fn root_role(&self) -> String {
        format!("root-{}", self.active.as_ref().map(|d| d.id).unwrap_or(0))
    }

    pub(super) fn open(
        &mut self,
        kind: Kind,
        message: &str,
        title: &str,
        default_value: &str,
        destructive: bool,
        on_yes: bool,
        on_no: bool,
        on_ok: bool,
    ) -> usize {
        self.next_id += 1;
        let id = self.next_id;
        let dialog = Dialog {
            id,
            kind,
            message: message.to_string(),
            title: title.to_string(),
            default_value: default_value.to_string(),
            destructive,
            restore_focus: true,
            on_yes,
            on_no,
            on_ok,
            previous_focus: self.active_element.clone(),
            input_value: default_value.to_string(),
            settled: false,
            root_busy: false,
            accept_disabled: false,
            cancel_disabled: false,
        };
        self.active = Some(dialog);
        let initial = match kind {
            Kind::Prompt => self.input_role(),
            _ if destructive && kind != Kind::Alert => self.cancel_role(),
            _ => self.accept_role(),
        };
        self.active_element = Some(initial);
        id
    }

    pub(super) fn confirm(&mut self, message: &str, on_yes: bool, on_no: bool) -> usize {
        self.open(Kind::Confirm, message, "Confirm Action", "", true, on_yes, on_no, false)
    }

    pub(super) fn prompt(&mut self, message: &str, default_value: &str, on_ok: bool) -> usize {
        self.open(Kind::Prompt, message, "Input", default_value, false, false, false, on_ok)
    }

    pub(super) fn alert(&mut self, message: &str) -> usize {
        self.open(Kind::Alert, message, "Alert", "", false, false, false, false)
    }

    pub(super) fn has_cancel(&self) -> bool {
        match &self.active {
            Some(dialog) => dialog.kind != Kind::Alert,
            None => false,
        }
    }

    pub(super) fn inner_html(&self) -> String {
        let dialog = match &self.active {
            Some(value) => value,
            None => return String::new(),
        };
        let input = if dialog.kind == Kind::Prompt {
            format!(
                "<input class=\"gb-modal-input\" data-gb-modal-input value=\"{}\" />",
                esc_attr(&dialog.default_value)
            )
        } else {
            String::new()
        };
        let cancel = if dialog.kind == Kind::Alert {
            String::new()
        } else {
            "<button class=\"gb-modal-btn\" data-gb-modal-cancel>Cancel</button>".to_string()
        };
        format!(
            "<div class=\"gb-modal\" role=\"dialog\" aria-modal=\"true\">{input}{cancel}<button class=\"gb-modal-btn primary\" data-gb-modal-accept>OK</button></div>"
        )
    }

    pub(super) fn set_input(&mut self, value: &str) {
        if let Some(dialog) = self.active.as_mut() {
            dialog.input_value = value.to_string();
        }
    }

    pub(super) fn accept(&mut self) {
        let dialog = match self.active.as_ref() {
            Some(value) => value.clone(),
            None => return,
        };
        if dialog.settled {
            return;
        }
        let result = match dialog.kind {
            Kind::Prompt => {
                let value = dialog.input_value.trim().to_string();
                ModalResult::Prompt(if value.is_empty() { None } else { Some(value) })
            }
            Kind::Alert => ModalResult::Undefined,
            Kind::Confirm => ModalResult::Bool(true),
        };
        self.settle(result);
    }

    pub(super) fn cancel(&mut self) {
        let dialog = match self.active.as_ref() {
            Some(value) => value.clone(),
            None => return,
        };
        if dialog.settled {
            return;
        }
        let result = match dialog.kind {
            Kind::Alert => ModalResult::Undefined,
            Kind::Prompt => ModalResult::Prompt(None),
            Kind::Confirm => ModalResult::Bool(false),
        };
        self.settle(result);
    }

    pub(super) fn settle(&mut self, result: ModalResult) {
        let mut dialog = match self.active.take() {
            Some(value) => value,
            None => return,
        };
        if dialog.settled {
            self.active = Some(dialog);
            return;
        }
        dialog.settled = true;
        dialog.root_busy = true;
        dialog.accept_disabled = true;
        if dialog.kind != Kind::Alert {
            dialog.cancel_disabled = true;
        }
        self.last_busy = Some(true);
        self.last_result = Some(result.clone());
        self.removals.push(RemovalSnapshot {
            accept_disabled: dialog.accept_disabled,
            cancel_disabled: dialog.cancel_disabled,
            busy: dialog.root_busy,
        });
        match (&result, dialog.kind) {
            (ModalResult::Bool(true), Kind::Confirm) if dialog.on_yes => self.callbacks.push(Callback::Yes),
            (ModalResult::Bool(false), Kind::Confirm) if dialog.on_no => self.callbacks.push(Callback::No),
            (ModalResult::Prompt(value), Kind::Prompt) if dialog.on_ok => {
                self.callbacks.push(Callback::PromptOk(value.clone()))
            }
            (ModalResult::Undefined, Kind::Alert) if dialog.on_ok => self.callbacks.push(Callback::AlertOk),
            _ => {}
        }
        if dialog.restore_focus {
            if let Some(previous) = dialog.previous_focus.clone() {
                self.active_element = Some(previous);
            }
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.active.is_some()
    }

    pub(super) fn press(&mut self, target: &str, key: &str, shift: bool) {
        if self.active.is_none() {
            return;
        }
        if key == "Escape" {
            self.cancel();
            return;
        }
        if key == "Enter" {
            if target.starts_with("accept") || target.starts_with("cancel") {
                return;
            }
            self.accept();
            return;
        }
        if key != "Tab" {
            return;
        }
        let (kind, id) = match self.active.as_ref() {
            Some(dialog) => (dialog.kind, dialog.id),
            None => return,
        };
        let mut items = Vec::new();
        if kind != Kind::Alert {
            items.push(format!("cancel-{id}"));
        }
        if kind == Kind::Prompt {
            items.push(format!("input-{id}"));
        }
        items.push(format!("accept-{id}"));
        if items.is_empty() {
            return;
        }
        let first = items[0].clone();
        let last = items[items.len() - 1].clone();
        if shift && (target == first.as_str() || !items.iter().any(|item| item.as_str() == target)) {
            self.active_element = Some(last);
        } else if !shift && (target == last.as_str() || !items.iter().any(|item| item.as_str() == target)) {
            self.active_element = Some(first);
        }
    }

    pub(super) fn focus_is(&self, role: &str) -> bool {
        match (&self.active_element, &self.active) {
            (Some(focus), Some(dialog)) => {
                focus == &format!("{role}-{}", dialog.id) || focus.as_str() == role
            }
            (Some(focus), None) => focus == role,
            _ => false,
        }
    }
}

pub(super) fn esc_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn role_for(engine: &Engine, role: &str) -> String {
    match role {
        "root" => engine.root_role(),
        "input" => engine.input_role(),
        _ => role.to_string(),
    }
}

