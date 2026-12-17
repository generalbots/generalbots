//! Additional change-accounting and candidate scaffold self-test cases (#4172).

use super::date::Date;
use super::derive::Derived;
use super::emit::emit_candidate_inventory;
use super::entries::validate_inventory;
use super::selftest_fixture::mutate_entry;
use serde_json::{json, Value};

pub type Case = (String, Vec<String>, Option<&'static str>);

pub fn extra_checks(base: &Value, derived: &Derived, revision: &str, today: Date) -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();

    let mut copy = base.clone();
    if let Some(changes) = copy
        .get_mut("inventory_changes")
        .and_then(Value::as_object_mut)
    {
        changes.insert(
            "new".to_string(),
            json!([{"id": "new-component", "kind": "component", "reason": "Synthetic fixture."}]),
        );
        changes.insert(
            "renamed".to_string(),
            json!([{"from": "old-name", "to": "new-name", "kind": "component", "reason": "Synthetic fixture."}]),
        );
        changes.insert(
            "merged".to_string(),
            json!([{"from": ["old-a", "old-b"], "into": "new-merged", "kind": "component", "reason": "Synthetic fixture."}]),
        );
        changes.insert(
            "retired".to_string(),
            json!([{"id": "old-component", "kind": "component", "reason": "Synthetic fixture."}]),
        );
    }
    cases.push((
        "component inventory changes are accounted for".to_string(),
        validate_inventory(&copy, derived, revision, today),
        None,
    ));

    let mut copy = base.clone();
    let _ = mutate_entry(&mut copy, "alpha", "package", "owner", json!("unassigned"));
    cases.push((
        "unassigned owner fails closed".to_string(),
        validate_inventory(&copy, derived, revision, today),
        Some("not an assigned owner"),
    ));

    let mut copy = base.clone();
    if let Some(changes) = copy
        .get_mut("inventory_changes")
        .and_then(Value::as_object_mut)
    {
        changes.insert(
            "renamed".to_string(),
            json!([{"from": "old-chat", "to": "missing-app", "kind": "app", "reason": "Synthetic fixture."}]),
        );
    }
    cases.push((
        "renamed target must exist in candidate".to_string(),
        validate_inventory(&copy, derived, revision, today),
        Some("renamed target app `missing-app` is not present"),
    ));

    let mut copy = base.clone();
    if let Some(changes) = copy
        .get_mut("inventory_changes")
        .and_then(Value::as_object_mut)
    {
        changes.insert(
            "merged".to_string(),
            json!([{"from": ["alpha", "alpha"], "into": "beta", "kind": "package", "reason": "Synthetic fixture."}]),
        );
    }
    cases.push((
        "merged source cannot be listed twice".to_string(),
        validate_inventory(&copy, derived, revision, today),
        Some("merged source `alpha` is listed more than once"),
    ));

    let mut copy = base.clone();
    if let Some(changes) = copy
        .get_mut("inventory_changes")
        .and_then(Value::as_object_mut)
    {
        changes.insert(
            "merged".to_string(),
            json!([{"from": ["alpha", "beta"], "into": "beta", "kind": "package", "reason": "Synthetic fixture."}]),
        );
    }
    cases.push((
        "merged target cannot also be a merged source".to_string(),
        validate_inventory(&copy, derived, revision, today),
        Some("cannot also be a merged source"),
    ));

    let emitted = emit_candidate_inventory(derived, revision, &today);
    let scaffold_entries = emitted
        .get("entries")
        .and_then(Value::as_array)
        .map(|items| items.len())
        .unwrap_or(0);
    let scaffold_all_missing = emitted
        .get("entries")
        .and_then(Value::as_array)
        .map(|items| {
            items.iter().all(|entry| {
                entry.get("state").and_then(Value::as_str) == Some("missing")
                    && entry.get("result").and_then(Value::as_str) == Some("incomplete")
                    && entry.get("reference").map(Value::is_null) == Some(true)
            })
        })
        .unwrap_or(false);
    cases.push((
        "candidate scaffold fails closed on missing evidence".to_string(),
        validate_inventory(&emitted, derived, revision, today),
        Some("state is `missing`"),
    ));
    cases.push((
        "candidate scaffold does not claim a successful build".to_string(),
        validate_inventory(&emitted, derived, revision, today),
        Some("not `success`"),
    ));
    let expected_scaffold_entries = derived.packages.len() + derived.apps.len() + 3;
    let mut coverage_errors: Vec<String> = Vec::new();
    if scaffold_entries != expected_scaffold_entries {
        coverage_errors.push(format!(
            "candidate scaffold coverage: expected {expected_scaffold_entries} entries, got {scaffold_entries}"
        ));
    }
    cases.push((
        "candidate scaffold covers every derived subject".to_string(),
        coverage_errors,
        None,
    ));
    let mut missing_errors: Vec<String> = Vec::new();
    if !scaffold_all_missing {
        missing_errors.push(
            "candidate scaffold entries must all be missing, incomplete and have no reference"
                .to_string(),
        );
    }
    cases.push((
        "candidate scaffold entries are all missing and incomplete".to_string(),
        missing_errors,
        None,
    ));

    cases
}
