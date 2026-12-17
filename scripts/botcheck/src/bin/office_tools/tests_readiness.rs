//! Rust port of scripts/tests/test_office_readiness_3727.py.

use crate::readiness::{
    cli, evaluate, evaluate_with_ci, render_inventory, render_text, report_manifest,
};
use crate::readiness_ci::{
    receipt_from_log, CI_JOB, CI_PRODUCER, CI_SCHEMA, CI_WORKFLOW,
};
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
            let parts: Vec<String> = spec["command"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let joined = parts.join(" ").to_ascii_lowercase();
            if parts.first().map(String::as_str) == Some("cargo") {
                let botcheck_manifest = parts.windows(2).any(|pair| {
                    pair[0].as_str() == "--manifest-path"
                        && pair[1].as_str() == "scripts/botcheck/Cargo.toml"
                });
                let verb = parts.get(1).map(String::as_str);
                let offline_botcheck_run = botcheck_manifest && verb == Some("run");
                let offline_botcheck_test = botcheck_manifest && verb == Some("test");
                assert!(
                    offline_botcheck_run || offline_botcheck_test,
                    "manifest cargo command must be an offline botcheck cargo run/test: {joined}"
                );
                for banned in ["playwright", "chromium", "firefox", "selenium"] {
                    assert!(!joined.contains(banned), "manifest command contains {banned}: {joined}");
                }
                continue;
            }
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

// --- #4169: verified CI result ingestion and inventory ---------------------

fn rust_spec(id: &str, receipt: &str) -> Value {
    json!({
        "id": id,
        "kind": "rust_test",
        "class": "runtime",
        "path": "fixture.rs",
        "markers": [
            "a_half_day_lag_keeps_its_exact_ticks",
            "the_export_preserves_hours",
        ],
        "crate": "botproject",
        "target": "lib",
        "features": [],
        "ci_receipt": receipt,
    })
}

fn valid_receipt() -> Value {
    json!({
        "schema": CI_SCHEMA,
        "producer": CI_PRODUCER,
        "workflow": CI_WORKFLOW,
        "job": CI_JOB,
        "run_id": "12345",
        "run_attempt": "1",
        "commit": "abc1234",
        "dirty": false,
        "crate": "botproject",
        "target": "lib",
        "features": [],
        "tests": [
            {
                "name": "import::import_xml_fidelity_tests::a_half_day_lag_keeps_its_exact_ticks",
                "status": "passed",
            },
            {
                "name": "import::import_xml_fidelity_tests::the_export_preserves_hours",
                "status": "passed",
            },
        ],
        "counts": {"executed": 2, "passed": 2, "failed": 0, "skipped": 0},
        "conclusion": "success",
    })
}

fn marker_source() -> &'static str {
    "a_half_day_lag_keeps_its_exact_ticks\nthe_export_preserves_hours\n"
}

fn evaluate_rust_receipt(receipt: Option<&Value>) -> Result<Value, String> {
    let root = TempDir::new()?;
    fs::write(root.path().join("fixture.rs"), marker_source())
        .map_err(|error| error.to_string())?;
    let ci = TempDir::new()?;
    if let Some(receipt) = receipt {
        fs::write(
            ci.path().join("receipt.json"),
            serde_json::to_string(receipt).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    }
    let manifest_value = manifest(
        claim("runtime", vec!["ev-one"], vec![]),
        vec![rust_spec("ev-one", "receipt.json")],
    );
    evaluate_with_ci(
        &manifest_value,
        root.path(),
        false,
        Some(&build()),
        Some(ci.path()),
    )
}

fn assert_rust_gap(receipt: Option<&Value>, needle: &str) -> Result<(), String> {
    let report = evaluate_rust_receipt(receipt)?;
    assert_eq!(status_of(&report), "GAP", "{}", detail_of(&report));
    assert!(
        detail_of(&report).contains(needle),
        "detail '{}' did not contain '{}'",
        detail_of(&report),
        needle
    );
    Ok(())
}

#[test]
fn test_valid_ci_receipt_satisfies_runtime_claim() -> Result<(), String> {
    let report = evaluate_rust_receipt(Some(&valid_receipt()))?;
    assert_eq!(status_of(&report), "PASS", "{}", detail_of(&report));
    let evidence_detail = report["claims"][0]["required"][0]["detail"]
        .as_str()
        .unwrap_or("");
    assert!(
        evidence_detail.contains("verified CI receipt"),
        "detail '{}' did not contain 'verified CI receipt'",
        evidence_detail
    );
    assert_eq!(
        report["claims"][0]["required"][0]["evidence_state"].as_str(),
        Some("verified_ci")
    );
    assert_eq!(
        report["claims"][0]["required"][0]["revision_match"].as_bool(),
        Some(true)
    );
    Ok(())
}

#[test]
fn test_ci_receipt_missing_is_gap() -> Result<(), String> {
    assert_rust_gap(None, "missing CI result receipt")?;
    Ok(())
}

#[test]
fn test_ci_receipt_wrong_revision_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["commit"] = json!("def5678");
    assert_rust_gap(Some(&receipt), "!= evaluated build")?;
    Ok(())
}

#[test]
fn test_ci_receipt_dirty_tree_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["dirty"] = json!(true);
    assert_rust_gap(Some(&receipt), "dirty tree")?;
    Ok(())
}

#[test]
fn test_ci_receipt_wrong_target_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["target"] = json!("botserver");
    assert_rust_gap(Some(&receipt), "target")?;
    Ok(())
}

#[test]
fn test_ci_receipt_wrong_crate_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["crate"] = json!("botsheet");
    assert_rust_gap(Some(&receipt), "crate")?;
    Ok(())
}

#[test]
fn test_ci_receipt_wrong_features_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["features"] = json!(["database"]);
    assert_rust_gap(Some(&receipt), "features")?;
    Ok(())
}

#[test]
fn test_ci_receipt_untrusted_producer_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["producer"] = json!("fork/ci.yml");
    assert_rust_gap(Some(&receipt), "producer")?;
    Ok(())
}

#[test]
fn test_ci_receipt_missing_required_test_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["tests"] = json!([
        {
            "name": "import::import_xml_fidelity_tests::a_half_day_lag_keeps_its_exact_ticks",
            "status": "passed",
        }
    ]);
    receipt["counts"] = json!({"executed": 1, "passed": 1, "failed": 0, "skipped": 0});
    assert_rust_gap(Some(&receipt), "missing required test")?;
    Ok(())
}

#[test]
fn test_ci_receipt_skipped_test_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["tests"][1]["status"] = json!("skipped");
    receipt["counts"] = json!({"executed": 1, "passed": 1, "failed": 0, "skipped": 1});
    assert_rust_gap(Some(&receipt), "skipped")?;
    Ok(())
}

#[test]
fn test_ci_receipt_zero_tests_is_gap() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["tests"] = json!([]);
    receipt["counts"] = json!({"executed": 0, "passed": 0, "failed": 0, "skipped": 0});
    receipt["conclusion"] = json!("skipped");
    assert_rust_gap(Some(&receipt), "zero tests")?;
    Ok(())
}

#[test]
fn test_ci_receipt_executed_failure_is_fail() -> Result<(), String> {
    let mut receipt = valid_receipt();
    receipt["tests"][0]["status"] = json!("failed");
    receipt["counts"] = json!({"executed": 2, "passed": 1, "failed": 1, "skipped": 0});
    receipt["conclusion"] = json!("failure");
    let report = evaluate_rust_receipt(Some(&receipt))?;
    assert_eq!(status_of(&report), "FAIL", "{}", detail_of(&report));
    assert!(detail_of(&report).contains("failed"));
    Ok(())
}

#[test]
fn test_ci_receipt_cannot_satisfy_browser_or_staging_claim() -> Result<(), String> {
    let browser = evaluate_with(
        &manifest(claim("browser", vec!["ev-one"], vec![]), vec![rust_spec("ev-one", "receipt.json")]),
        repo_root().as_path(),
        false,
        &build(),
    )?;
    assert_eq!(status_of(&browser), "GAP");
    assert!(detail_of(&browser).contains("runtime claim"));
    let staging = evaluate_with(
        &manifest(claim("staging", vec!["ev-one"], vec![]), vec![rust_spec("ev-one", "receipt.json")]),
        repo_root().as_path(),
        false,
        &build(),
    )?;
    assert_eq!(status_of(&staging), "GAP");
    assert!(detail_of(&staging).contains("runtime claim"));
    Ok(())
}

#[test]
fn test_ci_receipt_plus_presentation_satisfies_project_claim_only() -> Result<(), String> {
    let root = TempDir::new()?;
    fs::write(root.path().join("fixture.rs"), marker_source())
        .map_err(|error| error.to_string())?;
    let ci = TempDir::new()?;
    fs::write(
        ci.path().join("receipt.json"),
        serde_json::to_string(&valid_receipt()).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let presentation = json!({
        "id": "ev-present",
        "kind": "command",
        "class": "offline",
        "command": ["/bin/sh", "-c", "printf '11/11 checks passed\\n'"],
        "timeout_s": 10,
        "require_output": ["11/11 checks passed"],
        "forbid_output": [],
        "gap_output": [],
    });
    let claims = json!([
        {
            "id": "correctness-project-xml",
            "section": "correctness",
            "owners": [3726],
            "title": "Project XML",
            "acceptance": "Rust fidelity and presentation pass",
            "required_class": "runtime",
            "requires": ["ev-rust", "ev-present"],
            "support": [],
        },
        {
            "id": "browser-other",
            "section": "chat",
            "owners": [3677],
            "title": "Browser claim",
            "acceptance": "needs browser",
            "required_class": "browser",
            "requires": ["ev-rust"],
            "support": [],
        },
        {
            "id": "workload-other",
            "section": "workload",
            "owners": [3701],
            "title": "Workload claim",
            "acceptance": "needs staging",
            "required_class": "staging",
            "requires": ["ev-rust"],
            "support": [],
        },
    ]);
    let manifest_value = json!({
        "version": 1,
        "issue": 3727,
        "baseline_revision": "1921c5f1f",
        "claims": claims,
        "evidence": [rust_spec("ev-rust", "receipt.json"), presentation],
    });
    let report = evaluate_with_ci(
        &manifest_value,
        root.path(),
        true,
        Some(&build()),
        Some(ci.path()),
    )?;
    assert_eq!(report["claims"][0]["status"].as_str(), Some("PASS"));
    assert_eq!(report["claims"][1]["status"].as_str(), Some("GAP"));
    assert_eq!(report["claims"][2]["status"].as_str(), Some("GAP"));
    assert_eq!(report["result"].as_str(), Some("NOT RELEASE READY"));
    Ok(())
}

#[test]
fn test_ci_receipt_generator_parses_cargo_output() -> Result<(), String> {
    let log = "running 3 tests\n\
test import::a_half_day ... ok\n\
test import::the_export ... ok\n\
test import::ignored_case ... ignored, pending\n\
test result: ok. 2 passed; 0 failed; 1 ignored\n";
    let receipt = receipt_from_log(
        log,
        0,
        "12345",
        "1",
        "abc1234",
        false,
        "botproject",
        "lib",
        &[],
        CI_WORKFLOW,
        CI_JOB,
    )?;
    assert_eq!(receipt["counts"]["executed"].as_i64(), Some(2));
    assert_eq!(receipt["counts"]["passed"].as_i64(), Some(2));
    assert_eq!(receipt["counts"]["skipped"].as_i64(), Some(1));
    assert_eq!(receipt["conclusion"].as_str(), Some("success"));
    let failed = receipt_from_log(
        "running 1 test\ntest import::the_export ... FAILED\n",
        101,
        "12345",
        "1",
        "abc1234",
        false,
        "botproject",
        "lib",
        &[],
        CI_WORKFLOW,
        CI_JOB,
    )?;
    assert_eq!(failed["counts"]["failed"].as_i64(), Some(1));
    assert_eq!(failed["conclusion"].as_str(), Some("failure"));
    let zero = receipt_from_log(
        "running 0 tests\ntest result: ok. 0 passed; 0 failed\n",
        0,
        "12345",
        "1",
        "abc1234",
        false,
        "botproject",
        "lib",
        &[],
        CI_WORKFLOW,
        CI_JOB,
    )?;
    assert_eq!(zero["counts"]["executed"].as_i64(), Some(0));
    assert_eq!(zero["conclusion"].as_str(), Some("skipped"));
    Ok(())
}

#[test]
fn test_report_manifest_digest_and_tested_revision() -> Result<(), String> {
    let root = repo_root();
    let manifest_path = root.join("ops/office-readiness-3727.yaml");
    let digest = report_manifest(&manifest_path)?;
    assert_eq!(digest["sha256"].as_str().map(str::len), Some(64));
    let manifest_value = load_manifest(&manifest_path)?;
    let report = evaluate(&manifest_value, &root, false, Some(&build()))?;
    assert_eq!(report["build"]["revision"].as_str(), Some("abc1234"));
    assert_eq!(report["inventory"].as_array().map(Vec::len), Some(24));
    Ok(())
}

fn write_ci_fixture(root: &Path, ci_dir: &Path) -> Result<(), String> {
    fs::write(root.join("fixture.rs"), marker_source()).map_err(|error| error.to_string())?;
    fs::write(
        ci_dir.join("receipt.json"),
        serde_json::to_string(&valid_receipt()).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let visual = json!({
        "schema": "visual-comparison-v1",
        "issue": 3677,
        "build": {"revision": "abc1234", "dirty": false},
        "viewports": ["1280x800"],
        "dark_mode": true,
        "dynamic_loading": true,
        "result": "pass",
        "evidence_ref": "restricted://office/3677/rendered",
    });
    fs::write(
        root.join("visual.json"),
        serde_json::to_string(&visual).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    for (id, _, _, class) in REQUIRED_CLAIMS.iter() {
        if *class == "staging" {
            fs::write(
                root.join(format!("decision-{id}.json")),
                serde_json::to_string(&decision_record()).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn synthetic_complete_manifest() -> Value {
    let mut claims = Vec::new();
    let mut evidence = Vec::new();
    for (id, section, owners, class) in REQUIRED_CLAIMS.iter() {
        let evidence_id = format!("ev-{id}");
        let spec = match *class {
            "runtime" => rust_spec(&evidence_id, "receipt.json"),
            "offline" => json!({
                "id": evidence_id.clone(),
                "kind": "command",
                "class": "offline",
                "command": ["/bin/sh", "-c", "true"],
                "timeout_s": 10,
                "require_output": [],
                "forbid_output": [],
                "gap_output": [],
            }),
            "browser" => json!({
                "id": evidence_id.clone(),
                "kind": "artifact",
                "class": "browser",
                "schema": "visual-comparison-v1",
                "path": "visual.json",
                "required_fields": [],
                "require_true": [],
                "equals": [],
                "thresholds": [],
                "build_match": true,
            }),
            _ => json!({
                "id": evidence_id.clone(),
                "kind": "artifact",
                "class": "staging",
                "schema": "decision-v1",
                "path": format!("decision-{id}.json"),
                "required_fields": [],
                "require_true": ["measured"],
                "equals": [],
                "thresholds": [],
                "build_match": true,
            }),
        };
        evidence.push(spec);
        claims.push(json!({
            "id": id,
            "section": section,
            "owners": owners,
            "title": format!("synthetic {id}"),
            "acceptance": "synthetic record passes",
            "required_class": class,
            "requires": [evidence_id],
            "support": [],
        }));
    }
    json!({
        "version": 1,
        "issue": 3727,
        "baseline_revision": "1921c5f1f",
        "claims": claims,
        "evidence": evidence,
    })
}

#[test]
fn test_complete_synthetic_manifest_is_ready_and_every_removed_record_is_gap() -> Result<(), String> {
    let root = TempDir::new()?;
    let ci = TempDir::new()?;
    write_ci_fixture(root.path(), ci.path())?;
    let manifest_value = synthetic_complete_manifest();
    let report = evaluate_with_ci(
        &manifest_value,
        root.path(),
        true,
        Some(&build()),
        Some(ci.path()),
    )?;
    assert_eq!(
        report["result"].as_str(),
        Some("RELEASE READY"),
        "gaps={} fails={}",
        report["gap_list"],
        report["fail_list"]
    );
    assert_eq!(report["counts"]["PASS"].as_i64(), Some(24));
    for (index, (id, _, _, _)) in REQUIRED_CLAIMS.iter().enumerate() {
        let mut reduced = manifest_value.clone();
        if let Some(items) = reduced["evidence"].as_array_mut() {
            items.remove(index);
        }
        let partial = evaluate_with_ci(
            &reduced,
            root.path(),
            true,
            Some(&build()),
            Some(ci.path()),
        )?;
        assert_eq!(
            partial["claims"][index]["status"].as_str(),
            Some("GAP"),
            "claim {id} did not revert to GAP"
        );
        assert_eq!(partial["result"].as_str(), Some("NOT RELEASE READY"));
    }
    Ok(())
}

#[test]
fn test_inventory_reports_every_claim_and_states() -> Result<(), String> {
    let root = repo_root();
    let manifest_value = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    let report = evaluate(&manifest_value, &root, false, Some(&build()))?;
    let inventory = report["inventory"]
        .as_array()
        .ok_or_else(|| "inventory missing".to_string())?;
    assert_eq!(inventory.len(), 24);
    let project = inventory
        .iter()
        .find(|item| item["id"].as_str() == Some("correctness-project-xml"))
        .ok_or_else(|| "project claim missing".to_string())?;
    assert_eq!(project["required_class"].as_str(), Some("runtime"));
    assert_eq!(project["owners"], json!([3726]));
    assert_eq!(project["evidence_state"].as_str(), Some("source_only"));
    let workload = inventory
        .iter()
        .find(|item| item["id"].as_str() == Some("workload-xlsx-50mb"))
        .ok_or_else(|| "workload claim missing".to_string())?;
    assert_eq!(workload["evidence_state"].as_str(), Some("missing_input"));
    let text = render_inventory(&report);
    assert!(text.contains("Inventory only"));
    assert!(text.contains("source_only"));
    assert!(text.contains("missing_input"));
    assert!(text.contains("correctness-project-xml"));
    Ok(())
}

#[test]
fn test_report_never_prints_restricted_record_contents() -> Result<(), String> {
    let mut data = decision_record();
    data["evidence_ref"] = json!("restricted://office/3727/private-run");
    data["raw_trace"] = json!("PRIVATE-RAW-TRACE-4169");
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "PASS");
    let text = render_text(&report);
    let inventory_text = render_inventory(&report);
    let encoded = serde_json::to_string(&report).map_err(|error| error.to_string())?;
    for output in [text, inventory_text, encoded] {
        assert!(!output.contains("PRIVATE-RAW-TRACE-4169"));
    }
    assert_eq!(
        report["inventory"][0]["revision_match"].as_bool(),
        Some(true)
    );
    Ok(())
}

#[test]
fn test_ci_receipt_rejects_closed_schema_violations() -> Result<(), String> {
    let mut extra_top = valid_receipt();
    extra_top["extra"] = json!("ignored-before");
    assert_rust_gap(Some(&extra_top), "unexpected property 'extra'")?;
    let mut extra_counts = valid_receipt();
    extra_counts["counts"]["extra"] = json!(0);
    assert_rust_gap(Some(&extra_counts), "unexpected property 'extra'")?;
    let mut extra_test = valid_receipt();
    extra_test["tests"][0]["extra"] = json!("field");
    assert_rust_gap(Some(&extra_test), "unexpected property 'extra'")?;
    let mut numeric_run = valid_receipt();
    numeric_run["run_id"] = json!(12345);
    assert_rust_gap(Some(&numeric_run), "run_id")?;
    let mut zero_run = valid_receipt();
    zero_run["run_id"] = json!("0");
    assert_rust_gap(Some(&zero_run), "run_id")?;
    let mut padded_attempt = valid_receipt();
    padded_attempt["run_attempt"] = json!("01");
    assert_rust_gap(Some(&padded_attempt), "run_attempt")?;
    let mut bad_commit = valid_receipt();
    bad_commit["commit"] = json!("ABC1234");
    assert_rust_gap(Some(&bad_commit), "commit")?;
    let mut spaced_crate = valid_receipt();
    spaced_crate["crate"] = json!(" botproject");
    assert_rust_gap(Some(&spaced_crate), "crate")?;
    let mut huge_counts = valid_receipt();
    huge_counts["counts"] = json!({
        "executed": i64::MAX,
        "passed": i64::MAX,
        "failed": 1,
        "skipped": 0,
    });
    assert_rust_gap(Some(&huge_counts), "counts")?;
    Ok(())
}

#[test]
fn test_ci_receipt_marker_matching_is_boundary_aware_and_rejects_ambiguity()
-> Result<(), String> {
    let mut suffix_extra = valid_receipt();
    suffix_extra["tests"][0]["name"] =
        json!("import::import_xml_fidelity_tests::a_half_day_lag_keeps_its_exact_ticks_extra");
    assert_rust_gap(Some(&suffix_extra), "missing required test")?;
    let mut ambiguous = valid_receipt();
    ambiguous["tests"] = json!([
        {
            "name": "import::a::a_half_day_lag_keeps_its_exact_ticks",
            "status": "passed",
        },
        {
            "name": "import::b::a_half_day_lag_keeps_its_exact_ticks",
            "status": "passed",
        },
        {
            "name": "import::b::the_export_preserves_hours",
            "status": "passed",
        },
    ]);
    ambiguous["counts"] = json!({"executed": 3, "passed": 3, "failed": 0, "skipped": 0});
    assert_rust_gap(Some(&ambiguous), "ambiguous required test")?;
    Ok(())
}

#[test]
fn test_ci_receipt_generator_rejects_invalid_identity_and_features() -> Result<(), String> {
    let log = "running 1 test\ntest import::the_export ... ok\n";
    let attempt = |run_id: &str, run_attempt: &str, commit: &str, features: &[String]| {
        receipt_from_log(
            log,
            0,
            run_id,
            run_attempt,
            commit,
            false,
            "botproject",
            "lib",
            features,
            CI_WORKFLOW,
            CI_JOB,
        )
    };
    assert!(attempt("0", "1", "abc1234", &[]).is_err());
    assert!(attempt("123", "01", "abc1234", &[]).is_err());
    assert!(attempt("123", "1", "ABC1234", &[]).is_err());
    assert!(attempt("123", "1", "abc1234", &["".to_string()]).is_err());
    assert!(attempt("123", "1", "abc1234", &["db".to_string(), "db".to_string()]).is_err());
    let valid = attempt("123", "1", "abc1234", &[])?;
    assert_eq!(valid["run_id"].as_str(), Some("123"));
    Ok(())
}

#[test]
fn test_validation_rejects_incomplete_rust_test_metadata() -> Result<(), String> {
    let root = repo_root();
    let base = load_manifest(&root.join("ops/office-readiness-3727.yaml"))?;
    let rust_index = base["evidence"]
        .as_array()
        .and_then(|items| items.iter().position(|item| item["kind"].as_str() == Some("rust_test")))
        .ok_or_else(|| "rust_test evidence missing".to_string())?;
    let mutate = |change: &dyn Fn(&mut Value)| -> Vec<String> {
        let mut manifest_value = base.clone();
        change(&mut manifest_value["evidence"][rust_index]);
        validate_manifest(&manifest_value)
    };
    let duplicate_marker = mutate(&|spec: &mut Value| {
        let first = spec["markers"][0].clone();
        spec["markers"][1] = first;
    });
    assert!(duplicate_marker
        .iter()
        .any(|problem| problem.contains("markers")));
    let missing_receipt = mutate(&|spec: &mut Value| {
        if let Some(object) = spec.as_object_mut() {
            object.remove("ci_receipt");
        }
    });
    assert!(missing_receipt
        .iter()
        .any(|problem| problem.contains("ci_receipt")));
    let duplicate_feature = mutate(&|spec: &mut Value| {
        spec["features"] = json!(["database", "database"]);
    });
    assert!(duplicate_feature
        .iter()
        .any(|problem| problem.contains("features")));
    Ok(())
}

#[test]
fn test_source_marker_matching_respects_identifier_boundaries() -> Result<(), String> {
    let temp = TempDir::new()?;
    fs::write(
        temp.path().join("fixture.rs"),
        "fn a_half_day_lag_extra() {}\n",
    )
    .map_err(|error| error.to_string())?;
    let mut spec = rust_spec("ev-one", "receipt.json");
    spec["markers"] = json!(["a_half_day_lag"]);
    let report = evaluate_with(
        &manifest(claim("runtime", vec!["ev-one"], vec![]), vec![spec.clone()]),
        temp.path(),
        false,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("missing test marker"));
    assert_eq!(
        report["inventory"][0]["required"][0]["evidence_state"].as_str(),
        Some("incomplete_source")
    );
    fs::write(
        temp.path().join("fixture.rs"),
        "fn a_half_day_lag() {}\n",
    )
    .map_err(|error| error.to_string())?;
    let report = evaluate_with(
        &manifest(claim("runtime", vec!["ev-one"], vec![]), vec![spec]),
        temp.path(),
        false,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("not executed"));
    assert_eq!(
        report["inventory"][0]["required"][0]["evidence_state"].as_str(),
        Some("source_only")
    );
    Ok(())
}

#[test]
fn test_unknown_required_reference_stays_gap_and_in_inventory() -> Result<(), String> {
    let root = repo_root();
    let report = evaluate_with(
        &manifest(
            claim("offline", vec!["ev-one", "ev-absent"], vec![]),
            vec![command_evidence("print('ok')")],
        ),
        &root,
        true,
        &build(),
    )?;
    assert_eq!(status_of(&report), "GAP");
    assert!(detail_of(&report).contains("unknown evidence reference ev-absent"));
    assert_eq!(report["inventory"][0]["required"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        report["inventory"][0]["required"][1]["id"].as_str(),
        Some("ev-absent")
    );
    assert_eq!(
        report["inventory"][0]["required"][1]["evidence_state"].as_str(),
        Some("missing_input")
    );
    assert_eq!(report["counts"]["GAP"].as_i64(), Some(1));
    Ok(())
}

#[test]
fn test_inventory_records_failed_evidence_and_revision_mismatch() -> Result<(), String> {
    let mut data = decision_record();
    data["build"]["revision"] = json!("def5678");
    let report = evaluate_artifact(&data, &decision_spec(), "staging")?;
    assert_eq!(status_of(&report), "GAP");
    assert_eq!(
        report["inventory"][0]["evidence_state"].as_str(),
        Some("unverified")
    );
    assert_eq!(
        report["inventory"][0]["revision_match"].as_bool(),
        Some(false)
    );
    assert_eq!(
        report["inventory"][0]["required"][0]["revision_match"].as_bool(),
        Some(false)
    );
    let root = repo_root();
    let failed = evaluate_with(
        &manifest(required_claim(), vec![command_evidence("raise SystemExit(4)")]),
        &root,
        true,
        &build(),
    )?;
    assert_eq!(status_of(&failed), "FAIL");
    assert_eq!(
        failed["inventory"][0]["evidence_state"].as_str(),
        Some("completed_negative")
    );
    assert_eq!(
        failed["inventory"][0]["required"][0]["evidence_state"].as_str(),
        Some("completed_negative")
    );
    Ok(())
}
