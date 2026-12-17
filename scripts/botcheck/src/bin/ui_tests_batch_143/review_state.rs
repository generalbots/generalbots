use super::support::escape_html;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn item(id: &str, extra: Option<&Value>) -> Value {
    let mut value = json!({
        "objective_id": format!("obj-{id}"),
        "objective_title": format!("Objective {id}"),
        "key_result_id": id,
        "key_result_title": format!("Result {id}"),
        "period": "q4-2026",
        "level": "team",
        "owner_id": "owner-1",
        "owner_name": "Ada",
        "unit": "x",
        "department_id": null,
        "team_id": "team-1",
        "team_name": "Growth",
        "baseline": 0,
        "current": 3,
        "target": 10,
        "trend": -1,
        "last_evidence_at": "2026-12-10T10:00:00Z",
        "last_evidence_source": "auto",
        "due_date": "2026-12-01",
        "days_overdue": 12,
        "evidence_age_days": 20,
        "has_data": true,
        "categories": ["behind_pace"],
        "reasons": ["behind_pace"],
        "next_action": "review",
        "run_id": null,
        "task_id": null,
        "run_status": null,
        "run_reason": null
    });
    if let Some(Value::Object(extra_map)) = extra {
        if let Some(Value::Object(map)) = value.as_object_mut() {
            for (key, entry) in extra_map {
                map.insert(key.clone(), entry.clone());
            }
        }
    }
    value
}

pub(crate) fn field_str<'a>(value: &'a Value, key: &str) -> &'a str {
    match value.get(key) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    }
}

fn non_empty_string(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

#[derive(Default)]
pub(crate) struct ReviewFilters {
    pub period: String,
    pub owner: String,
    pub team: String,
}

pub(crate) struct ReviewState {
    pub items: Vec<Value>,
    pub counts: Value,
    pub loaded: bool,
    pub loading: bool,
    pub failed: bool,
    pub filters: ReviewFilters,
    pub total: i64,
    pub authorized_total: i64,
    pub cursor: Option<String>,
    pub has_more: bool,
    pub truncated: bool,
    pub complete: bool,
    pub filter_options: Option<Value>,
    pub briefing: Option<Value>,
}

impl ReviewState {
    pub(crate) fn new() -> Self {
        Self {
            items: Vec::new(),
            counts: json!({}),
            loaded: false,
            loading: false,
            failed: false,
            filters: ReviewFilters::default(),
            total: 0,
            authorized_total: 0,
            cursor: None,
            has_more: false,
            truncated: false,
            complete: true,
            filter_options: None,
            briefing: None,
        }
    }

    pub(crate) fn review_is_incomplete(&self) -> bool {
        if !self.loaded || self.failed {
            return true;
        }
        if self.truncated || self.has_more || !self.complete {
            return true;
        }
        if self.cursor.is_some() {
            return true;
        }
        if self.total > self.items.len() as i64 {
            return true;
        }
        false
    }

    pub(crate) fn apply_payload(&mut self, payload: &Value, append: bool) -> bool {
        let incoming = match payload.get("items") {
            Some(Value::Array(entries)) => entries,
            _ => return false,
        };
        if append {
            let mut seen = BTreeSet::new();
            for entry in &self.items {
                if let Some(id) = entry.get("key_result_id").and_then(Value::as_str) {
                    seen.insert(id.to_string());
                }
            }
            for entry in incoming {
                let id = entry.get("key_result_id").and_then(Value::as_str);
                if let Some(id) = id {
                    if seen.contains(id) {
                        continue;
                    }
                    seen.insert(id.to_string());
                }
                self.items.push(entry.clone());
            }
        } else {
            self.items = incoming.clone();
        }
        self.counts = match payload.get("counts") {
            Some(Value::Object(map)) => Value::Object(map.clone()),
            _ => json!({}),
        };
        self.total = match payload.get("total").and_then(Value::as_i64) {
            Some(value) => value,
            None => self.items.len() as i64,
        };
        self.authorized_total = match payload.get("authorized_total").and_then(Value::as_i64) {
            Some(value) => value,
            None => self.total,
        };
        self.cursor = non_empty_string(payload.get("cursor"))
            .or_else(|| non_empty_string(payload.get("next_cursor")));
        self.has_more = matches!(payload.get("has_more"), Some(Value::Bool(true)))
            || self.cursor.is_some();
        self.truncated = matches!(payload.get("truncated"), Some(Value::Bool(true)));
        self.complete = match payload.get("complete") {
            None => !self.truncated,
            Some(Value::Bool(value)) => *value,
            Some(_) => true,
        };
        if let Some(options) = payload.get("filter_options") {
            self.filter_options = Some(options.clone());
        }
        if let Some(briefing) = payload.get("briefing") {
            self.briefing = Some(briefing.clone());
        }
        self.loaded = true;
        self.failed = false;
        true
    }
}

pub(crate) struct ReviewElements {
    pub list_html: String,
    pub status_text: String,
    pub status_kind: String,
    pub briefing_html: String,
    pub briefing_hidden: bool,
    pub incomplete_html: String,
    pub incomplete_hidden: bool,
    pub period_html: String,
    pub owner_html: String,
    pub team_html: String,
}

impl ReviewElements {
    pub(crate) fn new() -> Self {
        Self {
            list_html: String::new(),
            status_text: String::new(),
            status_kind: String::new(),
            briefing_html: String::new(),
            briefing_hidden: false,
            incomplete_html: String::new(),
            incomplete_hidden: false,
            period_html: String::new(),
            owner_html: String::new(),
            team_html: String::new(),
        }
    }
}

fn option_html(value: &str, label: &str, selected: bool) -> String {
    format!(
        "<option value=\"{}\"{}>{}</option>",
        escape_html(value),
        if selected { " selected" } else { "" },
        escape_html(label)
    )
}

fn fill_select(values: &BTreeMap<String, String>, all_label: &str, selected: &str) -> String {
    let mut html = option_html("", all_label, selected.is_empty());
    for (key, label) in values {
        html.push_str(&option_html(key, label, selected == key));
    }
    html
}

pub(crate) fn fill_filters(state: &ReviewState, elements: &mut ReviewElements) {
    let mut periods: BTreeMap<String, String> = BTreeMap::new();
    let mut owners: BTreeMap<String, String> = BTreeMap::new();
    let mut teams: BTreeMap<String, String> = BTreeMap::new();
    if let Some(options) = state.filter_options.as_ref() {
        if let Some(Value::Array(entries)) = options.get("periods") {
            for entry in entries {
                if let Some(period) = entry.as_str() {
                    if !period.is_empty() {
                        periods.insert(period.to_string(), "true".to_string());
                    }
                }
            }
        }
        if let Some(Value::Array(entries)) = options.get("owners") {
            for entry in entries {
                if let Some(id) = entry.get("id").and_then(Value::as_str) {
                    if !id.is_empty() {
                        let name = match non_empty_string(entry.get("name")) {
                            Some(text) => text,
                            None => short_id(id),
                        };
                        owners.insert(id.to_string(), name);
                    }
                }
            }
        }
        if let Some(Value::Array(entries)) = options.get("teams") {
            for entry in entries {
                if let Some(id) = entry.get("id").and_then(Value::as_str) {
                    if !id.is_empty() {
                        let name = match non_empty_string(entry.get("name")) {
                            Some(text) => text,
                            None => short_id(id),
                        };
                        teams.insert(id.to_string(), name);
                    }
                }
            }
        }
    }
    for entry in &state.items {
        let period = field_str(entry, "period");
        if !period.is_empty() {
            periods.insert(period.to_string(), "true".to_string());
        }
        let owner_id = field_str(entry, "owner_id");
        if !owner_id.is_empty() {
            let name = match non_empty_string(entry.get("owner_name")) {
                Some(text) => text,
                None => short_id(owner_id),
            };
            owners.insert(owner_id.to_string(), name);
        }
        let team_id = field_str(entry, "team_id");
        if !team_id.is_empty() {
            let name = match non_empty_string(entry.get("team_name")) {
                Some(text) => text,
                None => short_id(team_id),
            };
            teams.insert(team_id.to_string(), name);
        }
        let department_id = field_str(entry, "department_id");
        if !department_id.is_empty() {
            let name = match non_empty_string(entry.get("department_name")) {
                Some(text) => text,
                None => short_id(department_id),
            };
            teams.insert(department_id.to_string(), name);
        }
    }
    elements.period_html = fill_select(&periods, "All periods", &state.filters.period);
    elements.owner_html = fill_select(&owners, "All owners", &state.filters.owner);
    elements.team_html = fill_select(&teams, "All teams", &state.filters.team);
}
