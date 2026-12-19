//! Inventory shape, candidate binding, policy and change accounting validation.

use super::constants::{
    APP_REGISTRY, CONCLUSIONS, SUBJECT_KINDS, WORKSPACE_MANIFEST,
};
use super::derive::Derived;
use serde_json::{Map, Value};

pub fn req_str<'a>(
    map: &'a Map<String, Value>,
    key: &str,
    where_: &str,
    errors: &mut Vec<String>,
) -> Option<&'a str> {
    match map.get(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text),
        Some(Value::String(_)) => {
            errors.push(format!("{where_}.{key}: must be non-empty"));
            None
        }
        Some(_) => {
            errors.push(format!("{where_}.{key}: must be a non-empty string"));
            None
        }
        None => {
            errors.push(format!("{where_}.{key}: missing required field"));
            None
        }
    }
}

pub fn req_enum<'a>(
    map: &'a Map<String, Value>,
    key: &str,
    allowed: &[&str],
    where_: &str,
    errors: &mut Vec<String>,
) -> Option<&'a str> {
    let value = req_str(map, key, where_, errors)?;
    if allowed.contains(&value) {
        Some(value)
    } else {
        errors.push(format!(
            "{where_}.{key}: `{value}` is not one of {}",
            allowed.join(", ")
        ));
        None
    }
}

pub fn check_unknown_keys(
    map: &Map<String, Value>,
    allowed: &[&str],
    where_: &str,
    errors: &mut Vec<String>,
) {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            errors.push(format!("{where_}: unknown field `{key}`"));
        }
    }
}

fn validate_build_run(value: Option<&Value>, errors: &mut Vec<String>) {
    let Some(map) = value.and_then(Value::as_object) else {
        errors.push("candidate.build_run: must be an object".to_string());
        return;
    };
    check_unknown_keys(
        map,
        &[
            "workflow",
            "run_id",
            "run_attempt",
            "conclusion",
            "job",
            "artifact_digest",
        ],
        "candidate.build_run",
        errors,
    );
    let _ = req_str(map, "workflow", "candidate.build_run", errors);
    for key in ["run_id", "run_attempt"] {
        match req_str(map, key, "candidate.build_run", errors) {
            Some(value) if value.bytes().all(|byte| byte.is_ascii_digit()) => {}
            Some(value) => errors.push(format!(
                "candidate.build_run.{key}: `{value}` must contain digits only"
            )),
            None => {}
        }
    }
    if let Some(conclusion) = req_enum(
        map,
        "conclusion",
        &CONCLUSIONS,
        "candidate.build_run",
        errors,
    ) {
        if conclusion != "success" {
            errors.push(format!(
                "candidate.build_run.conclusion is `{conclusion}`, not `success`; the candidate build is not eligible for release evidence"
            ));
        }
    }
    if let Some(job) = map.get("job") {
        match job {
            Value::String(text) if !text.trim().is_empty() => {}
            _ => errors.push("candidate.build_run.job: must be a non-empty string".to_string()),
        }
    }
    if let Some(digest) = map.get("artifact_digest") {
        let valid = digest
            .as_str()
            .and_then(|text| text.strip_prefix("sha256:"))
            .map(super::constants::is_hex64)
            .unwrap_or(false);
        if !valid {
            errors.push(
                "candidate.build_run.artifact_digest: must be sha256:<64 lowercase hex>".to_string(),
            );
        }
    }
}

fn validate_inventory_basis(
    value: Option<&Value>,
    derived: &Derived,
    errors: &mut Vec<String>,
) {
    let Some(map) = value.and_then(Value::as_object) else {
        errors.push("candidate.inventory_basis: must be an object".to_string());
        return;
    };
    check_unknown_keys(
        map,
        &[
            "workspace_manifest",
            "app_registry",
            "package_count",
            "app_count",
        ],
        "candidate.inventory_basis",
        errors,
    );
    for (key, expected) in [
        ("workspace_manifest", WORKSPACE_MANIFEST),
        ("app_registry", APP_REGISTRY),
    ] {
        match req_str(map, key, "candidate.inventory_basis", errors) {
            Some(actual) if actual != expected => errors.push(format!(
                "candidate.inventory_basis.{key}: `{actual}` must be `{expected}`"
            )),
            _ => {}
        }
    }
    for (key, actual) in [
        ("package_count", derived.packages.len()),
        ("app_count", derived.apps.len()),
    ] {
        match map.get(key).and_then(Value::as_u64) {
            Some(value) if value == actual as u64 => {}
            Some(value) => errors.push(format!(
                "candidate.inventory_basis.{key}: record says {value}, but candidate revision derives {actual}; refresh the inventory record from the candidate revision"
            )),
            None => errors.push(format!(
                "candidate.inventory_basis.{key}: must be a non-negative integer equal to {actual}"
            )),
        }
    }
}

pub fn validate_candidate(
    value: Option<&Value>,
    derived: &Derived,
    expected_revision: &str,
    errors: &mut Vec<String>,
) -> String {
    let Some(map) = value.and_then(Value::as_object) else {
        errors.push("candidate: must be an object".to_string());
        return expected_revision.to_string();
    };
    check_unknown_keys(
        map,
        &[
            "release_tag",
            "source_commit",
            "repository",
            "ref",
            "build_run",
            "inventory_basis",
        ],
        "candidate",
        errors,
    );
    let release_tag = req_str(map, "release_tag", "candidate", errors);
    if let Some(tag) = release_tag {
        if !super::constants::is_release_tag(tag) {
            errors.push(format!(
                "candidate.release_tag: `{tag}` must be vMAJOR.MINOR.PATCH with an optional suffix"
            ));
        }
    }
    let source_commit = match map.get("source_commit") {
        Some(Value::String(commit)) if super::constants::is_hex40(commit) => {
            if commit != expected_revision {
                errors.push(format!(
                    "candidate.source_commit: `{commit}` does not match candidate revision `{expected_revision}`"
                ));
            }
            commit.clone()
        }
        Some(Value::String(commit)) => {
            errors.push(format!(
                "candidate.source_commit: `{commit}` must be 40 lowercase hex characters"
            ));
            expected_revision.to_string()
        }
        Some(_) => {
            errors.push("candidate.source_commit: must be a 40-character hex string".to_string());
            expected_revision.to_string()
        }
        None => {
            errors.push("candidate.source_commit: missing required field".to_string());
            expected_revision.to_string()
        }
    };
    let _ = req_str(map, "repository", "candidate", errors);
    if let Some(reference) = req_str(map, "ref", "candidate", errors) {
        if let (Some(tag), Some(tag_ref)) = (release_tag, reference.strip_prefix("refs/tags/")) {
            if tag_ref != tag {
                errors.push(format!(
                    "candidate.ref: `{reference}` does not match release_tag `{tag}`"
                ));
            }
        }
    }
    validate_build_run(map.get("build_run"), errors);
    validate_inventory_basis(map.get("inventory_basis"), derived, errors);
    source_commit
}

pub fn validate_policy(value: Option<&Value>, errors: &mut Vec<String>) -> i64 {
    let Some(map) = value.and_then(Value::as_object) else {
        errors.push("policy: must be an object".to_string());
        return 30;
    };
    check_unknown_keys(map, &["max_age_days"], "policy", errors);
    match map.get("max_age_days").and_then(Value::as_i64) {
        Some(days) if (1..=365).contains(&days) => days,
        Some(days) => {
            errors.push(format!(
                "policy.max_age_days: {days} must be between 1 and 365"
            ));
            30
        }
        None => {
            errors.push("policy.max_age_days: must be an integer between 1 and 365".to_string());
            30
        }
    }
}

fn derived_presence(kind: &str, id: &str, derived: &Derived) -> Option<bool> {
    match kind {
        "package" => Some(derived.packages.contains(id)),
        "app" => Some(derived.apps.contains_key(id)),
        _ => None,
    }
}

pub fn validate_changes(value: Option<&Value>, derived: &Derived, errors: &mut Vec<String>) {
    let Some(map) = value.and_then(Value::as_object) else {
        errors.push("inventory_changes: must be an object".to_string());
        return;
    };
    check_unknown_keys(
        map,
        &["new", "renamed", "merged", "retired"],
        "inventory_changes",
        errors,
    );
    for section in ["new", "renamed", "merged", "retired"] {
        match map.get(section) {
            Some(Value::Array(_)) => {}
            _ => errors.push(format!("inventory_changes.{section}: must be an array")),
        }
    }

    if let Some(Value::Array(items)) = map.get("new") {
        for (index, item) in items.iter().enumerate() {
            let where_ = format!("inventory_changes.new[{index}]");
            let Some(record) = item.as_object() else {
                errors.push(format!("{where_}: must be an object"));
                continue;
            };
            check_unknown_keys(record, &["id", "kind", "reason"], &where_, errors);
            let id = req_str(record, "id", &where_, errors);
            let kind = req_enum(record, "kind", &SUBJECT_KINDS, &where_, errors);
            let _ = req_str(record, "reason", &where_, errors);
            if let (Some(id), Some(kind)) = (id, kind) {
                if matches!(derived_presence(kind, id, derived), Some(false)) {
                    errors.push(format!(
                        "{where_}: new {kind} `{id}` is not present in the candidate inventory"
                    ));
                }
            }
        }
    }

    if let Some(Value::Array(items)) = map.get("renamed") {
        for (index, item) in items.iter().enumerate() {
            let where_ = format!("inventory_changes.renamed[{index}]");
            let Some(record) = item.as_object() else {
                errors.push(format!("{where_}: must be an object"));
                continue;
            };
            check_unknown_keys(record, &["from", "to", "kind", "reason"], &where_, errors);
            let from = req_str(record, "from", &where_, errors);
            let to = req_str(record, "to", &where_, errors);
            let kind = req_enum(record, "kind", &SUBJECT_KINDS, &where_, errors);
            let _ = req_str(record, "reason", &where_, errors);
            if let (Some(from), Some(to), Some(kind)) = (from, to, kind) {
                if from == to {
                    errors.push(format!("{where_}: rename source and target are both `{to}`"));
                }
                if matches!(derived_presence(kind, to, derived), Some(false)) {
                    errors.push(format!(
                        "{where_}: renamed target {kind} `{to}` is not present in the candidate inventory"
                    ));
                }
                if matches!(derived_presence(kind, from, derived), Some(true)) {
                    errors.push(format!(
                        "{where_}: rename source {kind} `{from}` is still present in the candidate inventory"
                    ));
                }
            }
        }
    }

    if let Some(Value::Array(items)) = map.get("merged") {
        for (index, item) in items.iter().enumerate() {
            let where_ = format!("inventory_changes.merged[{index}]");
            let Some(record) = item.as_object() else {
                errors.push(format!("{where_}: must be an object"));
                continue;
            };
            check_unknown_keys(record, &["from", "into", "kind", "reason"], &where_, errors);
            let into = req_str(record, "into", &where_, errors);
            let kind = req_enum(record, "kind", &SUBJECT_KINDS, &where_, errors);
            let _ = req_str(record, "reason", &where_, errors);
            let mut from_ids: Vec<String> = Vec::new();
            match record.get("from") {
                Some(Value::Array(sources)) if sources.len() >= 2 => {
                    for source in sources {
                        match source.as_str() {
                            Some(text) if !text.trim().is_empty() => {
                                from_ids.push(text.to_string())
                            }
                            _ => errors.push(format!(
                                "{where_}.from: every merged source must be a non-empty string"
                            )),
                        }
                    }
                }
                Some(Value::Array(_)) => errors.push(format!(
                    "{where_}.from: must list at least two merged sources"
                )),
                _ => errors.push(format!("{where_}.from: must be an array of strings")),
            }
            if let Some(kind) = kind {
                if let Some(into) = into {
                    if matches!(derived_presence(kind, into, derived), Some(false)) {
                        errors.push(format!(
                            "{where_}: merged target {kind} `{into}` is not present in the candidate inventory"
                        ));
                    }
                    if from_ids.iter().any(|source| source == into) {
                        errors.push(format!(
                            "{where_}: merged target `{into}` cannot also be a merged source"
                        ));
                    }
                    let mut unique_sources = std::collections::BTreeSet::new();
                    for source in &from_ids {
                        if !unique_sources.insert(source.as_str()) {
                            errors.push(format!(
                                "{where_}.from: merged source `{source}` is listed more than once"
                            ));
                        }
                        if matches!(derived_presence(kind, source, derived), Some(true)) {
                            errors.push(format!(
                                "{where_}: merged source {kind} `{source}` is still present in the candidate inventory"
                            ));
                        }
                    }
                }
            }
        }
    }

    if let Some(Value::Array(items)) = map.get("retired") {
        for (index, item) in items.iter().enumerate() {
            let where_ = format!("inventory_changes.retired[{index}]");
            let Some(record) = item.as_object() else {
                errors.push(format!("{where_}: must be an object"));
                continue;
            };
            check_unknown_keys(record, &["id", "kind", "reason"], &where_, errors);
            let id = req_str(record, "id", &where_, errors);
            let kind = req_enum(record, "kind", &SUBJECT_KINDS, &where_, errors);
            let _ = req_str(record, "reason", &where_, errors);
            if let (Some(id), Some(kind)) = (id, kind) {
                if matches!(derived_presence(kind, id, derived), Some(true)) {
                    errors.push(format!(
                        "{where_}: retired {kind} `{id}` is still present in the candidate inventory"
                    ));
                }
            }
        }
    }
}
