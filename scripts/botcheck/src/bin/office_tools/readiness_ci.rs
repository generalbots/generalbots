//! Verified CI result receipts for the #3727 readiness report (#4169).
//!
//! The offline reporter never runs Cargo. It may only consume a small,
//! machine-readable receipt produced by the trusted CI job for the exact
//! build being reported. Missing, stale, incomplete, skipped or untrusted
//! receipts stay non-pass; an executed failed test is FAIL.

use super::readiness_manifest::{FAIL, GAP, PASS};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path};

pub const CI_SCHEMA: &str = "ci-result-v1";
pub const CI_PRODUCER: &str = "generalbots/ci.yml";
pub const CI_WORKFLOW: &str = "CI";
pub const CI_JOB: &str = "workspace-tests";
pub const CI_CONCLUSIONS: [&str; 4] = ["success", "failure", "cancelled", "skipped"];
pub const CI_TEST_STATUSES: [&str; 3] = ["passed", "failed", "skipped"];

#[derive(Debug, Clone)]
pub struct CiOutcome {
    pub status: String,
    pub detail: String,
    pub state: String,
    pub revision_match: Option<bool>,
}

pub struct CiSpec {
    pub crate_name: String,
    pub target: String,
    pub features: Vec<String>,
    pub receipt: String,
}

fn outcome(status: &str, detail: impl Into<String>, state: &str, revision_match: Option<bool>) -> CiOutcome {
    CiOutcome {
        status: status.to_string(),
        detail: detail.into(),
        state: state.to_string(),
        revision_match,
    }
}

fn non_empty(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_string()),
        _ => None,
    }
}

fn is_positive_digit_text(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('0')
        && text.chars().all(|ch| ch.is_ascii_digit())
}

fn positive_digit_string(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if is_positive_digit_text(text) => Some(text.clone()),
        _ => None,
    }
}

fn valid_commit(text: &str) -> bool {
    (7..=64).contains(&text.len())
        && text
            .chars()
            .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
}

fn check_keys(
    map: &serde_json::Map<String, Value>,
    allowed: &[&str],
    label: &str,
    gaps: &mut Vec<String>,
) {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            gaps.push(format!("{label} has unexpected property '{key}'"));
        }
    }
}

fn non_negative_int(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_i64).filter(|value| *value >= 0)
}

fn string_list(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        Some(Value::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                match item {
                    Value::String(text) if !text.is_empty() => out.push(text.clone()),
                    _ => return None,
                }
            }
            Some(out)
        }
        _ => None,
    }
}

fn safe_relative(path_text: &str) -> bool {
    if path_text.is_empty() {
        return false;
    }
    let path = Path::new(path_text);
    !path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
}

pub fn spec_metadata(spec: &Value) -> Result<CiSpec, String> {
    let crate_name = non_empty(spec.get("crate"))
        .ok_or_else(|| "rust_test spec missing crate".to_string())?;
    let target = non_empty(spec.get("target"))
        .ok_or_else(|| "rust_test spec missing target".to_string())?;
    let features = string_list(spec.get("features"))
        .ok_or_else(|| "rust_test spec missing features list".to_string())?;
    let receipt = non_empty(spec.get("ci_receipt"))
        .ok_or_else(|| "rust_test spec missing ci_receipt".to_string())?;
    if !safe_relative(&receipt) {
        return Err("ci_receipt must be a relative path inside the CI evidence directory".to_string());
    }
    let mut seen = BTreeSet::new();
    for feature in &features {
        if !seen.insert(feature.clone()) {
            return Err(format!("rust_test spec has duplicate feature {feature}"));
        }
    }
    Ok(CiSpec {
        crate_name,
        target,
        features,
        receipt,
    })
}

fn required_markers(spec: &Value) -> Result<Vec<String>, String> {
    let markers = string_list(spec.get("markers"))
        .ok_or_else(|| "rust_test spec has no required test markers".to_string())?;
    if markers.is_empty() {
        return Err("rust_test spec has no required test markers".to_string());
    }
    let mut seen = BTreeSet::new();
    for marker in &markers {
        if marker.trim().is_empty() || marker.trim() != marker.as_str() {
            return Err(format!("rust_test spec has invalid test marker '{marker}'"));
        }
        if !seen.insert(marker.clone()) {
            return Err(format!("rust_test spec has duplicate test marker {marker}"));
        }
    }
    Ok(markers)
}

fn marker_matches(test_name: &str, marker: &str) -> bool {
    test_name == marker
        || test_name
            .strip_suffix(marker)
            .map(|prefix| prefix.ends_with("::"))
            .unwrap_or(false)
}

pub fn evaluate_receipt(data: &Value, spec: &Value, build: &Value) -> CiOutcome {
    let Some(object) = data.as_object() else {
        return outcome(GAP, "CI result receipt must be a JSON object", "unverified", None);
    };
    let expected = match spec_metadata(spec) {
        Ok(spec) => spec,
        Err(error) => return outcome(GAP, error, "unverified", None),
    };
    let markers = match required_markers(spec) {
        Ok(markers) => markers,
        Err(error) => return outcome(GAP, error, "unverified", None),
    };

    let mut gaps: Vec<String> = Vec::new();
    let mut revision_match: Option<bool> = None;

    check_keys(
        object,
        &[
            "schema",
            "producer",
            "workflow",
            "job",
            "run_id",
            "run_attempt",
            "commit",
            "dirty",
            "crate",
            "target",
            "features",
            "tests",
            "counts",
            "conclusion",
        ],
        "CI receipt",
        &mut gaps,
    );
    if object.get("schema").and_then(Value::as_str) != Some(CI_SCHEMA) {
        gaps.push(format!("CI receipt schema must be '{CI_SCHEMA}'"));
    }
    if object.get("producer").and_then(Value::as_str) != Some(CI_PRODUCER) {
        gaps.push(format!("CI receipt producer must be trusted '{CI_PRODUCER}'"));
    }
    if object.get("workflow").and_then(Value::as_str) != Some(CI_WORKFLOW) {
        gaps.push(format!("CI receipt workflow must be '{CI_WORKFLOW}'"));
    }
    if object.get("job").and_then(Value::as_str) != Some(CI_JOB) {
        gaps.push(format!("CI receipt job must be '{CI_JOB}'"));
    }
    let run_id = positive_digit_string(object.get("run_id"));
    if run_id.is_none() {
        gaps.push("CI receipt run_id must be a positive numeric identifier".to_string());
    }
    let run_attempt = positive_digit_string(object.get("run_attempt"));
    if run_attempt.is_none() {
        gaps.push("CI receipt run_attempt must be a positive integer".to_string());
    }

    let commit = match object.get("commit") {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    };
    let build_revision = build
        .get("revision")
        .and_then(Value::as_str)
        .unwrap_or("");
    match &commit {
        None => gaps.push("CI receipt commit must name the tested revision".to_string()),
        Some(commit_text) => {
            if !valid_commit(commit_text) {
                gaps.push(
                    "CI receipt commit must be a 7-64 character lowercase hex revision".to_string(),
                );
            }
            if build_revision.is_empty() || build_revision == "unknown" {
                gaps.push("this checkout has no usable git revision".to_string());
            } else if commit_text != build_revision {
                revision_match = Some(false);
                gaps.push(format!(
                    "CI receipt commit {commit_text} != evaluated build {build_revision}"
                ));
            } else {
                revision_match = Some(true);
            }
        }
    }
    if object.get("dirty") != Some(&Value::Bool(false)) {
        gaps.push("CI receipt was produced from a dirty tree".to_string());
    }

    match object.get("crate").and_then(Value::as_str) {
        Some(value) if !value.trim().is_empty() => {
            if value != expected.crate_name {
                gaps.push(format!(
                    "CI receipt crate {value} != expected {}",
                    expected.crate_name
                ));
            }
        }
        _ => gaps.push("CI receipt crate must be non-empty".to_string()),
    }
    match object.get("target").and_then(Value::as_str) {
        Some(value) if !value.trim().is_empty() => {
            if value != expected.target {
                gaps.push(format!(
                    "CI receipt target {value} != expected {}",
                    expected.target
                ));
            }
        }
        _ => gaps.push("CI receipt target must be non-empty".to_string()),
    }
    match string_list(object.get("features")) {
        Some(features) => {
            let mut seen = BTreeSet::new();
            let mut duplicate = false;
            for feature in &features {
                if !seen.insert(feature.clone()) {
                    duplicate = true;
                }
            }
            if duplicate {
                gaps.push("CI receipt features contains a duplicate".to_string());
            }
            let expected_features: BTreeSet<String> = expected.features.iter().cloned().collect();
            if seen != expected_features {
                gaps.push("CI receipt features do not match the manifest".to_string());
            }
        }
        None => gaps.push("CI receipt features must be a list of strings".to_string()),
    }

    let mut tests: Vec<(String, String)> = Vec::new();
    let mut seen_tests: BTreeSet<String> = BTreeSet::new();
    match object.get("tests").and_then(Value::as_array) {
        Some(items) => {
            for item in items {
                let Some(map) = item.as_object() else {
                    gaps.push("CI receipt tests entries must be objects".to_string());
                    continue;
                };
                check_keys(map, &["name", "status"], "CI receipt test entry", &mut gaps);
                let name = match non_empty(map.get("name")) {
                    Some(name) => name,
                    None => {
                        gaps.push("CI receipt test name must be non-empty".to_string());
                        continue;
                    }
                };
                let status = match map.get("status").and_then(Value::as_str) {
                    Some(value) if CI_TEST_STATUSES.contains(&value) => value.to_string(),
                    _ => {
                        gaps.push(format!("CI receipt test {name} has an invalid status"));
                        continue;
                    }
                };
                if !seen_tests.insert(name.clone()) {
                    gaps.push(format!("CI receipt has duplicate test identity {name}"));
                    continue;
                }
                tests.push((name, status));
            }
        }
        None => gaps.push("CI receipt tests must be a list".to_string()),
    }

    let counts = object.get("counts");
    if let Some(Value::Object(map)) = counts {
        check_keys(
            map,
            &["executed", "passed", "failed", "skipped"],
            "CI receipt counts",
            &mut gaps,
        );
    }
    let executed = non_negative_int(counts.and_then(|value| value.get("executed")));
    let passed = non_negative_int(counts.and_then(|value| value.get("passed")));
    let failed = non_negative_int(counts.and_then(|value| value.get("failed")));
    let skipped = non_negative_int(counts.and_then(|value| value.get("skipped")));
    let (executed, passed, failed, skipped) = match (executed, passed, failed, skipped) {
        (Some(executed), Some(passed), Some(failed), Some(skipped)) => {
            (executed, passed, failed, skipped)
        }
        _ => {
            gaps.push("CI receipt counts need executed, passed, failed and skipped integers".to_string());
            (-1, -1, -1, -1)
        }
    };
    if executed >= 0 {
        let executed_sum = passed.checked_add(failed);
        if Some(executed) != executed_sum {
            gaps.push("CI receipt counts.executed must equal passed + failed".to_string());
        }
        let test_count = tests.len() as i64;
        let total_sum = executed_sum.and_then(|sum| sum.checked_add(skipped));
        if total_sum != Some(test_count) {
            gaps.push("CI receipt counts do not match the recorded test identities".to_string());
        }
        let mut counted_passed = 0i64;
        let mut counted_failed = 0i64;
        let mut counted_skipped = 0i64;
        for (_, status) in &tests {
            match status.as_str() {
                "passed" => counted_passed += 1,
                "failed" => counted_failed += 1,
                "skipped" => counted_skipped += 1,
                _ => {}
            }
        }
        if counted_passed != passed || counted_failed != failed || counted_skipped != skipped {
            gaps.push("CI receipt counts disagree with test statuses".to_string());
        }
    }

    let conclusion = object.get("conclusion").and_then(Value::as_str);
    if !conclusion
        .map(|value| CI_CONCLUSIONS.contains(&value))
        .unwrap_or(false)
    {
        gaps.push("CI receipt conclusion must be success, failure, cancelled or skipped".to_string());
    }

    if !gaps.is_empty() {
        return outcome(GAP, gaps.join("; "), "unverified", revision_match);
    }

    if executed == 0 {
        return outcome(
            GAP,
            "CI receipt executed zero tests",
            "unverified",
            revision_match,
        );
    }
    let failed_names: Vec<&str> = tests
        .iter()
        .filter(|(_, status)| status == "failed")
        .map(|(name, _)| name.as_str())
        .collect();
    if failed > 0 || !failed_names.is_empty() {
        return outcome(
            FAIL,
            format!(
                "CI receipt recorded {} failed test(s): {}",
                failed.max(failed_names.len() as i64),
                failed_names.join(", ")
            ),
            "completed_negative",
            revision_match,
        );
    }
    if conclusion != Some("success") {
        return outcome(
            GAP,
            format!(
                "CI receipt conclusion is '{}'",
                conclusion.unwrap_or("unknown")
            ),
            "unverified",
            revision_match,
        );
    }
    if skipped > 0 {
        return outcome(
            GAP,
            format!("CI receipt recorded {skipped} skipped test(s)"),
            "unverified",
            revision_match,
        );
    }

    let mut missing = Vec::new();
    let mut ambiguous = Vec::new();
    let mut not_passed = Vec::new();
    for marker in &markers {
        let matches: Vec<&(String, String)> = tests
            .iter()
            .filter(|(name, _)| marker_matches(name, marker))
            .collect();
        if matches.is_empty() {
            missing.push(marker.clone());
        } else if matches.len() > 1 {
            ambiguous.push(marker.clone());
        } else if matches[0].1 != "passed" {
            not_passed.push(format!("{} ({})", marker, matches[0].1));
        }
    }
    let mut problems = Vec::new();
    if !missing.is_empty() {
        problems.push(format!(
            "CI receipt missing required test(s): {}",
            missing.join(", ")
        ));
    }
    if !ambiguous.is_empty() {
        problems.push(format!(
            "CI receipt has ambiguous required test identity: {}",
            ambiguous.join(", ")
        ));
    }
    if !not_passed.is_empty() {
        problems.push(format!(
            "CI receipt required test(s) did not pass: {}",
            not_passed.join(", ")
        ));
    }
    if !problems.is_empty() {
        return outcome(
            GAP,
            problems.join("; "),
            "unverified",
            revision_match,
        );
    }

    outcome(
        PASS,
        format!(
            "verified CI receipt run {}/{} crate={} target={} executed={} passed={} failed={} skipped={}",
            run_id.unwrap_or_default(),
            run_attempt.unwrap_or_default(),
            expected.crate_name,
            expected.target,
            executed,
            passed,
            failed,
            skipped
        ),
        "verified_ci",
        revision_match,
    )
}

pub fn evaluate_rust_test_ci(spec: &Value, ci_dir: &Path, build: &Value) -> CiOutcome {
    let expected = match spec_metadata(spec) {
        Ok(spec) => spec,
        Err(error) => return outcome(GAP, error, "unverified", None),
    };
    if let Err(error) = required_markers(spec) {
        return outcome(GAP, error, "unverified", None);
    }
    let path = ci_dir.join(&expected.receipt);
    if !path.is_file() {
        return outcome(
            GAP,
            format!(
                "missing CI result receipt {} in explicit evidence directory",
                expected.receipt
            ),
            "missing_input",
            None,
        );
    }
    let data = match fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())
        }) {
        Ok(data) => data,
        Err(error) => {
            return outcome(
                GAP,
                format!("CI result receipt is unreadable: {error}"),
                "unverified",
                None,
            )
        }
    };
    evaluate_receipt(&data, spec, build)
}

pub fn receipt_from_log(
    log: &str,
    cargo_exit: i32,
    run_id: &str,
    run_attempt: &str,
    commit: &str,
    dirty: bool,
    crate_name: &str,
    target: &str,
    features: &[String],
    workflow: &str,
    job: &str,
) -> Result<Value, String> {
    if !is_positive_digit_text(run_id) {
        return Err("run-id must be a positive numeric identifier".to_string());
    }
    if !is_positive_digit_text(run_attempt) {
        return Err("run-attempt must be a positive integer".to_string());
    }
    if !valid_commit(commit) {
        return Err("commit must be a 7-64 character lowercase hex revision".to_string());
    }
    let crate_name = crate_name.trim();
    let target = target.trim();
    if crate_name.is_empty() || target.is_empty() {
        return Err("crate and target must be non-empty".to_string());
    }
    let workflow = workflow.trim();
    let job = job.trim();
    if workflow.is_empty() || job.is_empty() {
        return Err("workflow and job must be non-empty".to_string());
    }
    let mut seen_features: BTreeSet<&str> = BTreeSet::new();
    for feature in features {
        if feature.trim().is_empty() || feature.trim() != feature.as_str() {
            return Err(format!("invalid feature name '{feature}'"));
        }
        if !seen_features.insert(feature.as_str()) {
            return Err(format!("duplicate feature {feature}"));
        }
    }
    let mut tests: Vec<(String, String)> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for raw in log.lines() {
        let line = raw.trim();
        let Some(rest) = line.strip_prefix("test ") else {
            continue;
        };
        let Some((name, outcome_text)) = rest.split_once(" ... ") else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || name == "result:" {
            continue;
        }
        let outcome_text = outcome_text.trim();
        let status = if outcome_text == "ok" || outcome_text.starts_with("ok ") {
            "passed"
        } else if outcome_text == "FAILED" || outcome_text.starts_with("FAILED ") {
            "failed"
        } else if outcome_text == "ignored" || outcome_text.starts_with("ignored") {
            "skipped"
        } else {
            continue;
        };
        if !seen.insert(name.to_string()) {
            return Err(format!("duplicate cargo test output for {name}"));
        }
        tests.push((name.to_string(), status.to_string()));
    }
    let passed = tests.iter().filter(|(_, status)| status == "passed").count() as i64;
    let failed = tests.iter().filter(|(_, status)| status == "failed").count() as i64;
    let skipped = tests.iter().filter(|(_, status)| status == "skipped").count() as i64;
    let executed = passed + failed;
    let conclusion = if cargo_exit != 0 || failed > 0 {
        "failure"
    } else if executed == 0 {
        "skipped"
    } else {
        "success"
    };
    Ok(json!({
        "schema": CI_SCHEMA,
        "producer": CI_PRODUCER,
        "workflow": workflow,
        "job": job,
        "run_id": run_id,
        "run_attempt": run_attempt,
        "commit": commit,
        "dirty": dirty,
        "crate": crate_name,
        "target": target,
        "features": features,
        "tests": tests
            .iter()
            .map(|(name, status)| json!({"name": name, "status": status}))
            .collect::<Vec<_>>(),
        "counts": {
            "executed": executed,
            "passed": passed,
            "failed": failed,
            "skipped": skipped,
        },
        "conclusion": conclusion,
    }))
}

fn need(
    args: &[String],
    index: &mut usize,
    flag: &str,
    inline: &Option<String>,
) -> Result<String, i32> {
    if let Some(value) = inline {
        return Ok(value.clone());
    }
    if *index + 1 >= args.len() {
        eprintln!("office-readiness-ci-receipt: {flag} requires a value");
        return Err(2);
    }
    *index += 1;
    Ok(args[*index].clone())
}

pub fn ci_receipt_cli(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "usage: office_readiness_ci_receipt --manifest PATH --evidence-id ID --log PATH --out PATH --run-id ID --run-attempt N --commit SHA --dirty true|false [--workflow CI] [--job workspace-tests] [--cargo-exit N]"
        );
        return 0;
    }
    let root = super::codec::normalize_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let mut manifest_path = root.join("ops").join("office-readiness-3727.yaml");
    let mut evidence_id: Option<String> = None;
    let mut log_path: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut run_id: Option<String> = None;
    let mut run_attempt: Option<String> = None;
    let mut commit: Option<String> = None;
    let mut dirty: Option<bool> = None;
    let mut workflow = CI_WORKFLOW.to_string();
    let mut job = CI_JOB.to_string();
    let mut cargo_exit = 0i32;
    let mut index = 0usize;
    while index < args.len() {
        let raw = &args[index];
        let (flag, inline) = match raw.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (raw.as_str(), None),
        };
        let parsed = match flag {
            "--manifest" => need(args, &mut index, flag, &inline).map(|value| {
                manifest_path = std::path::PathBuf::from(value);
            }),
            "--evidence-id" => need(args, &mut index, flag, &inline).map(|value| evidence_id = Some(value)),
            "--log" => need(args, &mut index, flag, &inline).map(|value| log_path = Some(value)),
            "--out" => need(args, &mut index, flag, &inline).map(|value| out_path = Some(value)),
            "--run-id" => need(args, &mut index, flag, &inline).map(|value| run_id = Some(value)),
            "--run-attempt" => need(args, &mut index, flag, &inline).map(|value| run_attempt = Some(value)),
            "--commit" => need(args, &mut index, flag, &inline).map(|value| commit = Some(value)),
            "--workflow" => need(args, &mut index, flag, &inline).map(|value| workflow = value),
            "--job" => need(args, &mut index, flag, &inline).map(|value| job = value),
            "--dirty" => need(args, &mut index, flag, &inline).and_then(|value| match value.as_str() {
                "true" => {
                    dirty = Some(true);
                    Ok(())
                }
                "false" => {
                    dirty = Some(false);
                    Ok(())
                }
                _ => {
                    eprintln!("office-readiness-ci-receipt: --dirty expects true or false");
                    Err(2)
                }
            }),
            "--cargo-exit" => need(args, &mut index, flag, &inline).and_then(|value| {
                value.parse::<i32>().map(|code| cargo_exit = code).map_err(|_| {
                    eprintln!("office-readiness-ci-receipt: --cargo-exit expects an integer");
                    2
                })
            }),
            other => {
                eprintln!("office-readiness-ci-receipt: unrecognized argument {other}");
                Err(2)
            }
        };
        if let Err(code) = parsed {
            return code;
        }
        index += 1;
    }
    let evidence_id = match evidence_id {
        Some(value) => value,
        None => {
            eprintln!("office-readiness-ci-receipt: --evidence-id is required");
            return 2;
        }
    };
    let log_path = match log_path {
        Some(value) => value,
        None => {
            eprintln!("office-readiness-ci-receipt: --log is required");
            return 2;
        }
    };
    let out_path = match out_path {
        Some(value) => value,
        None => {
            eprintln!("office-readiness-ci-receipt: --out is required");
            return 2;
        }
    };
    let run_id = match run_id {
        Some(value) => value,
        None => {
            eprintln!("office-readiness-ci-receipt: --run-id is required");
            return 2;
        }
    };
    let run_attempt = match run_attempt {
        Some(value) => value,
        None => {
            eprintln!("office-readiness-ci-receipt: --run-attempt is required");
            return 2;
        }
    };
    let commit = match commit {
        Some(value) => value,
        None => {
            eprintln!("office-readiness-ci-receipt: --commit is required");
            return 2;
        }
    };
    let dirty = match dirty {
        Some(value) => value,
        None => {
            eprintln!("office-readiness-ci-receipt: --dirty true|false is required");
            return 2;
        }
    };
    let manifest = match super::readiness_manifest::load_manifest(&manifest_path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("office-readiness-ci-receipt: unusable manifest: {error}");
            return 2;
        }
    };
    let spec = match manifest
        .get("evidence")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(evidence_id.as_str()))
        }) {
        Some(spec) if spec.get("kind").and_then(Value::as_str) == Some("rust_test") => spec,
        _ => {
            eprintln!(
                "office-readiness-ci-receipt: no rust_test evidence '{evidence_id}' in manifest"
            );
            return 2;
        }
    };
    let metadata = match spec_metadata(spec) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("office-readiness-ci-receipt: {error}");
            return 2;
        }
    };
    if let Err(error) = required_markers(spec) {
        eprintln!("office-readiness-ci-receipt: {error}");
        return 2;
    }
    let log = match fs::read_to_string(&log_path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("office-readiness-ci-receipt: cannot read log: {error}");
            return 2;
        }
    };
    let receipt = match receipt_from_log(
        &log,
        cargo_exit,
        &run_id,
        &run_attempt,
        &commit,
        dirty,
        &metadata.crate_name,
        &metadata.target,
        &metadata.features,
        &workflow,
        &job,
    ) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("office-readiness-ci-receipt: {error}");
            return 2;
        }
    };
    let out = Path::new(&out_path);
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(error) = fs::create_dir_all(parent) {
                eprintln!("office-readiness-ci-receipt: {error}");
                return 2;
            }
        }
    }
    let text = match serde_json::to_string_pretty(&receipt) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("office-readiness-ci-receipt: {error}");
            return 2;
        }
    };
    if let Err(error) = fs::write(out, format!("{text}\n")) {
        eprintln!("office-readiness-ci-receipt: {error}");
        return 2;
    }
    println!(
        "office-readiness CI receipt: tests={} passed={} failed={} skipped={} conclusion={}",
        receipt["counts"]["executed"],
        receipt["counts"]["passed"],
        receipt["counts"]["failed"],
        receipt["counts"]["skipped"],
        receipt["conclusion"].as_str().unwrap_or("unknown")
    );
    0
}
