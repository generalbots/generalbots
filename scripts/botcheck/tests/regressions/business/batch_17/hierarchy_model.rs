//! Pure four-level hierarchy model (ported from `14_hierarchy_model.js`).

use super::{encode_component, interpolate};

pub const LEVELS: [&str; 4] = ["company", "department", "team", "individual"];

const STRINGS: &[(&str, &str)] = &[
    ("goals-level-all", "All levels"),
    ("goals-level-label", "Level"),
    ("goals-level-company", "Company"),
    ("goals-level-department", "Department"),
    ("goals-level-team", "Team"),
    ("goals-level-individual", "Individual"),
    ("goals-level-unknown", "Unknown level"),
    ("goals-level-help-company", "Aligned with the whole organization. It cannot carry a department or a team."),
    ("goals-level-help-department", "Belongs to one department. A team must not be set."),
    ("goals-level-help-team", "Belongs to one department and one team."),
    ("goals-level-help-individual", "Personal objective. The units are optional context."),
    ("goals-level-empty-company", "No company objectives yet."),
    ("goals-level-empty-department", "No department objectives yet."),
    ("goals-level-empty-team", "No team objectives yet."),
    ("goals-level-empty-individual", "No individual objectives yet."),
    ("goals-level-filter-applied", "Objectives filtered by { $level }."),
    ("goals-level-field-department", "Department"),
    ("goals-level-field-team", "Team"),
    ("goals-level-unit-hint", "Paste the id from your organization directory. A company objective carries no unit."),
    ("goals-level-error-unit-required", "This level needs its unit."),
    ("goals-level-error-unit-not-allowed", "This level cannot carry a department or a team."),
    ("goals-level-error-unknown", "That hierarchy level is not one of the four levels."),
    ("goals-level-error-generic", "The hierarchy change was refused."),
    ("goals-hierarchy-unavailable", "Hierarchy unavailable."),
    ("goals-hierarchy-unavailable-hint", "The hierarchy could not be loaded."),
    ("goals-hierarchy-retry", "Try again"),
    ("goals-hierarchy-loading", "Loading hierarchy…"),
    ("goals-hierarchy-loaded", "Hierarchy loaded: { $count } objectives."),
    ("goals-hierarchy-no-objectives", "This hierarchy has no objectives yet."),
    ("goals-hierarchy-node-label", "{ $title }, { $status }, { $level }, score { $score }%"),
    ("goals-alignment-list", "Alignment list"),
    ("goals-objective-title-required", "An objective needs a title."),
];

pub fn translate(key: &str, fallback: &str, params: &[(&str, String)]) -> String {
    let mut base = fallback;
    for entry in STRINGS.iter() {
        if entry.0 == key {
            base = entry.1;
            break;
        }
    }
    interpolate(base, params)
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
    match key.as_str() {
        "company" => translate("goals-level-company", "Company", &[]),
        "department" => translate("goals-level-department", "Department", &[]),
        "team" => translate("goals-level-team", "Team", &[]),
        "individual" => translate("goals-level-individual", "Individual", &[]),
        _ => translate("goals-level-unknown", "Unknown level", &[]),
    }
}

pub fn level_help(level: &str) -> String {
    let key = normalize_level(level);
    match key.as_str() {
        "company" => translate("goals-level-help-company", "Aligned with the whole organization. It cannot carry a department or a team.", &[]),
        "department" => translate("goals-level-help-department", "Belongs to one department. A team must not be set.", &[]),
        "team" => translate("goals-level-help-team", "Belongs to one department and one team.", &[]),
        _ => translate("goals-level-help-individual", "Personal objective. The units are optional context.", &[]),
    }
}

pub fn level_empty(level: &str) -> String {
    let key = normalize_level(level);
    match key.as_str() {
        "company" => translate("goals-level-empty-company", "No company objectives yet.", &[]),
        "department" => translate("goals-level-empty-department", "No department objectives yet.", &[]),
        "team" => translate("goals-level-empty-team", "No team objectives yet.", &[]),
        _ => translate("goals-level-empty-individual", "No individual objectives yet.", &[]),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct LevelCheck {
    pub ok: bool,
    pub reason: Option<&'static str>,
    pub field: Option<&'static str>,
}

fn check_ok() -> LevelCheck {
    LevelCheck { ok: true, reason: None, field: None }
}

fn check_err(reason: &'static str, field: &'static str) -> LevelCheck {
    LevelCheck { ok: false, reason: Some(reason), field: Some(field) }
}

pub fn validate_level_units(level: &str, department_id: &str, team_id: &str) -> LevelCheck {
    let department = department_id.trim();
    let team = team_id.trim();
    let normalized = normalize_level(level);
    let key = if normalized.is_empty() { "individual" } else { normalized.as_str() };
    match key {
        "company" => {
            if !department.is_empty() || !team.is_empty() {
                check_err("unit_not_allowed", if !department.is_empty() { "department_id" } else { "team_id" })
            } else {
                check_ok()
            }
        }
        "department" => {
            if department.is_empty() {
                check_err("unit_required", "department_id")
            } else if !team.is_empty() {
                check_err("unit_not_allowed", "team_id")
            } else {
                check_ok()
            }
        }
        "team" => {
            if department.is_empty() {
                check_err("unit_required", "department_id")
            } else if team.is_empty() {
                check_err("unit_required", "team_id")
            } else {
                check_ok()
            }
        }
        _ => check_ok(),
    }
}

pub fn level_error_key(reason: &str) -> String {
    match reason {
        "unit_required" => "goals-level-error-unit-required",
        "unit_not_allowed" => "goals-level-error-unit-not-allowed",
        "unknown_level" => "goals-level-error-unknown",
        "cross_level" => "goals-level-error-cross-level",
        "cross_department" => "goals-level-error-cross-department",
        "cross_team" => "goals-level-error-cross-team",
        "cross_owner" => "goals-level-error-cross-owner",
        _ => "goals-level-error-generic",
    }
    .to_string()
}

pub fn objectives_query(level: &str, period: &str, status: &str, owner: &str) -> String {
    let mut params: Vec<String> = Vec::new();
    let normalized = normalize_level(level);
    if !normalized.is_empty() {
        params.push(format!("level={}", encode_component(&normalized)));
    }
    let period = period.trim();
    if !period.is_empty() && period != "all" {
        params.push(format!("period={}", encode_component(period)));
    }
    let status = status.trim();
    if !status.is_empty() && status != "all" {
        params.push(format!("status={}", encode_component(status)));
    }
    let owner = owner.trim();
    if !owner.is_empty() && owner != "all" {
        params.push(format!("owner_id={}", encode_component(owner)));
    }
    if params.is_empty() {
        "/api/goals/objectives".to_string()
    } else {
        format!("/api/goals/objectives?{}", params.join("&"))
    }
}

