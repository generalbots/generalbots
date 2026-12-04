//! Row validation for the goals import (#3214).
//!
//! Each input row becomes a [`PreparedRow`]: normalized period, resolved owner,
//! validated enums and numbers, and the stored objective/key result it matched.
//! Errors accumulate on the row instead of aborting the file.

use super::import_model::{KeyResultMatch, ObjectiveMatch};
use super::import_parse::{
    key_result_source_key, normalise_key_text, normalise_period, objective_source_key,
};
use super::import_types::{ImportKeyResultInput, ImportObjectiveInput};
use super::*;
use std::collections::HashMap;

const OBJECTIVE_STATUSES: [&str; 7] = [
    "draft",
    "active",
    "on_track",
    "at_risk",
    "behind",
    "completed",
    "cancelled",
];
const VISIBILITIES: [&str; 3] = ["private", "team", "organization"];
const METRIC_TYPES: [&str; 4] = ["percentage", "number", "currency", "boolean"];
const CONFIDENCES: [&str; 3] = ["low", "medium", "high"];

pub(crate) struct PreparedCheckIn {
    pub(crate) new_value: f64,
    pub(crate) note: Option<String>,
    pub(crate) confidence: Option<String>,
    pub(crate) blockers: Option<String>,
}

pub(crate) struct PreparedKeyResult {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) metric_type: String,
    pub(crate) start_value: f64,
    pub(crate) target_value: f64,
    pub(crate) current_value: f64,
    pub(crate) unit: Option<String>,
    pub(crate) weight: f64,
    pub(crate) due_date: Option<NaiveDate>,
    pub(crate) external_id: Option<String>,
    pub(crate) check_in: Option<PreparedCheckIn>,
    pub(crate) existing: Option<KeyResultMatch>,
}

pub(crate) struct PreparedRow {
    pub(crate) id: Uuid,
    pub(crate) row: usize,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) period: String,
    pub(crate) owner_id: Uuid,
    pub(crate) parent_ref: Option<String>,
    pub(crate) status: String,
    pub(crate) visibility: String,
    pub(crate) weight: f64,
    pub(crate) external_id: Option<String>,
    pub(crate) key_results: Vec<PreparedKeyResult>,
    pub(crate) existing: Option<ObjectiveMatch>,
    pub(crate) errors: Vec<String>,
}

fn clean_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn finite(value: Option<f64>, label: &str, errors: &mut Vec<String>) -> Option<f64> {
    let value = value?;
    if value.is_finite() {
        Some(value)
    } else {
        errors.push(format!("{label} is not a finite number"));
        None
    }
}

fn positive(value: Option<f64>, label: &str, errors: &mut Vec<String>) -> f64 {
    match finite(value, label, errors) {
        Some(number) if number > 0.0 => number,
        Some(_) => {
            errors.push(format!("{label} must be greater than zero"));
            1.0
        }
        None => 1.0,
    }
}

fn label(raw: Option<&str>, allowed: &[&str], default: &str, what: &str, errors: &mut Vec<String>) -> String {
    match raw {
        Some(raw) if !raw.trim().is_empty() => {
            let value = raw.trim().to_ascii_lowercase();
            if allowed.contains(&value.as_str()) {
                value
            } else {
                errors.push(format!("unsupported {what} \"{raw}\""));
                default.to_string()
            }
        }
        _ => default.to_string(),
    }
}

fn owner_for(
    raw: Option<&str>,
    owners: &HashMap<String, Uuid>,
    default_owner: Uuid,
    is_admin: bool,
    errors: &mut Vec<String>,
) -> Uuid {
    let Some(raw) = clean_text(raw) else {
        return default_owner;
    };
    match owners.get(&normalise_key_text(&raw)) {
        Some(owner_id) => {
            // RBAC: a non-admin import may only create goals it owns.
            if !is_admin && *owner_id != default_owner {
                errors.push(format!(
                    "non-admin users cannot import objectives owned by someone else ({raw})"
                ));
            }
            *owner_id
        }
        None => {
            errors.push(format!(
                "unknown owner \"{raw}\": expected an email or username that exists in users"
            ));
            default_owner
        }
    }
}

fn same_key_result(external_id: Option<&str>, title: &str, stored: &KeyResultMatch) -> bool {
    key_result_source_key(external_id, title)
        == key_result_source_key(stored.external_id.as_deref(), &stored.title)
        || normalise_key_text(title) == normalise_key_text(&stored.title)
}

/// An objective matches when its source key is the same, or when its normalized
/// title and period are — the second rule keeps an explicit `external_id` from
/// duplicating an objective that already existed without one.
fn same_objective(
    external_id: Option<&str>,
    title: &str,
    period: &str,
    stored: &ObjectiveMatch,
) -> bool {
    if objective_source_key(external_id, title, period)
        == objective_source_key(stored.external_id.as_deref(), &stored.title, &stored.period)
    {
        return true;
    }
    !period.is_empty()
        && normalise_key_text(title) == normalise_key_text(&stored.title)
        && normalise_key_text(period) == normalise_key_text(&stored.period)
}

pub(crate) fn prepare_key_result(
    input: &ImportKeyResultInput,
    existing: &[KeyResultMatch],
    errors: &mut Vec<String>,
) -> PreparedKeyResult {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        errors.push("key result title is required".to_string());
    }
    let metric_type = label(
        input.metric_type.as_deref(),
        &METRIC_TYPES,
        "number",
        "metric_type",
        errors,
    );
    let start_value = finite(input.start_value, "start_value", errors).unwrap_or(0.0);
    let target_value = match finite(input.target_value, "target_value", errors) {
        Some(value) => value,
        None => {
            errors.push(format!("key result \"{title}\" needs a target_value"));
            0.0
        }
    };
    let current_value = finite(input.current_value, "current_value", errors)
        .unwrap_or(start_value);
    let check_in = match input.check_in.as_ref() {
        Some(check_in) => match finite(check_in.new_value, "check_in_value", errors) {
            Some(new_value) => {
                let confidence = match check_in.confidence.as_deref().map(str::trim) {
                    Some(raw) if !raw.is_empty() => {
                        let value = raw.to_ascii_lowercase();
                        if CONFIDENCES.contains(&value.as_str()) {
                            Some(value)
                        } else {
                            errors.push(format!("unsupported check-in confidence \"{raw}\""));
                            None
                        }
                    }
                    _ => None,
                };
                Some(PreparedCheckIn {
                    new_value,
                    note: clean_text(check_in.note.as_deref()),
                    confidence,
                    blockers: clean_text(check_in.blockers.as_deref()),
                })
            }
            None => None,
        },
        None => None,
    };
    let match_found = existing
        .iter()
        .find(|stored| same_key_result(input.external_id.as_deref(), &title, stored))
        .cloned();
    let id = match_found
        .as_ref()
        .map(|stored| stored.id)
        .unwrap_or_else(Uuid::new_v4);
    PreparedKeyResult {
        id,
        title,
        description: clean_text(input.description.as_deref()),
        metric_type,
        start_value,
        target_value,
        current_value,
        unit: clean_text(input.unit.as_deref()),
        weight: positive(input.weight, "key result weight", errors),
        due_date: input.due_date,
        external_id: clean_text(input.external_id.as_deref()),
        check_in,
        existing: match_found,
    }
}

pub(crate) fn prepare_row(
    input: &ImportObjectiveInput,
    row: usize,
    existing: &[ObjectiveMatch],
    owners: &HashMap<String, Uuid>,
    default_owner: Uuid,
    is_admin: bool,
    mut errors: Vec<String>,
) -> PreparedRow {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        errors.push("objective title is required".to_string());
    }
    let period = match normalise_period(&input.period) {
        Ok(period) => period,
        Err(message) => {
            errors.push(message);
            String::new()
        }
    };
    let external_id = clean_text(input.external_id.as_deref());
    let match_found = existing
        .iter()
        .find(|stored| same_objective(external_id.as_deref(), &title, &period, stored))
        .cloned();
    let id = match_found
        .as_ref()
        .map(|stored| stored.id)
        .unwrap_or_else(Uuid::new_v4);
    let key_results = input
        .key_results
        .iter()
        .map(|key_result| {
            prepare_key_result(
                key_result,
                match_found
                    .as_ref()
                    .map(|stored| stored.key_results.as_slice())
                    .unwrap_or(&[]),
                &mut errors,
            )
        })
        .collect();

    PreparedRow {
        id,
        row,
        title,
        description: clean_text(input.description.as_deref()),
        period,
        owner_id: owner_for(
            input.owner.as_deref(),
            owners,
            default_owner,
            is_admin,
            &mut errors,
        ),
        parent_ref: clean_text(input.parent.as_deref()),
        status: label(input.status.as_deref(), &OBJECTIVE_STATUSES, "draft", "status", &mut errors),
        visibility: label(
            input.visibility.as_deref(),
            &VISIBILITIES,
            "team",
            "visibility",
            &mut errors,
        ),
        weight: positive(input.weight, "objective weight", &mut errors),
        external_id,
        key_results,
        existing: match_found,
        errors,
    }
}

