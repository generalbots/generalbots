//! Core state, storage, translator and mode helpers for the Docs review model.

use super::review_types::*;
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;

impl ReviewModel {
    pub fn new() -> Self {
        let now = 1_700_000_000_000;
        Self {
            state: ReviewState {
                changes: Vec::new(),
                threads: Vec::new(),
                redlines: Vec::new(),
                view_mode: "all".to_string(),
                suggestion_mode: false,
                protect_mode: false,
                sign_off: "pending".to_string(),
                review_started_at: now,
                role: "editor".to_string(),
                current_user: ME.to_string(),
                undo_stack: Vec::new(),
            },
            storage: BTreeMap::new(),
            uid_counter: 0,
            now_ms: now,
            doc_id: "current".to_string(),
            article_classes: Vec::new(),
            status_text: String::new(),
            anchor_marks: BTreeMap::new(),
            margins: Vec::new(),
        }
    }

    pub fn uid(&mut self, prefix: &str) -> String {
        self.uid_counter += 1;
        format!("{prefix}-{:08}", self.uid_counter)
    }

    pub fn doc_id(&self) -> String {
        self.doc_id.clone()
    }

    pub fn doc_key(&self, name: &str) -> String {
        format!("{PREFIX}{}:{name}", self.doc_id)
    }

    pub fn write_store(&mut self, name: &str, value: &Value) -> bool {
        let encoded = match serde_json::to_string(value) {
            Ok(text) => text,
            Err(_) => return false,
        };
        self.storage.insert(self.doc_key(name), encoded);
        true
    }

    pub fn read_store(&self, name: &str, fallback: Option<Value>) -> Option<Value> {
        let raw = match self.storage.get(&self.doc_key(name)) {
            Some(text) => text,
            None => return fallback,
        };
        match serde_json::from_str::<Value>(raw) {
            Ok(Value::Null) | Err(_) => fallback,
            Ok(value) => Some(value),
        }
    }

    pub fn load_state(&mut self) {
        let fresh = Self::new();
        let stored = match self.read_store("state", None) {
            Some(value) => value,
            None => serde_json::Value::Object(serde_json::Map::new()),
        };
        let get = |key: &str| -> Option<&Value> { stored.get(key) };
        let view_mode = match get("viewMode").and_then(Value::as_str) {
            Some(mode) if VIEW_MODES.contains(&mode) => mode.to_string(),
            _ => fresh.state.view_mode.clone(),
        };
        let role = match get("role").and_then(Value::as_str) {
            Some(value) if ROLES.contains(&value) => value.to_string(),
            _ => fresh.state.role.clone(),
        };
        let sign_off = match get("signOff").and_then(Value::as_str) {
            Some(value) => value.to_string(),
            None => fresh.state.sign_off.clone(),
        };
        let current_user = match get("currentUser").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => fresh.state.current_user.clone(),
        };
        let review_started_at = match get("reviewStartedAt").and_then(Value::as_i64) {
            Some(value) => value,
            None => self.now_ms,
        };
        let suggestion_mode = get("suggestionMode").and_then(Value::as_bool) == Some(true);
        let protect_mode = get("protectMode").and_then(Value::as_bool) == Some(true);
        let changes = if get("changes").map(Value::is_array) == Some(true) {
            fresh.state.changes.clone()
        } else {
            Vec::new()
        };
        let threads = if get("threads").map(Value::is_array) == Some(true) {
            fresh.state.threads.clone()
        } else {
            Vec::new()
        };
        let redlines = if get("redlines").map(Value::is_array) == Some(true) {
            fresh.state.redlines.clone()
        } else {
            Vec::new()
        };
        self.state = ReviewState {
            changes,
            threads,
            redlines,
            view_mode,
            suggestion_mode,
            protect_mode,
            sign_off,
            review_started_at,
            role,
            current_user,
            undo_stack: Vec::new(),
        };
    }

    pub fn persist(&mut self) -> bool {
        true
    }

    pub fn substitute(text: &str, params: &BTreeMap<String, String>) -> String {
        let mut out = text.to_string();
        for (name, value) in params {
            let pattern = format!(r"\{{\s*\$?{}\s*\}}", regex::escape(name));
            let rx = match Regex::new(&pattern) {
                Ok(rx) => rx,
                Err(_) => continue,
            };
            out = rx
                .replace_all(&out, |_: &regex::Captures| value.clone())
                .into_owned();
        }
        out
    }

    pub fn esc(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    }

    pub fn tr(&self, key: &str, fallback: &str, params: Option<&BTreeMap<String, String>>) -> String {
        let base = fallback.to_string();
        let mut value = if fallback.is_empty() {
            key.to_string()
        } else {
            base.clone()
        };
        if value == base {
            if let Some(map) = params {
                value = Self::substitute(&base, map);
            }
        }
        value
    }

    pub fn focus_move(keys: &[String], current: &str, key: &str, shift: bool) -> FocusMove {
        if key == "Escape" {
            return FocusMove::Close;
        }
        if key != "Tab" || keys.is_empty() {
            return FocusMove::None;
        }
        let mut index = keys.iter().position(|candidate| candidate == current).unwrap_or(0);
        let len = keys.len();
        index = if shift {
            (index + len - 1) % len
        } else {
            (index + 1) % len
        };
        FocusMove::Focus {
            index,
            key: keys[index].clone(),
        }
    }

    pub fn set_current_user(&mut self, name: &str) {
        self.state.current_user = if name.is_empty() {
            ME.to_string()
        } else {
            name.to_string()
        };
        self.persist();
    }

    pub fn me(&self) -> String {
        if self.state.current_user.is_empty() {
            ME.to_string()
        } else {
            self.state.current_user.clone()
        }
    }

    pub fn apply_mode_class(&mut self) {
        let classes: Vec<String> = self
            .article_classes
            .iter()
            .filter(|class| !class.starts_with("gb-review-mode-"))
            .cloned()
            .collect();
        let mut classes = classes;
        classes.push(format!("gb-review-mode-{}", self.state.view_mode));
        self.article_classes = classes;
    }

    pub fn mode_label(&self, mode: &str) -> String {
        let mut spec = MODE_LABELS[0];
        for entry in MODE_LABELS {
            if entry.0 == mode {
                spec = *entry;
                break;
            }
        }
        self.tr(spec.1, spec.2, None)
    }

    pub fn type_label(&self, kind: &str) -> String {
        let actual = if kind.is_empty() { "insert" } else { kind };
        let key = format!("docs-review-type-{actual}");
        let fallback = match actual {
            "delete" => "Delete",
            "format" => "Format",
            _ => "Insert",
        };
        self.tr(&key, fallback, None)
    }

    pub fn set_view_mode(&mut self, mode: &str) -> bool {
        if !VIEW_MODES.contains(&mode) {
            return false;
        }
        self.state.view_mode = mode.to_string();
        self.persist();
        self.apply_mode_class();
        let label = self.mode_label(mode);
        self.status_text = format!("Mode: {label}");
        true
    }

    pub fn toggle_suggestion_mode(&mut self, on: Option<bool>) -> bool {
        let value = match on {
            Some(value) => value,
            None => !self.state.suggestion_mode,
        };
        self.state.suggestion_mode = value;
        if value {
            self.state.protect_mode = false;
        }
        self.persist();
        self.status_text = if value {
            "Suggestion mode is on — edits are recorded as suggestions".to_string()
        } else {
            "Suggestion mode is off".to_string()
        };
        value
    }

    pub fn toggle_protect_mode(&mut self, on: Option<bool>) -> bool {
        let value = match on {
            Some(value) => value,
            None => !self.state.protect_mode,
        };
        self.state.protect_mode = value;
        if value {
            self.state.suggestion_mode = false;
        }
        self.persist();
        self.status_text = if value {
            "Protected — comments only".to_string()
        } else {
            "Protection off".to_string()
        };
        value
    }

    pub fn propose_edit(&mut self, before: Value, after: Value) -> ProposalResult {
        if self.state.protect_mode {
            self.status_text = "Document is protected — comments only".to_string();
            return ProposalResult {
                recorded: false,
                blocked: true,
                applied: false,
                change: None,
            };
        }
        if self.state.suggestion_mode {
            let change = self.add_change(ChangeInput {
                before: Some(before),
                after: Some(after),
                suggest_only: true,
                ..ChangeInput::default()
            });
            self.status_text = "Suggestion recorded for review".to_string();
            return ProposalResult {
                recorded: true,
                blocked: false,
                applied: false,
                change: Some(change),
            };
        }
        ProposalResult {
            recorded: false,
            blocked: false,
            applied: true,
            change: None,
        }
    }
}
