//! Row validation for the goals import (#3214).
//!
//! Each input row becomes a [`PreparedRow`]: normalized period, resolved owner,
//! validated enums and numbers, and the stored objective/key result it matched.
//! Errors accumulate on the row instead of aborting the file.

use super::import_model::{KeyResultMatch, ObjectiveMatch};
use super::import_parse::{
    key_result_source_key, normalise_key_text, normalise_period, objective_source_key,
    period_bounds,
};
use super::import_types::{ImportCheckInInput, ImportKeyResultInput, ImportObjectiveInput};
use super::*;
use std::collections::HashMap;

const OBJECTIVE_STATUSES: [&str; 8] = [
    "draft",
    "active",
    "on_track",
    "at_risk",
    "behind",
    // #3255 — the lifecycle label #3248 derives; an exported objective can
    // carry it, and it must import without a row error.
    "off_track",
    "completed",
    "cancelled",
];
const VISIBILITIES: [&str; 3] = ["private", "team", "organization"];
const METRIC_TYPES: [&str; 4] = ["percentage", "number", "currency", "boolean"];
const CONFIDENCES: [&str; 3] = ["low", "medium", "high"];
const KEY_RESULT_STATUSES: [&str; 4] = ["not_started", "in_progress", "at_risk", "completed"];
const SCORING_TYPES: [&str; 4] = ["linear", "percentage", "inverse", "binary"];
const CHECK_IN_SOURCES: [&str; 4] = ["manual", "import", "auto", "demo"];

pub(crate) struct PreparedCheckIn {
    pub(crate) new_value: f64,
    pub(crate) previous_value: Option<f64>,
    pub(crate) note: Option<String>,
    pub(crate) confidence: Option<String>,
    pub(crate) blockers: Option<String>,
    pub(crate) source: String,
    pub(crate) created_at: DateTime<Utc>,
    /// Whether the document carried the instant. A history row without one is
    /// deduped by value alone on a re-import.
    pub(crate) created_at_provided: bool,
    /// Only the legacy single `check_in` advances the key result's current
    /// value; imported history does not (the field already carries it).
    pub(crate) advance_current: bool,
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
    pub(crate) status: String,
    pub(crate) scoring_type: String,
    pub(crate) external_id: Option<String>,
    pub(crate) check_ins: Vec<PreparedCheckIn>,
    pub(crate) existing: Option<KeyResultMatch>,
}

pub(crate) struct PreparedRow {
    pub(crate) id: Uuid,
    pub(crate) row: usize,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) period: String,
    pub(crate) period_start: Option<NaiveDate>,
    pub(crate) period_end: Option<NaiveDate>,
    pub(crate) owner_id: Uuid,
    pub(crate) parent_ref: Option<String>,
    pub(crate) status: String,
    pub(crate) visibility: String,
    pub(crate) weight: f64,
    pub(crate) score_override: Option<f32>,
    pub(crate) status_override: Option<String>,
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

fn label(
    raw: Option<&str>,
    allowed: &[&str],
    default: &str,
    what: &str,
    errors: &mut Vec<String>,
) -> String {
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

/// Like [`label`] but `None` stays `None`: used for an override, where a
/// default would invent a decision the file did not contain.
fn optional_label(
    raw: Option<&str>,
    allowed: &[&str],
    what: &str,
    errors: &mut Vec<String>,
) -> Option<String> {
    let raw = raw.map(str::trim).filter(|raw| !raw.is_empty())?;
    let value = raw.to_ascii_lowercase();
    if allowed.contains(&value.as_str()) {
        Some(value)
    } else {
        errors.push(format!("unsupported {what} \"{raw}\""));
        None
    }
}

/// A manual 0–1 score override. Anything outside the range is a row error, the
/// same rule the grade endpoint uses (#3248).
fn score_override(raw: Option<f64>, errors: &mut Vec<String>) -> Option<f32> {
    let value = finite(raw, "score_override", errors)?;
    if (0.0..=1.0).contains(&value) {
        Some(value as f32)
    } else {
        errors.push("score_override must be between 0 and 1".to_string());
        None
    }
}

/// One check-in row of the history. `required_value` distinguishes a history
/// entry (a missing value is an error) from the legacy single `check_in`
/// (which has always been optional).
fn prepared_check_in(
    input: &ImportCheckInInput,
    errors: &mut Vec<String>,
    required_value: bool,
) -> Option<PreparedCheckIn> {
    let new_value = match finite(input.new_value, "check_in_value", errors) {
        Some(value) => value,
        None => {
            if required_value {
                errors.push("check-in history entries need a new_value".to_string());
            }
            return None;
        }
    };
    let confidence = optional_label(
        input.confidence.as_deref(),
        &CONFIDENCES,
        "check-in confidence",
        errors,
    );
    let source = optional_label(
        input.source.as_deref(),
        &CHECK_IN_SOURCES,
        "check-in source",
        errors,
    )
    .unwrap_or_else(|| "import".to_string());
    Some(PreparedCheckIn {
        new_value,
        previous_value: finite(input.previous_value, "check_in_previous_value", errors),
        note: clean_text(input.note.as_deref()),
        confidence,
        blockers: clean_text(input.blockers.as_deref()),
        source,
        created_at: input.created_at.unwrap_or_else(Utc::now),
        created_at_provided: input.created_at.is_some(),
        advance_current: false,
    })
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
    let status = label(
        input.status.as_deref(),
        &KEY_RESULT_STATUSES,
        "not_started",
        "key result status",
        errors,
    );
    let scoring_type = label(
        input.scoring_type.as_deref(),
        &SCORING_TYPES,
        "linear",
        "scoring_type",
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
    let current_value = finite(input.current_value, "current_value", errors).unwrap_or(start_value);
    // #3255 — a history array wins over the legacy single check-in; only the
    // latter advances `current_value`, as the import always did.
    let mut check_ins: Vec<PreparedCheckIn> = input
        .check_ins
        .iter()
        .filter_map(|check_in| prepared_check_in(check_in, errors, true))
        .collect();
    if check_ins.is_empty() {
        if let Some(single) = input.check_in.as_ref() {
            if let Some(mut prepared) = prepared_check_in(single, errors, false) {
                prepared.advance_current = true;
                check_ins.push(prepared);
            }
        }
    }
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
        status,
        scoring_type,
        external_id: clean_text(input.external_id.as_deref()),
        check_ins,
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
    // #3255 — an export carries the stored period bounds; a hand-written
    // document keeps the bounds derived from the canonical period.
    let bounds = period_bounds(&period);
    let period_start = input.period_start.or_else(|| bounds.map(|bounds| bounds.0));
    let period_end = input.period_end.or_else(|| bounds.map(|bounds| bounds.1));

    PreparedRow {
        id,
        row,
        title,
        description: clean_text(input.description.as_deref()),
        period,
        period_start,
        period_end,
        owner_id: owner_for(
            input.owner.as_deref(),
            owners,
            default_owner,
            is_admin,
            &mut errors,
        ),
        parent_ref: clean_text(input.parent.as_deref()),
        status: label(
            input.status.as_deref(),
            &OBJECTIVE_STATUSES,
            "draft",
            "status",
            &mut errors,
        ),
        visibility: label(
            input.visibility.as_deref(),
            &VISIBILITIES,
            "team",
            "visibility",
            &mut errors,
        ),
        weight: positive(input.weight, "objective weight", &mut errors),
        score_override: score_override(input.score_override, &mut errors),
        status_override: optional_label(
            input.status_override.as_deref(),
            &OBJECTIVE_STATUSES,
            "status_override",
            &mut errors,
        ),
        external_id,
        key_results,
        existing: match_found,
        errors,
    }
}
