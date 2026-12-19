//! Evidence-entry validation, freshness checks and required coverage.

use super::constants::{
    CATEGORIES, CHECK_KINDS, ENTRY_FIELDS, EVIDENCE_CLASSES, GLOBAL_CATEGORIES, RESULTS,
    STATES, SUBJECT_KINDS, SUPPORTED_STATUSES,
};
use super::date::{days_from_civil, parse_date, Date};
use super::derive::Derived;
use super::validate::{
    check_unknown_keys, req_enum, req_str, validate_candidate, validate_changes,
    validate_policy,
};
use serde_json::Value;
use std::collections::BTreeSet;

fn looks_like_procedure_name(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    lower.starts_with(".github/workflows/")
        || lower.ends_with(".yml")
        || lower.ends_with(".yaml")
        || lower.ends_with(".md")
        || lower.starts_with("workflow:")
        || lower.starts_with("runbook:")
        || lower.starts_with("procedure:")
}

pub fn validate_inventory(
    value: &Value,
    derived: &Derived,
    expected_revision: &str,
    today: Date,
) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let Some(obj) = value.as_object() else {
        return vec!["inventory record must be a JSON object".to_string()];
    };
    check_unknown_keys(
        obj,
        &[
            "schema",
            "sample",
            "candidate",
            "policy",
            "inventory_changes",
            "entries",
        ],
        "inventory",
        &mut errors,
    );
    match obj.get("schema") {
        Some(Value::String(schema)) if schema == super::constants::SCHEMA => {}
        Some(Value::String(schema)) => errors.push(format!(
            "inventory.schema: `{schema}` must be `{}`",
            super::constants::SCHEMA
        )),
        _ => errors.push(format!(
            "inventory.schema: missing or invalid schema (expected `{}`)",
            super::constants::SCHEMA
        )),
    }
    match obj.get("sample") {
        Some(Value::Bool(true)) => errors.push(
            "inventory.sample: synthetic sample records cannot satisfy a release decision; false is required for operator evidence records"
                .to_string(),
        ),
        Some(Value::Bool(false)) => {}
        _ => errors.push("inventory.sample: must be a boolean".to_string()),
    }
    let candidate_commit = validate_candidate(
        obj.get("candidate"),
        derived,
        expected_revision,
        &mut errors,
    );
    let build_workflow = obj
        .get("candidate")
        .and_then(Value::as_object)
        .and_then(|candidate| candidate.get("build_run"))
        .and_then(Value::as_object)
        .and_then(|build_run| build_run.get("workflow"))
        .and_then(Value::as_str);
    let max_age_days = validate_policy(obj.get("policy"), &mut errors);
    validate_changes(obj.get("inventory_changes"), derived, &mut errors);

    let mut seen_entries: BTreeSet<String> = BTreeSet::new();
    let mut satisfied_packages: BTreeSet<String> = BTreeSet::new();
    let mut satisfied_apps: BTreeSet<String> = BTreeSet::new();
    let mut satisfied_categories: BTreeSet<String> = BTreeSet::new();

    match obj.get("entries") {
        Some(Value::Array(entries)) => {
            if entries.is_empty() {
                errors.push("inventory.entries: at least one evidence entry is required".to_string());
            }
            for (index, entry) in entries.iter().enumerate() {
                let where_ = format!("entries[{index}]");
                let errors_before = errors.len();
                let Some(map) = entry.as_object() else {
                    errors.push(format!("{where_}: must be an object"));
                    continue;
                };
                check_unknown_keys(map, &ENTRY_FIELDS, &where_, &mut errors);
                let subject_kind =
                    req_enum(map, "subject_kind", &SUBJECT_KINDS, &where_, &mut errors);
                let subject_id = req_str(map, "subject_id", &where_, &mut errors);
                let category = req_enum(map, "category", &CATEGORIES, &where_, &mut errors);
                let owner = req_str(map, "owner", &where_, &mut errors);
                let supported_status = req_enum(
                    map,
                    "supported_status",
                    &SUPPORTED_STATUSES,
                    &where_,
                    &mut errors,
                );
                if let Some(owner) = owner {
                    if owner == "unassigned" || owner == "unowned" {
                        errors.push(format!(
                            "{where_}.owner: `{owner}` is not an assigned owner; record the responsible team"
                        ));
                    }
                }
                let required_evidence_class = req_enum(
                    map,
                    "required_evidence_class",
                    &EVIDENCE_CLASSES,
                    &where_,
                    &mut errors,
                );
                let evidence_class = req_enum(
                    map,
                    "evidence_class",
                    &EVIDENCE_CLASSES,
                    &where_,
                    &mut errors,
                );
                let selected_check = req_str(map, "selected_check", &where_, &mut errors);
                let _ = req_enum(map, "check_kind", &CHECK_KINDS, &where_, &mut errors);
                let revision = match map.get("revision") {
                    Some(Value::String(text)) if super::constants::is_hex40(text) => {
                        Some(text.clone())
                    }
                    Some(Value::String(text)) => {
                        errors.push(format!(
                            "{where_}.revision: `{text}` must be 40 lowercase hex characters"
                        ));
                        None
                    }
                    Some(Value::Null) => None,
                    Some(_) => {
                        errors.push(format!(
                            "{where_}.revision: must be a 40-character hex string or null"
                        ));
                        None
                    }
                    None => {
                        errors.push(format!("{where_}.revision: missing required field"));
                        None
                    }
                };
                let result = req_enum(map, "result", &RESULTS, &where_, &mut errors);
                let state = req_enum(map, "state", &STATES, &where_, &mut errors);
                let reason = req_str(map, "reason", &where_, &mut errors);
                let date = match map
                    .get("date")
                    .and_then(Value::as_str)
                    .and_then(parse_date)
                {
                    Some(date) => {
                        if date > today {
                            errors.push(format!(
                                "{where_}.date: {date} is after the check date {today}; future evidence is invalid"
                            ));
                        }
                        Some(date)
                    }
                    None => {
                        errors.push(format!(
                            "{where_}.date: must be a real ISO date (YYYY-MM-DD)"
                        ));
                        None
                    }
                };
                let reference = match map.get("reference") {
                    Some(Value::Null) => None,
                    Some(Value::String(text)) => {
                        if super::constants::valid_reference(text) {
                            Some(text.clone())
                        } else {
                            errors.push(format!(
                                "{where_}.reference: `{text}` must use an allowed sanitized prefix and contain no whitespace or '@'"
                            ));
                            None
                        }
                    }
                    Some(_) => {
                        errors.push(format!(
                            "{where_}.reference: must be a sanitized string or null"
                        ));
                        None
                    }
                    None => {
                        errors.push(format!("{where_}.reference: missing required field"));
                        None
                    }
                };

                let mut subject_ok = true;
                if let (Some(kind), Some(id)) = (subject_kind, subject_id) {
                    match kind {
                        "package" => {
                            if !derived.packages.contains(id) {
                                errors.push(format!(
                                    "{where_}: package `{id}` is not in the candidate workspace inventory"
                                ));
                                subject_ok = false;
                            }
                        }
                        "app" => match derived.apps.get(id) {
                            None => {
                                errors.push(format!(
                                    "{where_}: app `{id}` is not in the candidate app inventory"
                                ));
                                subject_ok = false;
                            }
                            Some(owned) => {
                                if let Some(owner) = owner {
                                    if owner != owned.owner {
                                        errors.push(format!(
                                            "{where_}: app `{id}` owner `{owner}` does not match registry owner `{}`",
                                            owned.owner
                                        ));
                                        subject_ok = false;
                                    }
                                }
                                if let Some(status) = supported_status {
                                    if status != owned.status {
                                        errors.push(format!(
                                            "{where_}: app `{id}` supported_status `{status}` does not match registry status `{}`",
                                            owned.status
                                        ));
                                        subject_ok = false;
                                    }
                                }
                            }
                        },
                        "component" => {}
                        _ => {}
                    }
                    if let Some(category) = category {
                        let compatible = match (kind, category) {
                            ("package", "package") => true,
                            ("app", "app") => true,
                            ("component", "availability")
                            | ("component", "recovery")
                            | ("component", "deployment") => true,
                            _ => false,
                        };
                        if !compatible {
                            errors.push(format!(
                                "{where_}: {kind} subject cannot use category `{category}`; package subjects use `package`, app subjects use `app`, and component subjects use availability, recovery or deployment"
                            ));
                            subject_ok = false;
                        }
                    }
                    if let (Some(category), Some(check), Some(result), Some(state)) = (
                        category,
                        selected_check,
                        result,
                        state,
                    ) {
                        let duplicate_key = format!("{kind}|{id}|{category}|{check}");
                        if !seen_entries.insert(duplicate_key) {
                            errors.push(format!(
                                "{where_}: duplicate evidence entry for {kind} `{id}` category `{category}` check `{check}`"
                            ));
                        }
                    }
                }

                if let (Some(required), Some(actual)) =
                    (required_evidence_class, evidence_class)
                {
                    if required != actual {
                        errors.push(format!(
                            "{where_}: evidence_class `{actual}` does not match required_evidence_class `{required}`"
                        ));
                    }
                }
                if evidence_class == Some("written_procedure") && state == Some("collected") {
                    errors.push(format!(
                        "{where_}: a written procedure cannot satisfy collected release evidence"
                    ));
                }

                match state {
                    Some("collected") => {
                        match &revision {
                            Some(commit) if commit == &candidate_commit => {}
                            Some(commit) => errors.push(format!(
                                "{where_}: collected evidence revision `{commit}` does not match candidate source_commit `{candidate_commit}`"
                            )),
                            None => errors.push(format!(
                                "{where_}: collected evidence must record the candidate revision"
                            )),
                        }
                        if let Some(result) = result {
                            if result != "pass" {
                                errors.push(format!(
                                    "{where_}: collected evidence result is `{result}`; a failed, skipped or incomplete observation remains a gap"
                                ));
                            }
                        }
                        if let Some(check) = selected_check {
                            let trimmed = check.trim();
                            if build_workflow == Some(trimmed) || looks_like_procedure_name(trimmed) {
                                errors.push(format!(
                                    "{where_}.selected_check: `{check}` is a workflow or runbook name, not an executed job or check"
                                ));
                            }
                        }
                        if reference.is_none() {
                            errors.push(format!(
                                "{where_}: collected evidence requires a sanitized reference"
                            ));
                        }
                        if let Some(date) = date {
                            if date <= today {
                                let age = days_from_civil(today) - days_from_civil(date);
                                if age > max_age_days {
                                    errors.push(format!(
                                        "{where_}: collected evidence dated {date} is stale ({age} days > max_age_days {max_age_days}); record state `stale`"
                                    ));
                                }
                            }
                        }
                    }
                    Some("missing") => {
                        if let Some(result) = result {
                            if result != "incomplete" && result != "skipped" {
                                errors.push(format!(
                                    "{where_}: missing evidence must have result `incomplete` or `skipped`, not `{result}`"
                                ));
                            }
                        }
                        errors.push(format!(
                            "{where_}: evidence state is `missing` ({}); missing evidence stays incomplete",
                            reason.unwrap_or("no reason recorded")
                        ));
                    }
                    Some("stale") => {
                        if revision.is_none() {
                            errors.push(format!(
                                "{where_}: stale evidence must record the prior revision"
                            ));
                        }
                        errors.push(format!(
                            "{where_}: evidence state is `stale` ({}); stale evidence never carries forward",
                            reason.unwrap_or("no reason recorded")
                        ));
                    }
                    _ => {}
                }

                if errors.len() == errors_before
                    && subject_ok
                    && state == Some("collected")
                    && result == Some("pass")
                {
                    match (subject_kind, category, subject_id) {
                        (Some("package"), Some("package"), Some(id)) => {
                            satisfied_packages.insert(id.to_string());
                        }
                        (Some("app"), Some("app"), Some(id)) => {
                            satisfied_apps.insert(id.to_string());
                        }
                        (Some("component"), Some(category), Some(_))
                            if GLOBAL_CATEGORIES.contains(&category) =>
                        {
                            satisfied_categories.insert(category.to_string());
                        }
                        _ => {}
                    }
                }
            }
        }
        _ => errors.push("inventory.entries: must be an array".to_string()),
    }

    for id in &derived.packages {
        if !satisfied_packages.contains(id) {
            errors.push(format!(
                "candidate package `{id}` lacks collected, current, passing `package` evidence"
            ));
        }
    }
    for id in derived.apps.keys() {
        if !satisfied_apps.contains(id) {
            errors.push(format!(
                "candidate app `{id}` lacks collected, current, passing `app` evidence"
            ));
        }
    }
    for category in GLOBAL_CATEGORIES {
        if !satisfied_categories.contains(category) {
            errors.push(format!(
                "candidate lacks collected, current, passing `{category}` component evidence"
            ));
        }
    }
    errors
}
