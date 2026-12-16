//! Rust port of scripts/tests/test_office_readiness_3727.py.

use crate::readiness::{cli, evaluate, render_text};
use crate::readiness_manifest::{
    load_manifest, validate_manifest, REQUIRED_CLAIMS,
};
use crate::report::repo_root;
use crate::tests_common::TempDir;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

fn build() -> Value {
    json!({"revision": "abc1234", "dirty": false})
}

fn required_claim() -> Value {
    json!({
        "id": "synthetic-claim",
        "section": "chat",
        "owners": [3706],
        "title": "synthetic claim",
        "acceptance": "the synthetic evidence passes",
        "required_class": "offline",
        "requires": ["ev-one"],
        "support": [],
    })
}

fn claim(required_class: &str, requires: Vec<&str>, support: Vec<&str>) -> Value {
    let mut value = required_claim();
    value["required_class"] = json!(required_class);
    value["requires"] = json!(requires);
    value["support"] = json!(support);
    value
}

fn command_evidence(expression: &str) -> Value {
    json!({
        "id": "ev-one",
        "kind": "command",
        "class": "offline",
        "command": ["python3", "-c", expression],
        "timeout_s": 10,
        "require_output": [],
        "forbid_output": [],
        "gap_output": [],
    })
}

fn manifest(claim_value: Value, evidence: Vec<Value>) -> Value {
    json!({
        "version": 1,
        "issue": 3727,
        "baseline_revision": "1921c5f1f",
        "claims": [claim_value],
        "evidence": evidence,
    })
}

fn decision_record() -> Value {
    json!({
        "schema": "decision-v1",
        "issue": 3727,
        "measured": true,
        "slo_ref": "ops/office-slo.yaml",
        "build": {"revision": "abc1234", "dirty": false},
        "fixture": {
            "sha256": "a".repeat(64),
            "bytes": 50000000,
            "counts": {"sheets": 1, "rows": 5000, "cells": 250000},
            "cells": 250000,
            "formulas": 1000,
            "pages": 400,
            "slides": 100,
        },
        "scale": {"accounts": 10000, "sessions": 10000, "editors": 5, "active_editors": 5},
        "profile": {
            "node": "4vcpu-16gb",
            "client": "chromium-120/linux",
            "user_mix": "5 independent synthetic accounts",
        },
        "measurements": {
            "p95_ms": 90,
            "p99_ms": 120,
            "first_useful_edit_ms": 800,
            "memory_high_water_mb": 210,
            "duration_s": 600,
            "scroll_fps": 60,
            "keystroke_p95_ms": 16,
        },
        "edits": {"accepted": 120, "durable": 120, "discrepancies": 0},
        "refusal": {"behavior": "over-cap import refused with a typed 413"},
        "decision": "supported",
        "evidence_ref": "repo:ops/evidence/3727/test.json",
        "tested_at": "2026-12-15T00:00:00Z",
    })
}

fn decision_spec() -> Value {
    json!({
        "id": "ev-one",
        "kind": "artifact",
        "class": "staging",
        "schema": "decision-v1",
        "path": "record.json",
        "required_fields": [
            "issue", "slo_ref", "measured", "build.revision", "build.dirty",
            "fixture.sha256", "fixture.bytes", "fixture.counts", "profile.node",
            "profile.client", "profile.user_mix", "measurements.p95_ms",
            "measurements.p99_ms", "measurements.first_useful_edit_ms",
            "measurements.memory_high_water_mb", "measurements.duration_s",
            "edits.accepted", "edits.durable", "edits.discrepancies",
            "refusal.behavior", "decision", "evidence_ref",
        ],
        "require_true": ["measured"],
        "equals": [{"field": "issue", "value": 3727}],
        "thresholds": [{"field": "measurements.p95_ms", "max": 100}],
        "build_match": true,
        "required_decision": "supported",
    })
}

fn control_spec() -> Value {
    json!({
        "id": "ev-one",
        "kind": "artifact",
        "class": "staging",
        "schema": "control-evidence-v1",
        "path": "control.json",
        "required_fields": [
            "issue", "control", "build.revision", "owner", "status",
            "evidence_ref", "method", "reviewed_at",
        ],
        "require_true": [],
        "equals": [
            {"field": "issue", "value": 3718},
            {"field": "status", "value": "pass"},
        ],
        "thresholds": [],
        "build_match": true,
    })
}

fn status_of(report: &Value) -> String {
    report["claims"][0]["status"].as_str().unwrap_or("").to_string()
}

fn detail_of(report: &Value) -> String {
    report["claims"][0]["detail"].as_str().unwrap_or("").to_string()
}

fn evaluate_with(
    manifest_value: &Value,
    root: &Path,
    run: bool,
    build_value: &Value,
) -> Result<Value, String> {
    evaluate(manifest_value, root, run, Some(build_value))
}

#[test]
fn test_real_manifest_is_valid() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    assert_eq!(validate_manifest(&manifest_value), Vec::<String>::new());
    Ok(())
}

#[test]
fn test_real_manifest_covers_every_checklist_row() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    let ids: HashSet<&str> = manifest_value["claims"]
        .as_array()
        .map(|items| items.iter().filter_map(|item| item["id"].as_str()).collect())
        .unwrap_or_default();
    let expected: HashSet<&str> = REQUIRED_CLAIMS.iter().map(|(id, _, _, _)| *id).collect();
    assert_eq!(ids, expected);
    Ok(())
}

#[test]
fn test_real_manifest_without_run_is_never_green() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    let build_value = build();
    let report = evaluate(&manifest_value, &root, false, Some(&build_value))?;
    assert_eq!(report["counts"]["PASS"].as_i64(), Some(0));
    assert_eq!(report["result"].as_str(), Some("NOT RELEASE READY"));
    assert!(!report["gap_list"].as_array().map(Vec::is_empty).unwrap_or(true));
    let any_pass = report["claims"]
        .as_array()
        .map(|claims| {
            claims.iter().any(|claim| claim["status"].as_str() == Some("PASS"))
        })
        .unwrap_or(false);
    assert!(!any_pass);
    Ok(())
}

#[test]
fn test_real_manifest_records_baseline_drift() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    let build_value = json!({"revision": "deadbee", "dirty": false});
    let report = evaluate(&manifest_value, &root, false, Some(&build_value))?;
    assert_eq!(report["build"]["baseline_drift"].as_bool(), Some(true));
    Ok(())
}

#[test]
fn test_main_rejects_missing_manifest() -> Result<(), String> {
    let temp = TempDir::new()?;
    let code = cli(&[
        "--manifest".to_string(),
        temp.path().join("absent.yaml").to_string_lossy().to_string(),
    ]);
    assert_eq!(code, 2);
    Ok(())
}

#[test]
fn test_main_without_run_exits_nonzero() {
    let manifest = repo_root().join("ops/office-readiness-3727.yaml");
    let code = cli(&[
        "--manifest".to_string(),
        manifest.to_string_lossy().to_string(),
        "--json".to_string(),
    ]);
    assert_eq!(code, 1);
}

#[test]
fn test_validation_rejects_a_cargo_command() -> Result<(), String> {
    let root = repo_root();
    let mut manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    if let Some(evidence) = manifest_value["evidence"].as_array_mut() {
        for spec in evidence.iter_mut() {
            if spec["kind"].as_str() == Some("command") {
                spec["command"] = json!(["cargo", "test"]);
                break;
            }
        }
    }
    let problems = validate_manifest(&manifest_value);
    assert!(problems.iter().any(|problem| problem.contains("cargo")));
    Ok(())
}

#[test]
fn test_validation_rejects_a_browser_command() -> Result<(), String> {
    let root = repo_root();
    let mut manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    if let Some(evidence) = manifest_value["evidence"].as_array_mut() {
        for spec in evidence.iter_mut() {
            if spec["kind"].as_str() == Some("command") {
                spec["command"] = json!(["node", "playwright.js"]);
                break;
            }
        }
    }
    let problems = validate_manifest(&manifest_value);
    assert!(problems.iter().any(|problem| problem.contains("playwright")));
    Ok(())
}

#[test]
fn test_validation_rejects_a_missing_checklist_row() -> Result<(), String> {
    let root = repo_root();
    let mut manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    if let Some(claims) = manifest_value["claims"].as_array_mut() {
        claims.remove(0);
    }
    let problems = validate_manifest(&manifest_value);
    assert!(problems.iter().any(|problem| problem.contains("missing checklist rows")));
    Ok(())
}

#[test]
fn test_validation_rejects_a_duplicate_claim() -> Result<(), String> {
    let root = repo_root();
    let mut manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    if let Some(claims) = manifest_value["claims"].as_array_mut() {
        let first = claims[0].clone();
        claims.push(first);
    }
    let problems = validate_manifest(&manifest_value);
    assert!(problems.iter().any(|problem| problem.contains("duplicate claim id")));
    Ok(())
}

#[test]
fn test_validation_rejects_an_unknown_evidence_reference() -> Result<(), String> {
    let root = repo_root();
    let mut manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    manifest_value["claims"][0]["requires"][0] = json!("ev-does-not-exist");
    let problems = validate_manifest(&manifest_value);
    assert!(problems.iter().any(|problem| problem.contains("unknown evidence reference")));
    Ok(())
}

#[test]
fn test_validation_rejects_unused_evidence() -> Result<(), String> {
    let root = repo_root();
    let mut manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    if let Some(evidence) = manifest_value["evidence"].as_array_mut() {
        evidence.push(json!({
            "id": "ev-unused",
            "kind": "file",
            "class": "static",
            "path": "ops/office-slo.yaml",
            "markers": ["version: 1"],
        }));
    }
    let problems = validate_manifest(&manifest_value);
    assert!(problems.iter().any(|problem| problem.contains("never referenced")));
    Ok(())
}

#[test]
fn test_manifest_commands_are_offline_only() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    if let Some(evidence) = manifest_value["evidence"].as_array() {
        for spec in evidence {
            if spec["kind"].as_str() != Some("command") {
                continue;
            }
            let joined = spec["command"]
                .as_array()
                .map(|parts| {
                    parts
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                        .to_ascii_lowercase()
                })
                .unwrap_or_default();
            for banned in ["cargo", "playwright", "chromium", "firefox"] {
                assert!(!joined.contains(banned));
            }
        }
    }
    Ok(())
}

#[test]
fn test_command_passes_at_offline_class() -> Result<(), String> {
    let root = repo_root();
    let report = evaluate_with(
        &manifest(required_claim(), vec![command_evidence("print('ok')")]),
        &root,
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "PASS");
    Ok(())
}

#[test]
fn test_command_failure_is_fail() -> Result<(), String> {
    let root = repo_root();
    let report = evaluate_with(
        &manifest(required_claim(), vec![command_evidence("raise SystemExit(3)")]),
        &root,
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "FAIL");
    assert!(detail_of(&report).contains("rc=3"));
    Ok(())
}

#[test]
fn test_gap_marker_is_gap() -> Result<(), String> {
    let root = repo_root();
    let mut spec = command_evidence("print('runtime UNVERIFIED')");
    spec["gap_output"] = json!(["UNVERIFIED"]);
    let report = evaluate_with(&manifest(required_claim(), vec![spec]), &root, true, &build())?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("self-declared unproven"));
    Ok(())
}

#[test]
fn test_no_run_command_is_unrun_and_gap() -> Result<(), String> {
    let root = repo_root();
    let report = evaluate_with(
        &manifest(required_claim(), vec![command_evidence("print('ok')")]),
        &root,
        false,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert_eq!(report["claims"][0]["required"][0]["status"].as_str(), Some("UNRUN"));
    Ok(())
}

#[test]
fn test_offline_evidence_cannot_satisfy_a_browser_claim() -> Result<(), String> {
    let root = repo_root();
    let report = evaluate_with(
        &manifest(claim("browser", vec!["ev-one"], vec![]), vec![command_evidence("print('ok')")]),
        &root,
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("requires browser"));
    Ok(())
}

#[test]
fn test_one_failing_required_item_fails_the_claim() -> Result<(), String> {
    let root = repo_root();
    let mut second = command_evidence("raise SystemExit(2)");
    second["id"] = json!("ev-two");
    let evidence = vec![command_evidence("print('ok')"), second];
    let report = evaluate_with(
        &manifest(claim("offline", vec!["ev-one", "ev-two"], vec![]), evidence),
        &root,
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "FAIL");
    Ok(())
}

#[test]
fn test_one_unrun_required_item_keeps_the_claim_gap() -> Result<(), String> {
    let root = repo_root();
    let mut second = command_evidence("print('ok')");
    second["id"] = json!("ev-two");
    let evidence = vec![command_evidence("print('ok')"), second];
    let report = evaluate_with(
        &manifest(claim("offline", vec!["ev-one", "ev-two"], vec![]), evidence),
        &root,
        false,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    Ok(())
}

#[test]
fn test_external_evidence_is_never_green() -> Result<(), String> {
    let root = repo_root();
    let spec = json!({
        "id": "ev-one",
        "kind": "external",
        "class": "staging",
        "ref": "private:office/3727/run",
    });
    let report = evaluate_with(
        &manifest(claim("staging", vec!["ev-one"], vec![]), vec![spec]),
        &root,
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("cannot verify"));
    Ok(())
}

#[test]
fn test_present_rust_test_is_still_gap() -> Result<(), String> {
    let temp = TempDir::new()?;
    fs::write(
        temp.path().join("fixture.rs"),
        "fn a_half_day_lag_keeps_exact_ticks() {}",
    )
    .map_err(|error| error.to_string())?;
    let spec = json!({
        "id": "ev-one",
        "kind": "rust_test",
        "class": "runtime",
        "path": "fixture.rs",
        "markers": ["a_half_day_lag_keeps_exact_ticks"],
    });
    let report = evaluate_with(
        &manifest(claim("runtime", vec!["ev-one"], vec![]), vec![spec]),
        temp.path(),
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("not executed"));
    Ok(())
}

fn evaluate_artifact(data: &Value, spec: &Value, claim_class: &str) -> Result<Value, String> {
    let temp = TempDir::new()?;
    let path = spec["path"].as_str().unwrap_or("record.json");
    let text = serde_json::to_string(data).map_err(|error| error.to_string())?;
    fs::write(temp.path().join(path), text).map_err(|error| error.to_string())?;
    evaluate_with(
        &manifest(claim(claim_class, vec!["ev-one"], vec![]), vec![spec.clone()]),
        temp.path(),
        true,
        &build(),
    )
}

#[test]
fn test_missing_artifact_is_gap() -> Result<(), String> {
    let temp = TempDir::new()?;
    let report = evaluate_with(
        &manifest(claim("staging", vec!["ev-one"], vec![]), vec![decision_spec()]),
        temp.path(),
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("missing evidence artifact"));
    Ok(())
}

#[test]
fn test_measured_false_is_gap() -> Result<(), String> {
    let mut data = decision_record();
    data["measured"] = json!(false);
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("measured must be true"));
    Ok(())
}

#[test]
fn test_missing_required_field_is_gap() -> Result<(), String> {
    let mut data = decision_record();
    if let Some(measurements) = data["measurements"].as_object_mut() {
        measurements.remove("p95_ms");
    }
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("measurements.p95_ms"));
    Ok(())
}

#[test]
fn test_wrong_schema_is_gap() -> Result<(), String> {
    let mut data = decision_record();
    data["schema"] = json!("something-else");
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("schema must be"));
    Ok(())
}

#[test]
fn test_threshold_breach_is_fail() -> Result<(), String> {
    let mut data = decision_record();
    data["measurements"]["p95_ms"] = json!(999);
    data["measurements"]["p99_ms"] = json!(1000);
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "FAIL");
    assert!(detail_of(&report).contains("maximum 100"));
    Ok(())
}

#[test]
fn test_build_mismatch_is_gap() -> Result<(), String> {
    let mut data = decision_record();
    data["build"] = json!({"revision": "def5678", "dirty": false});
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("!= evaluated build"));
    Ok(())
}

#[test]
fn test_dirty_record_is_gap() -> Result<(), String> {
    let mut data = decision_record();
    data["build"] = json!({"revision": "abc1234", "dirty": true});
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("dirty tree"));
    Ok(())
}

#[test]
fn test_non_supported_decision_is_fail() -> Result<(), String> {
    let mut data = decision_record();
    data["decision"] = json!("limited");
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "FAIL");
    assert!(detail_of(&report).contains("not 'supported'"));
    Ok(())
}

#[test]
fn test_complete_decision_record_passes() -> Result<(), String> {
    let report = evaluate_artifact(&decision_record(), &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "PASS", "{}", detail_of(&report));
    Ok(())
}

#[test]
fn test_complete_control_record_passes() -> Result<(), String> {
    let data = json!({
        "schema": "control-evidence-v1",
        "issue": 3718,
        "control": "derived artifact classification",
        "build": {"revision": "abc1234", "dirty": false},
        "owner": "security-lead",
        "status": "pass",
        "method": "private review + test",
        "evidence_ref": "private:security/3727/derived-artifacts",
        "reviewed_at": "2026-12-15",
    });
    let report = evaluate_artifact(&data, &control_spec(), "staging")?;
    assert_eq!(status_of(&report), "PASS", "{}", detail_of(&report));
    Ok(())
}

#[test]
fn test_control_with_public_ref_is_gap() -> Result<(), String> {
    let data = json!({
        "schema": "control-evidence-v1",
        "issue": 3718,
        "control": "derived artifact classification",
        "build": {"revision": "abc1234", "dirty": false},
        "owner": "security-lead",
        "status": "pass",
        "method": "private review + test",
        "evidence_ref": "https://example.invalid/evidence",
        "reviewed_at": "2026-12-15",
    });
    let report = evaluate_artifact(&data, &control_spec(), "staging")?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("private:"));
    Ok(())
}

#[test]
fn test_text_tail_is_explicit_and_not_green() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    let report = evaluate(&manifest_value, &root, false, Some(&build()))?;
    let text = render_text(&report);
    assert!(text.contains("RESULT: NOT RELEASE READY"));
    assert!(text.contains("GAPS:"));
    assert!(text.contains("BASELINE DRIFT"));
    Ok(())
}

#[test]
fn test_json_report_contains_gap_list() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    let report = evaluate(&manifest_value, &root, false, Some(&build()))?;
    assert!(!report["gap_list"].as_array().map(Vec::is_empty).unwrap_or(true));
    assert_eq!(
        report["counts"]["claims"].as_i64(),
        Some(REQUIRED_CLAIMS.len() as i64)
    );
    Ok(())
}

#[test]
fn test_pass_requires_a_measured_record_not_a_source_file() -> Result<(), String> {
    let temp = TempDir::new()?;
    fs::write(temp.path().join("source.rs"), "// proven\n").map_err(|error| error.to_string())?;
    let spec = json!({
        "id": "ev-one",
        "kind": "file",
        "class": "static",
        "path": "source.rs",
        "markers": ["proven"],
    });
    let report = evaluate_with(
        &manifest(claim("staging", vec!["ev-one"], vec![]), vec![spec]),
        temp.path(),
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("source-only"));
    Ok(())
}
