//! Deterministic candidate inventory scaffold (#4172).
//!
//! Emits one entry per derived package, per derived suite app and per global
//! availability/recovery/deployment category for an exact candidate revision.
//! Every emitted entry starts as `missing` with `result: incomplete`: the
//! scaffold never claims an observation that was not collected.

use super::constants::{APP_REGISTRY, SCHEMA, WORKSPACE_MANIFEST};
use super::date::Date;
use super::derive::Derived;
use serde_json::{json, Value};

pub const SCAFFOLD_PACKAGE_CHECK: &str = "candidate-package-control";
pub const SCAFFOLD_APP_CHECK: &str = "candidate-app-fixture";
pub const SCAFFOLD_GLOBAL_CHECK: &str = "candidate-global-category";

fn package_entry(id: &str, revision: &str, date: &str) -> Value {
    json!({
        "subject_kind": "package",
        "subject_id": id,
        "category": "package",
        "owner": "unassigned",
        "supported_status": "supported",
        "required_evidence_class": "ci_test",
        "evidence_class": "ci_test",
        "selected_check": format!("{}:{id}", SCAFFOLD_PACKAGE_CHECK),
        "check_kind": "ci_job",
        "revision": revision,
        "result": "incomplete",
        "date": date,
        "state": "missing",
        "reference": null,
        "reason": "Candidate scaffold only: assign the owning team and collect a package control outcome for this revision."
    })
}

fn app_entry(id: &str, owner: &str, status: &str, revision: &str, date: &str) -> Value {
    json!({
        "subject_kind": "app",
        "subject_id": id,
        "category": "app",
        "owner": owner,
        "supported_status": status,
        "required_evidence_class": "manual_exercise",
        "evidence_class": "manual_exercise",
        "selected_check": format!("{}:{id}", SCAFFOLD_APP_CHECK),
        "check_kind": "manual_check",
        "revision": revision,
        "result": "incomplete",
        "date": date,
        "state": "missing",
        "reference": null,
        "reason": "Candidate scaffold only: no app-level fixture outcome was collected for this revision."
    })
}

fn component_entry(
    subject_id: &str,
    category: &str,
    evidence_class: &str,
    check_kind: &str,
    revision: &str,
    date: &str,
) -> Value {
    let selected_check = format!("{}:{category}", SCAFFOLD_GLOBAL_CHECK);
    json!({
        "subject_kind": "component",
        "subject_id": subject_id,
        "category": category,
        "owner": "platform",
        "supported_status": "supported",
        "required_evidence_class": evidence_class,
        "evidence_class": evidence_class,
        "selected_check": selected_check,
        "check_kind": check_kind,
        "revision": revision,
        "result": "incomplete",
        "date": date,
        "state": "missing",
        "reference": null,
        "reason": format!("Candidate scaffold only: no `{category}` outcome was collected for this revision.")
    })
}

/// Build a complete, fail-closed inventory skeleton for `revision`.
///
/// The candidate binding is intentionally incomplete (`build_run.conclusion`
/// is `unknown`) and every entry is `missing`; an operator only promotes an
/// entry to `collected` after a real check for the same revision passes.
pub fn emit_candidate_inventory(derived: &Derived, revision: &str, today: &Date) -> Value {
    let date = today.to_string();
    let mut entries: Vec<Value> = Vec::new();
    for id in &derived.packages {
        entries.push(package_entry(id, revision, &date));
    }
    for (id, ownership) in &derived.apps {
        entries.push(app_entry(
            id,
            &ownership.owner,
            &ownership.status,
            revision,
            &date,
        ));
    }
    entries.push(component_entry(
        "service-availability",
        "availability",
        "measured_behavior",
        "local_fixture",
        revision,
        &date,
    ));
    entries.push(component_entry(
        "service-recovery",
        "recovery",
        "manual_exercise",
        "manual_check",
        revision,
        &date,
    ));
    entries.push(component_entry(
        "release-deployment",
        "deployment",
        "ci_test",
        "ci_job",
        revision,
        &date,
    ));
    json!({
        "schema": SCHEMA,
        "sample": false,
        "candidate": {
            "release_tag": "v0.0.0-candidate",
            "source_commit": revision,
            "repository": "generalbots/generalbots",
            "ref": "refs/heads/candidate",
            "build_run": {
                "workflow": ".github/workflows/release.yml",
                "run_id": "0",
                "run_attempt": "0",
                "conclusion": "unknown"
            },
            "inventory_basis": {
                "workspace_manifest": WORKSPACE_MANIFEST,
                "app_registry": APP_REGISTRY,
                "package_count": derived.packages.len(),
                "app_count": derived.apps.len()
            }
        },
        "policy": {
            "max_age_days": 30
        },
        "inventory_changes": {
            "new": [],
            "renamed": [],
            "merged": [],
            "retired": []
        },
        "entries": entries
    })
}

#[cfg(test)]
mod tests {
    use super::super::date::parse_date;
    use super::super::derive::derive_inventory;
    use super::super::entries::validate_inventory;
    use super::super::repo_root;
    use super::emit_candidate_inventory;

    #[test]
    fn emitted_candidate_inventory_covers_every_derived_package_and_app() {
        let root = repo_root();
        let derived = match derive_inventory(&root) {
            Ok(derived) => derived,
            Err(error) => {
                assert!(false, "cannot derive committed inventory: {error}");
                return;
            }
        };
        let revision = "a".repeat(40);
        let today = match parse_date("2026-12-16") {
            Some(date) => date,
            None => {
                assert!(false, "2026-12-16 must parse as a date");
                return;
            }
        };
        let value = emit_candidate_inventory(&derived, &revision, &today);
        let entries = match value.get("entries").and_then(serde_json::Value::as_array) {
            Some(entries) => entries,
            None => {
                assert!(false, "emitted scaffold must contain an entries array");
                return;
            }
        };
        assert_eq!(
            entries.len(),
            derived.packages.len() + derived.apps.len() + 3
        );
        let mut packages = std::collections::BTreeSet::new();
        let mut apps = std::collections::BTreeSet::new();
        let mut categories = std::collections::BTreeSet::new();
        for entry in entries {
            assert_eq!(
                entry.get("state").and_then(serde_json::Value::as_str),
                Some("missing")
            );
            assert_eq!(
                entry.get("result").and_then(serde_json::Value::as_str),
                Some("incomplete")
            );
            assert!(entry.get("reference").map(serde_json::Value::is_null) == Some(true));
            let kind = entry
                .get("subject_kind")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let id = entry
                .get("subject_id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            match kind {
                "package" => {
                    assert!(packages.insert(id.to_string()));
                }
                "app" => {
                    assert!(apps.insert(id.to_string()));
                    match derived.apps.get(id) {
                        Some(ownership) => {
                            assert_eq!(
                                entry.get("owner").and_then(serde_json::Value::as_str),
                                Some(ownership.owner.as_str())
                            );
                            assert_eq!(
                                entry
                                    .get("supported_status")
                                    .and_then(serde_json::Value::as_str),
                                Some(ownership.status.as_str())
                            );
                        }
                        None => assert!(false, "emitted app `{id}` is not derived"),
                    }
                }
                "component" => {
                    if let Some(category) = entry
                        .get("category")
                        .and_then(serde_json::Value::as_str)
                    {
                        categories.insert(category.to_string());
                    }
                }
                other => assert!(false, "unexpected subject kind `{other}`"),
            }
        }
        assert_eq!(packages, derived.packages);
        assert_eq!(apps.len(), derived.apps.len());
        assert!(categories.contains("availability"));
        assert!(categories.contains("recovery"));
        assert!(categories.contains("deployment"));
        assert_eq!(
            value
                .pointer("/candidate/inventory_basis/package_count")
                .and_then(serde_json::Value::as_u64),
            Some(derived.packages.len() as u64)
        );
        assert_eq!(
            value
                .pointer("/candidate/inventory_basis/app_count")
                .and_then(serde_json::Value::as_u64),
            Some(derived.apps.len() as u64)
        );
        let errors = validate_inventory(&value, &derived, &revision, today);
        assert!(errors.iter().any(|error| error.contains("state is `missing`")));
        assert!(errors.iter().any(|error| error.contains("not `success`")));
        assert!(errors
            .iter()
            .any(|error| error.contains("not an assigned owner")));
        assert!(!errors
            .iter()
            .any(|error| error.contains("is not in the candidate")));
        assert!(!errors
            .iter()
            .any(|error| error.contains("duplicate evidence entry")));
    }
}
