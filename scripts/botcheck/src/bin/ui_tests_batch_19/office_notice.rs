use super::office_maps::{
    classification_line, fidelity_line, patch_warning_text, reason_line, target_line, title_for,
    untouched_line, warning_entry, warning_line,
};
use super::office_outcome::{
    format_number, is_degraded, normalize, Options, Outcome, PatchWarning,
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Element {
    pub tag: String,
    pub id: String,
    pub class_name: String,
    pub text: String,
    pub hidden: bool,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<Element>,
}

impl Element {
    fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_string(),
            id: String::new(),
            class_name: String::new(),
            text: String::new(),
            hidden: false,
            attrs: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    pub(crate) fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }

    fn set_attr(&mut self, key: &str, value: &str) {
        self.attrs.insert(key.to_string(), value.to_string());
    }
}

pub struct NoticeStore {
    pub host: Element,
}

impl NoticeStore {
    pub fn new() -> Self {
        let mut host = Element::new("div");
        host.id = "officeSaveStatus".to_string();
        Self { host }
    }

    pub fn show(&mut self, input: &Value, opts: &Options) -> Outcome {
        let state = normalize(input, opts);
        self.render(&state, opts);
        state
    }

    pub fn from_headers(&mut self, headers: &BTreeMap<String, String>, opts: &Options) -> Outcome {
        let get = |name: &str| -> Option<String> {
            if let Some(value) = headers.get(name) {
                return Some(value.clone());
            }
            headers
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.clone())
        };
        let warnings = get("x-gb-passthrough-warning-codes");
        let raw_classification = get("x-gb-artifact-metadata");
        let classification = raw_classification
            .as_deref()
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .unwrap_or(Value::Null);
        let fidelity = get("x-gb-pptx-fidelity")
            .or_else(|| get("x-gb-xlsx-fidelity"))
            .or_else(|| get("x-gb-docx-fidelity"));
        let mut reason = get("x-gb-pptx-fidelity-reason")
            .or_else(|| get("x-gb-xlsx-fidelity-reason"));
        if reason.as_deref() == Some("none") {
            reason = None;
        }
        let warning_list: Vec<Value> = match warnings {
            Some(text) => text
                .split(',')
                .map(|item| Value::String(item.to_string()))
                .collect(),
            None => Vec::new(),
        };
        let mut body = serde_json::Map::new();
        body.insert("success".to_string(), Value::Bool(true));
        body.insert(
            "fidelity".to_string(),
            fidelity.map(Value::String).unwrap_or(Value::Null),
        );
        body.insert(
            "reason".to_string(),
            reason.map(Value::String).unwrap_or(Value::Null),
        );
        body.insert(
            "cells_preserved".to_string(),
            get("x-gb-cells-preserved")
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        body.insert(
            "cells_reemitted".to_string(),
            get("x-gb-cells-reemitted")
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        body.insert(
            "passthrough_warning_count".to_string(),
            get("x-gb-passthrough-warnings")
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        body.insert("warnings".to_string(), Value::Array(warning_list));
        body.insert("classification".to_string(), classification);
        body.insert("message".to_string(), Value::Null);
        let mut merged = opts.clone();
        merged.kind = Some("export".to_string());
        self.show(&Value::Object(body), &merged)
    }

    pub fn visible_text(&self) -> String {
        if self.host.hidden {
            String::new()
        } else {
            text_of(&self.host)
        }
    }

    pub fn dismiss(&mut self) {
        let dismiss_label_ok = self
            .host
            .children
            .first()
            .and_then(|head| head.children.last())
            .and_then(|button| button.attr("aria-label"))
            == Some("Dismiss save notice");
        if dismiss_label_ok {
            self.host.hidden = true;
            self.host.children.clear();
        }
    }

    fn render(&mut self, state: &Outcome, opts: &Options) {
        self.host.set_attr("role", "status");
        self.host.set_attr("data-office-save-status", "1");
        if let Some(app) = opts.app.as_deref() {
            if safe_app_id(app) {
                self.host.set_attr("data-gb-office-app", app);
            }
        }
        self.host.set_attr("aria-live", "polite");
        self.host.set_attr("aria-atomic", "true");
        let state_class = if !state.ok {
            "is-error"
        } else if is_degraded(state) {
            "is-warn"
        } else {
            "is-ok"
        };
        self.host.class_name = format!("gb-office-save {state_class}");
        self.host.children.clear();

        let mut head = Element::new("div");
        head.class_name = "gb-office-save-head".to_string();
        let mut title = Element::new("strong");
        title.text = title_for(state);
        head.children.push(title);
        let mut dismiss = Element::new("button");
        dismiss.set_attr("type", "button");
        dismiss.class_name = "gb-office-save-dismiss".to_string();
        let dismiss_label = "Dismiss save notice".to_string();
        dismiss.set_attr("aria-label", &dismiss_label);
        dismiss.set_attr("title", &dismiss_label);
        dismiss.text = "×".to_string();
        head.children.push(dismiss);
        self.host.children.push(head);

        let mut body = Element::new("div");
        body.class_name = "gb-office-save-body".to_string();
        if !state.ok {
            let failure_text = if state.reason.as_deref() == Some("not_persisted") {
                "Not saved — this presentation has no server copy yet. Your edits are kept; try again.".to_string()
            } else {
                state.message.clone().unwrap_or_else(|| {
                    "The server did not report a save outcome.".to_string()
                })
            };
            add_line(&mut body, Some(failure_text), Some("is-error"));
            if state.reason.as_deref() != Some("not_persisted") {
                add_line(&mut body, reason_line(state), Some("is-error"));
            }
            self.host.children.push(body);
            self.host.hidden = false;
            return;
        }

        add_line(&mut body, target_line(state), None);
        let classification_class = state
            .classification
            .as_ref()
            .and_then(|meta| meta.get("downgraded"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
            .then_some("is-warn");
        add_line(&mut body, classification_line(state), classification_class);
        add_line(&mut body, untouched_line(state), Some("is-warn"));
        add_line(&mut body, fidelity_line(state), None);
        add_line(
            &mut body,
            reason_line(state),
            is_degraded(state).then_some("is-warn"),
        );

        let patch_warnings: &[PatchWarning] = state
            .patch
            .as_ref()
            .map(|patch| patch.warnings.as_slice())
            .unwrap_or(&[]);
        if !patch_warnings.is_empty() {
            add_line(
                &mut body,
                Some("Changes that could not be preserved:".to_string()),
                Some("is-warn"),
            );
            for warning in patch_warnings {
                add_line(&mut body, patch_warning_text(warning), Some("is-warn"));
            }
        }
        if let Some(preserved) = state.preserved {
            add_line(
                &mut body,
                Some(format!(
                    "Cells kept byte-identical: {}",
                    format_number(preserved)
                )),
                None,
            );
        }
        if let Some(reemitted) = state.reemitted {
            add_line(
                &mut body,
                Some(format!("Cells re-emitted: {}", format_number(reemitted))),
                None,
            );
        }
        let listed = state.warnings.len().min(4);
        let remaining = state.warning_count - patch_warnings.len() as i64 - listed as i64;
        for code in state.warnings.iter().take(4) {
            let text = match warning_entry(code) {
                Some(entry) => entry.1.to_string(),
                None => format!("Warning: {code}"),
            };
            add_line(&mut body, Some(text), Some("is-warn"));
        }
        if remaining > 0 {
            add_line(
                &mut body,
                Some(format!("and {remaining} more warning(s)")),
                Some("is-warn"),
            );
        }
        add_line(&mut body, warning_line(state), Some("is-warn"));
        if let Some(message) = state.message.as_ref() {
            if !message.is_empty() {
                add_line(&mut body, Some(message.clone()), None);
            }
        }
        self.host.children.push(body);
        self.host.hidden = false;
    }
}

fn text_of(node: &Element) -> String {
    let mut parts = vec![node.text.clone()];
    for child in &node.children {
        parts.push(text_of(child));
    }
    parts.join(" ")
}

fn add_line(container: &mut Element, text: Option<String>, class_name: Option<&str>) {
    let Some(text) = text else {
        return;
    };
    if text.is_empty() {
        return;
    }
    let mut line = Element::new("div");
    line.class_name = match class_name {
        Some(extra) => format!("gb-office-save-line {extra}"),
        None => "gb-office-save-line".to_string(),
    };
    line.text = text;
    container.children.push(line);
}

fn safe_app_id(app: &str) -> bool {
    !app.is_empty()
        && app
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

