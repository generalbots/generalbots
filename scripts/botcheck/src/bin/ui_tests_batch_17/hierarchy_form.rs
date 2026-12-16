//! Objective form + by-level boot (ported from `14c` and `14d`).

use super::hierarchy_model::{level_help, level_label, normalize_level, translate, LEVELS};
use super::hierarchy_view::*;
use super::{escape_html, field_str};
use serde_json::{Map, Value};
use std::collections::HashMap;

pub fn level_options(selected: &str, all: Option<(&str, &str)>) -> String {
    let mut out = String::new();
    if let Some((key, fallback)) = all {
        let is_selected = selected == "all";
        out.push_str(&format!(
            "<option value=\"all\"{}>{}</option>",
            if is_selected { " selected" } else { "" },
            escape_html(&translate(key, fallback, &[]))
        ));
    }
    for level in LEVELS {
        let is_selected = normalize_level(selected) == level;
        out.push_str(&format!(
            "<option value=\"{}\"{}>{}</option>",
            escape_html(level),
            if is_selected { " selected" } else { "" },
            escape_html(&level_label(level))
        ));
    }
    out
}

fn unit_group_html(key: &str, label_key: &str, label_fallback: &str, value: &str) -> String {
    format!(
        "<div class=\"form-group\" data-goal-unit=\"{key}\"><label for=\"goal-{key}\">{}</label><input type=\"text\" id=\"goal-{key}\" name=\"{key}\" autocomplete=\"off\" list=\"goal-{key}-options\" value=\"{}\" /></div>",
        escape_html(&translate(label_key, label_fallback, &[])),
        escape_html(value),
    )
}

pub fn goal_level_fields_html(objective: &Value) -> String {
    let raw_level = field_str(objective, "level");
    let normalized = normalize_level(raw_level);
    let level = if normalized.is_empty() { "individual".to_string() } else { normalized };
    let hint = translate(
        "goals-level-unit-hint",
        "Paste the id from your organization directory. A company objective carries no unit.",
        &[],
    );
    format!(
        "<div class=\"form-group\" data-goal-level-group><label for=\"goal-level\">{}</label><select id=\"goal-level\" name=\"level\">{}</select><p class=\"form-help\" id=\"goal-level-help\">{}</p></div>{}{}<p class=\"form-help\" data-goal-unit-hint>{}</p><p class=\"goal-field-error\" role=\"alert\" hidden></p>",
        escape_html(&translate("goals-level-label", "Level", &[])),
        level_options(&level, None),
        escape_html(&level_help(&level)),
        unit_group_html("department_id", "goals-level-field-department", "Department", field_str(objective, "department_id")),
        unit_group_html("team_id", "goals-level-field-team", "Team", field_str(objective, "team_id")),
        escape_html(&hint),
    )
}

#[derive(Clone, Debug)]
pub struct ObjectiveValues {
    pub title: String,
    pub description: String,
    pub level: String,
    pub department_id: String,
    pub team_id: String,
    pub owner_id: String,
    pub period: String,
    pub period_start: String,
    pub period_end: String,
    pub visibility: String,
}

fn field_value(form: &HashMap<String, String>, name: &str) -> String {
    match form.get(name) {
        Some(value) => value.trim().to_string(),
        None => String::new(),
    }
}

pub fn collect_objective_form(form: &HashMap<String, String>) -> ObjectiveValues {
    let normalized = normalize_level(&field_value(form, "level"));
    ObjectiveValues {
        title: field_value(form, "title"),
        description: field_value(form, "description"),
        level: if normalized.is_empty() { "individual".to_string() } else { normalized },
        department_id: field_value(form, "department_id"),
        team_id: field_value(form, "team_id"),
        owner_id: field_value(form, "owner_id"),
        period: field_value(form, "period"),
        period_start: field_value(form, "period_start"),
        period_end: field_value(form, "period_end"),
        visibility: field_value(form, "visibility"),
    }
}

pub fn build_objective_payload(form: &HashMap<String, String>, editing: bool) -> Value {
    let values = collect_objective_form(form);
    let mut payload = Map::new();
    payload.insert("level".into(), Value::String(values.level));
    payload.insert("title".into(), Value::String(values.title));
    payload.insert("description".into(), Value::String(values.description));
    if editing {
        payload.insert(
            "department_id".into(),
            if values.department_id.is_empty() { Value::Null } else { Value::String(values.department_id) },
        );
        payload.insert(
            "team_id".into(),
            if values.team_id.is_empty() { Value::Null } else { Value::String(values.team_id) },
        );
        return Value::Object(payload);
    }
    if !values.department_id.is_empty() {
        payload.insert("department_id".into(), Value::String(values.department_id));
    }
    if !values.team_id.is_empty() {
        payload.insert("team_id".into(), Value::String(values.team_id));
    }
    if !values.owner_id.is_empty() {
        payload.insert("owner_id".into(), Value::String(values.owner_id));
    }
    if !values.period.is_empty() {
        payload.insert("period".into(), Value::String(values.period));
    }
    if !values.period_start.is_empty() {
        payload.insert("period_start".into(), Value::String(values.period_start));
    }
    if !values.period_end.is_empty() {
        payload.insert("period_end".into(), Value::String(values.period_end));
    }
    if !values.visibility.is_empty() {
        payload.insert("visibility".into(), Value::String(values.visibility));
    }
    Value::Object(payload)
}

pub struct HierarchyBoot {
    pub search: String,
    pub filters_level: String,
    pub hierarchy: Option<Hierarchy>,
    pub hierarchy_index: HashMap<String, Value>,
    pub hierarchy_error: String,
    pub host_html: String,
    pub list_html: String,
    pub status_text: String,
    pub net_url: String,
    pub last_status: Option<u16>,
}

impl HierarchyBoot {
    pub fn new() -> Self {
        Self {
            search: String::new(),
            filters_level: "all".to_string(),
            hierarchy: None,
            hierarchy_index: HashMap::new(),
            hierarchy_error: String::new(),
            host_html: String::new(),
            list_html: String::new(),
            status_text: String::new(),
            net_url: String::new(),
            last_status: None,
        }
    }

    pub fn load_success(&mut self, payload: &Value) {
        self.net_url = "/api/goals/alignment/by-level".to_string();
        let hierarchy = merge_hierarchy(payload);
        self.hierarchy_error.clear();
        self.hierarchy_index = index_hierarchy(&hierarchy);
        self.host_html = hierarchy_html(&hierarchy);
        self.list_html = alignment_list_html(&hierarchy);
        let total = hierarchy_count(&hierarchy);
        self.status_text = translate(
            "goals-hierarchy-loaded",
            "Hierarchy loaded: { $count } objectives.",
            &[("count", total.to_string())],
        );
        self.hierarchy = Some(hierarchy);
    }

    pub fn load_failure(&mut self, status: u16) {
        self.last_status = Some(status);
        self.net_url = "/api/goals/alignment/by-level".to_string();
        self.hierarchy = None;
        self.hierarchy_index.clear();
        self.hierarchy_error = "unavailable".to_string();
        self.host_html = hierarchy_error_html();
        self.list_html.clear();
        self.status_text = translate("goals-hierarchy-unavailable", "Hierarchy unavailable.", &[]);
    }

    pub fn load_loading_html(&self) -> String {
        hierarchy_loading_html()
    }
}

