use regex::Regex;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub const STORAGE_KEY: &str = "gb.inline-suggestions.enabled";
pub const KINDS: [&str; 3] = ["chip", "continuation", "preview"];

#[derive(Clone, Debug)]
pub struct Limits {
    pub max_input: usize,
    pub max_output: usize,
    pub minute_window_ms: f64,
    pub requests_per_minute: usize,
    pub requests_per_session: usize,
    pub min_interval_ms: f64,
    pub backoff_ms: f64,
    pub max_backoff_ms: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input: 240,
            max_output: 180,
            minute_window_ms: 60000.0,
            requests_per_minute: 12,
            requests_per_session: 120,
            min_interval_ms: 350.0,
            backoff_ms: 800.0,
            max_backoff_ms: 15000.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedHint {
    pub kind: String,
    pub text: String,
    pub action: String,
}

#[derive(Clone, Debug)]
pub(crate) struct UserBudget {
    pub(crate) minute_start: f64,
    pub(crate) minute_count: usize,
    pub(crate) session_count: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct ActiveRequest {
    pub(crate) seq: usize,
    pub(crate) started_at: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct LocalBudget {
    pub(crate) last_at: f64,
    pub(crate) failures: usize,
    pub(crate) backoff_until: f64,
}

#[derive(Clone, Debug)]
pub(crate) enum ProviderMode {
    Text(String),
    List(Vec<String>),
    Error,
    Deferred,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub status: String,
    pub value: String,
    pub values: Vec<String>,
    pub failures: usize,
    pub backoff_ms: f64,
}

impl Outcome {
    pub(crate) fn simple(status: &str) -> Self {
        Self {
            status: status.to_string(),
            value: String::new(),
            values: Vec::new(),
            failures: 0,
            backoff_ms: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PendingToken {
    pub surface_index: usize,
    pub seq: usize,
}

#[derive(Clone, Debug)]
pub enum RequestCall {
    Completed(Outcome),
    Pending(PendingToken),
}

pub struct Edit {
    pub apply: Box<dyn FnMut() -> bool>,
    pub revert: Box<dyn FnMut()>,
    pub label: String,
}

pub(crate) struct Shared {
    pub(crate) store: BTreeMap<String, String>,
    pub(crate) user_budgets: BTreeMap<String, UserBudget>,
    pub(crate) events: Vec<Value>,
    pub(crate) focused: Option<usize>,
    pub(crate) actives: BTreeMap<usize, ActiveRequest>,
    pub(crate) surface_meta: BTreeMap<usize, (String, String)>,
    pub(crate) sequence: usize,
    pub(crate) next_surface: usize,
    pub(crate) document_hidden: bool,
}

pub struct Api {
    pub(crate) shared: Rc<RefCell<Shared>>,
}

pub(crate) fn clean(value: &str, max: usize) -> String {
    let cleaned = match Regex::new(r"[\u{0000}-\u{001f}\u{007f}\u{202a}-\u{202e}\u{2066}-\u{2069}<>]") {
        Ok(re) => re.replace_all(value, " ").into_owned(),
        Err(_) => value.to_string(),
    };
    let collapsed = match Regex::new(r"\s+") {
        Ok(re) => re.replace_all(&cleaned, " ").into_owned(),
        Err(_) => cleaned,
    };
    let trimmed = collapsed.trim();
    trimmed.chars().take(max).collect()
}

pub(crate) fn is_kind(kind: &str) -> bool {
    matches!(kind, "chip" | "continuation" | "preview")
}

impl Api {
    pub fn new() -> Self {
        Self {
            shared: Rc::new(RefCell::new(Shared {
                store: BTreeMap::new(),
                user_budgets: BTreeMap::new(),
                events: Vec::new(),
                focused: None,
                actives: BTreeMap::new(),
                surface_meta: BTreeMap::new(),
                sequence: 0,
                next_surface: 0,
                document_hidden: false,
            })),
        }
    }

    pub fn set_hidden(&self, hidden: bool) {
        self.shared.borrow_mut().document_hidden = hidden;
    }

    pub fn store_value(&self, key: &str) -> Option<String> {
        self.shared.borrow().store.get(key).cloned()
    }

    pub fn events(&self) -> Vec<Value> {
        self.shared.borrow().events.clone()
    }

    pub fn is_enabled(&self) -> bool {
        match self.store_value(STORAGE_KEY) {
            Some(value) => value != "0",
            None => true,
        }
    }

    pub fn set_enabled(&self, value: bool, _source: &str) -> bool {
        self.shared.borrow_mut().store.insert(
            STORAGE_KEY.to_string(),
            if value { "1" } else { "0" }.to_string(),
        );
        true
    }

    pub fn normalize_suggestions(values: &[&str], max: usize) -> Vec<String> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut out = Vec::new();
        let limit = if max == 0 { 6 } else { max };
        for value in values {
            let text = clean(value, 160);
            if !text.is_empty() && !seen.contains(&text) && out.len() < limit {
                seen.insert(text.clone());
                out.push(text);
            }
        }
        out
    }

    pub fn validate_hint(
        hint_kind: &str,
        text: &str,
        allowed: Option<&[&str]>,
    ) -> Option<ValidatedHint> {
        if !is_kind(hint_kind) {
            return None;
        }
        if let Some(kinds) = allowed {
            if !kinds.contains(&hint_kind) {
                return None;
            }
        }
        let cleaned = clean(text, 240);
        if cleaned.is_empty() {
            return None;
        }
        Some(ValidatedHint {
            kind: hint_kind.to_string(),
            text: cleaned,
            action: clean("", 40),
        })
    }
}
