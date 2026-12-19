//! Rust port of botui/ui/suite/goals/tests/3251_hierarchy_harness.js
//! (fixtures, translator, form stub, scenario contract and pure model helpers).

use std::collections::BTreeMap;

use regex::Regex;
use serde_json::{json, Value};

use super::common::{read_repo_file, translate_template};

pub const LEVELS: [&str; 4] = ["company", "department", "team", "individual"];

fn strings(key: &str) -> Option<&'static str> {
    Some(match key {
        "goals-level-label" => "Level",
        "goals-level-all" => "All levels",
        "goals-level-company" => "Company",
        "goals-level-department" => "Department",
        "goals-level-team" => "Team",
        "goals-level-individual" => "Individual",
        "goals-level-unknown" => "Unknown level",
        "goals-level-help-company" => "Aligned with the whole organization. It cannot carry a department or a team.",
        "goals-level-help-department" => "Belongs to one department. A team must not be set.",
        "goals-level-help-team" => "Belongs to one department and one team.",
        "goals-level-help-individual" => "Personal objective. The units are optional context.",
        "goals-level-empty-company" => "No company objectives yet.",
        "goals-level-empty-department" => "No department objectives yet.",
        "goals-level-empty-team" => "No team objectives yet.",
        "goals-level-empty-individual" => "No individual objectives yet.",
        "goals-level-filter-applied" => "Objectives filtered by { $level }.",
        "goals-level-field-department" => "Department",
        "goals-level-field-team" => "Team",
        "goals-level-unit-hint" => "Paste the id from your organization directory. A company objective carries no unit.",
        "goals-level-error-unit-required" => "This level needs its unit.",
        "goals-level-error-unit-not-allowed" => "This level cannot carry a department or a team.",
        "goals-level-error-unknown" => "That hierarchy level is not one of the four levels.",
        "goals-level-error-generic" => "The hierarchy change was refused.",
        "goals-hierarchy-unavailable" => "Hierarchy unavailable.",
        "goals-hierarchy-unavailable-hint" => "The hierarchy could not be loaded.",
        "goals-hierarchy-retry" => "Try again",
        "goals-hierarchy-loading" => "Loading hierarchy…",
        "goals-hierarchy-loaded" => "Hierarchy loaded: { $count } objectives.",
        "goals-hierarchy-no-objectives" => "This hierarchy has no objectives yet.",
        "goals-hierarchy-node-label" => "{ $title }, { $status }, { $level }, score { $score }%",
        "goals-alignment-list" => "Alignment list",
        "goals-objective-title-required" => "An objective needs a title.",
        _ => return None,
    })
}

pub fn translate(
    key: &str,
    fallback: Option<&str>,
    params: &[(&str, &str)],
) -> String {
    let base = match strings(key) {
        Some(value) => value.to_string(),
        None => match fallback {
            Some(value) => value.to_string(),
            None => key.to_string(),
        },
    };
    translate_template(&base, params)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    pub value: String,
}

#[derive(Debug, Default, Clone)]
pub struct FormStub {
    pub values: BTreeMap<String, String>,
}

impl FormStub {
    pub fn new(values: BTreeMap<String, String>) -> Self {
        Self { values }
    }

    pub fn query_selector(&self, selector: &str) -> Option<FormField> {
        let re = match Regex::new(r#"\[name="([^"]+)"\]"#) {
            Ok(re) => re,
            Err(_) => return None,
        };
        let captures = re.captures(selector)?;
        let name = captures.get(1)?.as_str();
        let value = self
            .values
            .get(name)
            .cloned()
            .unwrap_or_default();
        Some(FormField { value })
    }
}

pub fn goals_html() -> Result<String, String> {
    read_repo_file("botui/ui/suite/goals/goals.html")
}

pub fn company_goal() -> Value {
    json!({
        "id": "obj-company",
        "title": "Reach every city",
        "status": "on_track",
        "score": 0.5,
        "level": "company"
    })
}

pub fn child_goal() -> Value {
    json!({
        "id": "obj-department",
        "title": "Open the north depot",
        "status": "at_risk",
        "score": 0.25,
        "level": "department",
        "department_id": "dept-north"
    })
}

pub fn by_level_payload() -> Value {
    json!({
        "levels": [
            { "level": "team", "objectives": [] },
            {
                "level": "company",
                "objectives": [{
                    "objective": company_goal(),
                    "key_results": [],
                    "children": [{
                        "objective": child_goal(),
                        "key_results": [],
                        "children": []
                    }]
                }]
            },
            { "level": "department", "objectives": [] },
            { "level": "individual", "objectives": [] }
        ]
    })
}

pub fn normalize_level(value: &str) -> String {
    let text = value.trim().to_lowercase();
    if LEVELS.contains(&text.as_str()) {
        text
    } else {
        String::new()
    }
}

pub fn level_label(level: &str) -> String {
    let key = normalize_level(level);
    if key.is_empty() {
        return translate("goals-level-unknown", Some("Unknown level"), &[]);
    }
    let fallback = match key.as_str() {
        "company" => "Company",
        "department" => "Department",
        "team" => "Team",
        _ => "Individual",
    };
    translate(
        &format!("goals-level-{}", key),
        Some(fallback),
        &[],
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelValidation {
    pub ok: bool,
    pub reason: String,
    pub field: String,
}

pub fn validate_level_units(level: &str, department_id: &str, team_id: &str) -> LevelValidation {
    let department = department_id.trim();
    let team = team_id.trim();
    let level = normalize_level(level);
    let level = if level.is_empty() { "individual" } else { level.as_str() };
    match level {
        "company" => {
            if !department.is_empty() || !team.is_empty() {
                LevelValidation {
                    ok: false,
                    reason: "unit_not_allowed".to_string(),
                    field: if !department.is_empty() {
                        "department_id".to_string()
                    } else {
                        "team_id".to_string()
                    },
                }
            } else {
                LevelValidation {
                    ok: true,
                    reason: String::new(),
                    field: String::new(),
                }
            }
        }
        "department" => {
            if department.is_empty() {
                LevelValidation {
                    ok: false,
                    reason: "unit_required".to_string(),
                    field: "department_id".to_string(),
                }
            } else if !team.is_empty() {
                LevelValidation {
                    ok: false,
                    reason: "unit_not_allowed".to_string(),
                    field: "team_id".to_string(),
                }
            } else {
                LevelValidation {
                    ok: true,
                    reason: String::new(),
                    field: String::new(),
                }
            }
        }
        "team" => {
            if department.is_empty() {
                LevelValidation {
                    ok: false,
                    reason: "unit_required".to_string(),
                    field: "department_id".to_string(),
                }
            } else if team.is_empty() {
                LevelValidation {
                    ok: false,
                    reason: "unit_required".to_string(),
                    field: "team_id".to_string(),
                }
            } else {
                LevelValidation {
                    ok: true,
                    reason: String::new(),
                    field: String::new(),
                }
            }
        }
        _ => LevelValidation {
            ok: true,
            reason: String::new(),
            field: String::new(),
        },
    }
}

pub fn level_error_key(reason: &str) -> &'static str {
    match reason {
        "unit_required" => "goals-level-error-unit-required",
        "unit_not_allowed" => "goals-level-error-unit-not-allowed",
        "unknown_level" => "goals-level-error-unknown",
        _ => "goals-level-error-generic",
    }
}

