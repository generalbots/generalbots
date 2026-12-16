//! Synthetic fixture builders for the release evidence inventory self-test.

use super::constants::{APP_REGISTRY, SCHEMA, WORKSPACE_MANIFEST};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub fn self_test_entry(
    subject_kind: &str,
    subject_id: &str,
    category: &str,
    owner: &str,
    status: &str,
    revision: &str,
    date: &str,
    reference: &str,
) -> Value {
    json!({
        "subject_kind": subject_kind,
        "subject_id": subject_id,
        "category": category,
        "owner": owner,
        "supported_status": status,
        "required_evidence_class": "ci_test",
        "evidence_class": "ci_test",
        "selected_check": format!("synthetic-check:{subject_id}:{category}"),
        "check_kind": "ci_job",
        "revision": revision,
        "result": "pass",
        "date": date,
        "state": "collected",
        "reference": reference,
        "reason": "Synthetic self-test fixture; not an execution result."
    })
}

pub fn fixture_inventory(revision: &str) -> Value {
    let entry_date = "2026-12-15";
    let artifact_digest = format!("sha256:{}", "c".repeat(64));
    json!({
        "schema": SCHEMA,
        "sample": false,
        "candidate": {
            "release_tag": "v7.1.2",
            "source_commit": revision,
            "repository": "generalbots/generalbots",
            "ref": "refs/tags/v7.1.2",
            "build_run": {
                "workflow": ".github/workflows/release.yml",
                "run_id": "123456789",
                "run_attempt": "1",
                "conclusion": "success",
                "job": "build",
                "artifact_digest": artifact_digest
            },
            "inventory_basis": {
                "workspace_manifest": WORKSPACE_MANIFEST,
                "app_registry": APP_REGISTRY,
                "package_count": 2,
                "app_count": 2
            }
        },
        "policy": {"max_age_days": 30},
        "inventory_changes": {
            "new": [],
            "renamed": [],
            "merged": [],
            "retired": []
        },
        "entries": [
            self_test_entry("package", "alpha", "package", "platform", "supported", revision, entry_date, "synthetic://alpha/package"),
            self_test_entry("package", "beta", "package", "platform", "supported", revision, entry_date, "synthetic://beta/package"),
            self_test_entry("app", "about", "app", "platform", "supported", revision, entry_date, "synthetic://about/app"),
            self_test_entry("app", "chat", "app", "chat-ai", "supported", revision, entry_date, "synthetic://chat/app"),
            self_test_entry("component", "service-availability", "availability", "platform", "supported", revision, entry_date, "synthetic://component/availability"),
            self_test_entry("component", "service-recovery", "recovery", "platform", "supported", revision, entry_date, "synthetic://component/recovery"),
            self_test_entry("component", "release-deployment", "deployment", "platform", "supported", revision, entry_date, "synthetic://component/deployment")
        ]
    })
}

pub fn write_fixture_root(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root.join("alpha")).map_err(|error| error.to_string())?;
    fs::create_dir_all(root.join("beta")).map_err(|error| error.to_string())?;
    let registry = root
        .join("botserver")
        .join("src")
        .join("apps")
        .join("registry");
    fs::create_dir_all(&registry).map_err(|error| error.to_string())?;
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"alpha\", \"beta\"]\n",
    )
    .map_err(|error| error.to_string())?;
    for package in ["alpha", "beta"] {
        fs::write(
            root.join(package).join("Cargo.toml"),
            format!("[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        )
        .map_err(|error| error.to_string())?;
    }
    fs::write(
        root.join(APP_REGISTRY),
        "pub const OWNERSHIP: &[(&str, &str, AppStatus)] = &[\n    (\"about\", \"platform\", AppStatus::Supported),\n    (\"chat\", \"chat-ai\", AppStatus::Supported),\n];\n",
    )
    .map_err(|error| error.to_string())?;
    fs::write(
        registry.join("entries.rs"),
        "pub(super) fn entries() -> Vec<AppDefinition> {\n    vec![\n        app(AppSpec { id: \"about\" }),\n        app(AppSpec { id: \"chat\" }),\n    ]\n}\n",
    )
    .map_err(|error| error.to_string())?;
    fs::write(
        registry.join("entries_extra.rs"),
        "pub(super) fn entries_extra() -> Vec<AppDefinition> {\n    vec![]\n}\n",
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn mutate_entry(
    value: &mut Value,
    subject_id: &str,
    category: &str,
    field: &str,
    replacement: Value,
) -> bool {
    let Some(entries) = value.get_mut("entries").and_then(Value::as_array_mut) else {
        return false;
    };
    for entry in entries.iter_mut() {
        let Some(map) = entry.as_object_mut() else {
            continue;
        };
        if map.get("subject_id").and_then(Value::as_str) == Some(subject_id)
            && map.get("category").and_then(Value::as_str) == Some(category)
        {
            map.insert(field.to_string(), replacement);
            return true;
        }
    }
    false
}

pub fn remove_entry(value: &mut Value, subject_id: &str, category: &str) -> bool {
    let Some(entries) = value.get_mut("entries").and_then(Value::as_array_mut) else {
        return false;
    };
    let before = entries.len();
    entries.retain(|entry| {
        let matching = entry.get("subject_id").and_then(Value::as_str) == Some(subject_id)
            && entry.get("category").and_then(Value::as_str) == Some(category);
        !matching
    });
    entries.len() != before
}
