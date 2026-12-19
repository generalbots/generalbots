//! Fail-closed self-test for the #4166 release evidence fixtures and rules.

use super::packaging::load_and_validate;
use super::record::{load_json, Outcome, Selection};
use super::validate::{validate_record, validate_selection};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(crate) fn fixture_path(name: &str) -> String {
    format!("security/assurance/fixtures/{name}")
}

pub(crate) fn load(root: &Path, relative: &str) -> Result<Value, String> {
    load_json(&root.join(relative))
}

fn find_asset_mut<'a>(
    value: &'a mut Value,
    asset_name: &str,
) -> Option<&'a mut Map<String, Value>> {
    let assets = value.get_mut("assets")?.as_array_mut()?;
    for asset in assets.iter_mut() {
        let map = asset.as_object_mut()?;
        if map.get("name").and_then(Value::as_str) == Some(asset_name) {
            return Some(map);
        }
    }
    None
}

pub(crate) fn set_asset_field(
    value: &mut Value,
    asset_name: &str,
    field: &str,
    replacement: Value,
) -> bool {
    match find_asset_mut(value, asset_name) {
        Some(map) => {
            map.insert(field.to_string(), replacement);
            true
        }
        None => false,
    }
}

pub(crate) fn set_check(
    value: &mut Value,
    asset_name: &str,
    check_name: &str,
    field: &str,
    replacement: Value,
) -> bool {
    let Some(asset) = find_asset_mut(value, asset_name) else {
        return false;
    };
    let Some(checks) = asset.get_mut("checks").and_then(Value::as_object_mut) else {
        return false;
    };
    let Some(check) = checks.get_mut(check_name).and_then(Value::as_object_mut) else {
        return false;
    };
    check.insert(field.to_string(), replacement);
    true
}

pub(crate) fn set_expected_required(value: &mut Value, asset_name: &str, replacement: Value) -> bool {
    let Some(expected) = value.get_mut("expected_assets").and_then(Value::as_array_mut) else {
        return false;
    };
    for item in expected.iter_mut() {
        let Some(map) = item.as_object_mut() else {
            continue;
        };
        if map.get("name").and_then(Value::as_str) == Some(asset_name) {
            map.insert("required".to_string(), replacement);
            return true;
        }
    }
    false
}

pub(crate) fn check_report(name: &str, report: &super::record::Report) -> Result<(), String> {
    if report.errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{name}: expected no validation errors, got: {}",
            report.errors.join("; ")
        ))
    }
}

pub(crate) fn expect_error(
    name: &str,
    errors: &[String],
    fragment: &str,
) -> Result<(), String> {
    if errors.iter().any(|error| error.contains(fragment)) {
        Ok(())
    } else {
        Err(format!(
            "{name}: expected error containing `{fragment}`, got: {}",
            if errors.is_empty() {
                "(no errors)".to_string()
            } else {
                errors.join("; ")
            }
        ))
    }
}

pub(crate) fn expect_outcome(name: &str, report: &super::record::Report, expected: Outcome) -> Result<(), String> {
    if report.outcome == expected {
        Ok(())
    } else {
        Err(format!(
            "{name}: expected outcome {}, got {} ({})",
            expected.as_str(),
            report.outcome.as_str(),
            report
                .lines
                .last()
                .cloned()
                .unwrap_or_else(|| "no lines".to_string())
        ))
    }
}

pub(crate) fn expect_asset_line(
    name: &str,
    report: &super::record::Report,
    asset: &str,
    fragment: &str,
) -> Result<(), String> {
    let matched = report
        .asset_lines
        .iter()
        .any(|line| line.contains(&format!("asset {asset} ")) && line.contains(fragment));
    if matched {
        Ok(())
    } else {
        Err(format!(
            "{name}: asset `{asset}` line lacks `{fragment}`"
        ))
    }
}

fn expect_selection_errors(
    name: &str,
    record: &Value,
    selection: &Selection,
    fragment: &str,
) -> Result<(), String> {
    let errors = validate_selection(record, selection);
    expect_error(name, &errors, fragment)
}

fn run_checks(root: &Path) -> Vec<String> {
    let (packaging_result, packaging_errors) = load_and_validate(root);
    let mut failures: Vec<String> = Vec::new();
    if !packaging_errors.is_empty() {
        failures.push(format!(
            "packaging declarations: {}",
            packaging_errors.join("; ")
        ));
    }
    let packaging = match packaging_result {
        Ok(packaging) => packaging,
        Err(error) => {
            failures.push(format!("packaging load failed: {error}"));
            return failures;
        }
    };

    let example = match load(root, "security/assurance/release-evidence.example.json") {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("example: {error}"));
            return failures;
        }
    };
    let example_report = validate_record(&example, &packaging);
    if let Err(error) = check_report("example", &example_report)
        .and_then(|_| expect_outcome("example", &example_report, Outcome::Partial))
    {
        failures.push(error);
    }

    let checksums = match load(root, &fixture_path("release-evidence.checksums-only.json")) {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("checksums-only: {error}"));
            return failures;
        }
    };
    let checksums_report = validate_record(&checksums, &packaging);
    if let Err(error) = check_report("checksums-only", &checksums_report)
        .and_then(|_| expect_outcome("checksums-only", &checksums_report, Outcome::Partial))
    {
        failures.push(error);
    }
    if checksums_report.verified_claims != vec!["checksum".to_string()] {
        failures.push(format!(
            "checksums-only: verified_claims must be exactly checksum, got {:?}",
            checksums_report.verified_claims
        ));
    }
    let mut mutated = checksums.clone();
    if !set_check(
        &mut mutated,
        "generalbots-7.1.2-linux-x86_64.tar.gz",
        "artifact_signature",
        "state",
        Value::String("verified".to_string()),
    ) {
        failures.push("checksums-only mutation failed: signature state".to_string());
    } else if !set_check(
        &mut mutated,
        "generalbots-7.1.2-linux-x86_64.tar.gz",
        "artifact_signature",
        "reference",
        Value::String("SHA256SUMS".to_string()),
    ) {
        failures.push("checksums-only mutation failed: signature reference".to_string());
    } else {
        let report = validate_record(&mutated, &packaging);
        if let Err(error) = expect_error(
            "checksums-only cannot claim signature from checksum",
            &report.errors,
            "artifact_signature",
        ) {
            failures.push(error);
        }
    }
    let mut mutated = checksums.clone();
    let _ = set_check(
        &mut mutated,
        "generalbots-7.1.2-linux-x86_64.tar.gz",
        "provenance",
        "state",
        Value::String("verified".to_string()),
    );
    let _ = set_check(
        &mut mutated,
        "generalbots-7.1.2-linux-x86_64.tar.gz",
        "provenance",
        "reference",
        Value::String("provenance.json".to_string()),
    );
    let report = validate_record(&mutated, &packaging);
    if let Err(error) = expect_error(
        "build-stage provenance cannot satisfy per-asset provenance",
        &report.errors,
        "build-stage provenance.json",
    ) {
        failures.push(error);
    }
    let mut mutated = checksums.clone();
    let _ = set_check(
        &mut mutated,
        "generalbots-7.1.2-linux-x86_64.tar.gz",
        "checksum",
        "reference",
        Value::String("SHA256SUMS-mobile".to_string()),
    );
    let report = validate_record(&mutated, &packaging);
    if let Err(error) = expect_error(
        "product checksum cannot use mobile checksum file",
        &report.errors,
        "checksum",
    ) {
        failures.push(error);
    }

    let partial = match load(
        root,
        &fixture_path("release-evidence.partial-pending-sibling.json"),
    ) {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("partial-pending-sibling: {error}"));
            Value::Null
        }
    };
    if partial.is_object() {
        let report = validate_record(&partial, &packaging);
        if let Err(error) = check_report("partial-pending-sibling", &report)
            .and_then(|_| expect_outcome("partial-pending-sibling", &report, Outcome::Partial))
            .and_then(|_| {
                expect_asset_line(
                    "partial-pending-sibling",
                    &report,
                    "generalbots-x64.msi",
                    "artifact_signature=pending",
                )
            })
        {
            failures.push(error);
        }
        let mut mutated = partial.clone();
        let _ = set_check(
            &mut mutated,
            "generalbots-x64.msi",
            "artifact_signature",
            "state",
            Value::String("verified".to_string()),
        );
        let _ = set_check(
            &mut mutated,
            "generalbots-x64.msi",
            "artifact_signature",
            "reference",
            Value::String("generalbots-7.1.2-linux-x86_64.deb.bundle".to_string()),
        );
        let report = validate_record(&mutated, &packaging);
        if let Err(error) = expect_error(
            "pending sibling cannot borrow another asset bundle",
            &report.errors,
            "artifact_signature",
        ) {
            failures.push(error);
        }
    }

    let rollback = match load(root, &fixture_path("release-evidence.rollback-earlier.json")) {
        Ok(value) => value,
        Err(error) => {
            failures.push(format!("rollback-earlier: {error}"));
            Value::Null
        }
    };
    if rollback.is_object() {
        let report = validate_record(&rollback, &packaging);
        if let Err(error) = check_report("rollback-earlier", &report)
            .and_then(|_| expect_outcome("rollback-earlier", &report, Outcome::Complete))
        {
            failures.push(error);
        }
        let matching = Selection {
            channel: "product".to_string(),
            release_tag: "v7.1.1".to_string(),
            source_commit: "b".repeat(40),
            build_run_id: "222222222".to_string(),
            asset_name: "generalbots-7.1.1-linux-x86_64.tar.gz".to_string(),
            asset_sha256: "d".repeat(64),
        };
        let errors = validate_selection(&rollback, &matching);
        if !errors.is_empty() {
            failures.push(format!(
                "rollback-earlier selection should match: {}",
                errors.join("; ")
            ));
        }
        let mismatches: [(&str, Selection, &str); 6] = [
            (
                "release transfer",
                Selection {
                    release_tag: "v7.1.2".to_string(),
                    ..matching.clone()
                },
                "selected release",
            ),
            (
                "commit transfer",
                Selection {
                    source_commit: "a".repeat(40),
                    ..matching.clone()
                },
                "selected commit",
            ),
            (
                "build run transfer",
                Selection {
                    build_run_id: "123456789".to_string(),
                    ..matching.clone()
                },
                "selected build run",
            ),
            (
                "edition transfer",
                Selection {
                    channel: "mobile".to_string(),
                    ..matching.clone()
                },
                "selected channel",
            ),
            (
                "release asset transfer",
                Selection {
                    asset_name: "generalbots-7.1.2-linux-x86_64.tar.gz".to_string(),
                    ..matching.clone()
                },
                "no evidence entry",
            ),
            (
                "digest transfer",
                Selection {
                    asset_sha256: "e".repeat(64),
                    ..matching.clone()
                },
                "selected asset digest",
            ),
        ];
        for (name, selection, fragment) in mismatches {
            if let Err(error) = expect_selection_errors(name, &rollback, &selection, fragment) {
                failures.push(error);
            }
        }
    }
    super::selftest_remaining::check_remaining(root, &packaging, &mut failures);
    failures
}

pub fn self_test() -> i32 {
    let root = repo_root();
    let failures = run_checks(&root);
    if failures.is_empty() {
        println!(
            "release_evidence self-test: PASS - checksums-only, pending sibling, non-transfer, unsigned native, mobile absence/missing, failed and rollback fixtures"
        );
        0
    } else {
        println!(
            "release_evidence self-test: FAIL ({} problem(s))",
            failures.len()
        );
        for failure in failures {
            println!("  - {failure}");
        }
        1
    }
}
