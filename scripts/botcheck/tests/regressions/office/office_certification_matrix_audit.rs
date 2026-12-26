//! Offline certification-matrix audit for #4245.
//!
//! Checks that the published matrix, manifest, negative controls and declared
//! gaps agree, and that native desktop / product lifecycle stages stay visible
//! as unverified instead of being reported as passing.

#[path = "office_certification_audit_support/mod.rs"]
mod audit;

use audit::{ensure, read_json, req, req_array, req_bool, req_str, req_u64};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;

const REVISION: &str = "2026-12-17.1";
const COMBINED: [&str; 3] = ["DOCX-AGREEMENT-01", "XLSX-CLOSE-01", "PPTX-BOARD-01"];
const LIFECYCLE_STAGES: [&str; 5] = [
    "open_verified",
    "round_trip_verified",
    "protected_read_only",
    "native_desktop_reopen",
    "product_open_edit_save",
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check_matrix_row(row: &Value, case: &Value, label: &str) -> Result<(), String> {
    ensure(
        req_str(row, "format", label)? == req_str(case, "format", label)?,
        format!("{label}: matrix/manifest format mismatch"),
    )?;
    ensure(
        req(row, "issues", label)? == req(case, "issues", label)?,
        format!("{label}: matrix/manifest issues mismatch"),
    )?;
    ensure(
        req(row, "required_checks", label)? == req(case, "required_checks", label)?,
        format!("{label}: matrix/manifest required_checks mismatch"),
    )?;
    let issues = req_array(case, "issues", label)?;
    let checks = req_array(case, "required_checks", label)?;
    ensure(!checks.is_empty(), format!("{label}: required_checks is empty"))?;
    for check in checks {
        let issue = req_u64(check, "issue", label)?;
        ensure(
            issues.iter().any(|value| value.as_u64() == Some(issue)),
            format!("{label}: required check issue {issue} is missing from issues"),
        )?;
        ensure(
            !req_str(check, "check", label)?.is_empty(),
            format!("{label}: empty required check text"),
        )?;
    }
    let report_rel = format!("botsampledocs/results/{REVISION}/{label}.json");
    ensure(
        req_str(row, "result_report", label)? == report_rel,
        format!("{label}: result_report mismatch"),
    )?;
    let artifacts = req(case, "results_artifacts", label)?;
    ensure(
        req_str(artifacts, "report", label)? == report_rel,
        format!("{label}: manifest report path mismatch"),
    )?;
    let source_sha = req_str(req(case, "source", label)?, "sha256", label)?;
    ensure(
        req_str(row, "input_sha256", label)? == source_sha,
        format!("{label}: input hash mismatch"),
    )?;
    let stages = req(row, "stages", label)?;
    for stage in ["structure_verification", "unmodified_offline_semantic", "libreoffice_render"] {
        ensure(
            req_str(req(stages, stage, label)?, "status", label)? == "PASS",
            format!("{label}: {stage} must be PASS"),
        )?;
    }
    for stage in LIFECYCLE_STAGES {
        ensure(
            req_str(stages, stage, label)? == "not run",
            format!("{label}: {stage} must stay not run"),
        )?;
    }
    ensure(
        !req_bool(stages, "failed", label)?,
        format!("{label}: offline stage must not be marked failed"),
    )?;
    ensure(
        req_array(row, "known_failures", label)?.is_empty(),
        format!("{label}: offline known_failures must stay empty"),
    )?;
    let role = req_str(case, "role", label)?;
    if role == "combined-complex-case" {
        let edit = req(case, "edit", label)?;
        let allowed = req(edit, "allowed_deltas", label)?;
        ensure(
            !req_array(edit, "allowed_deltas", label)?.is_empty(),
            format!("{label}: combined case needs allowed_deltas"),
        )?;
        let edited_stage = req(stages, "edited_offline_semantic", label)?;
        ensure(
            req_str(edited_stage, "status", label)? == "PASS",
            format!("{label}: edited_offline_semantic must be PASS"),
        )?;
        ensure(
            req(edited_stage, "allowed_deltas", label)? == allowed,
            format!("{label}: edited allowance mismatch"),
        )?;
    } else {
        ensure(
            role == "pinned-starter-no-edit-control",
            format!("{label}: unexpected role {role}"),
        )?;
        ensure(
            req(row, "edited_output_sha256", label)?.is_null(),
            format!("{label}: starter edited_output_sha256 must be null"),
        )?;
        ensure(
            req_str(req(stages, "edited_offline_semantic", label)?, "status", label)?
                == "not applicable",
            format!("{label}: starter edited stage must be not applicable"),
        )?;
    }
    let results = req(case, "results", label)?;
    for stage in [
        "open_verified",
        "round_trip_verified",
        "protected_read_only",
        "native_reopen",
        "product_open_edit_save",
    ] {
        ensure(
            req_str(results, stage, label)? == "not run",
            format!("{label}: manifest results.{stage} must stay not run"),
        )?;
    }
    ensure(
        !req_bool(results, "failed", label)?,
        format!("{label}: manifest results.failed must stay false"),
    )?;
    ensure(
        req_str(results, "offline_report", label)? == report_rel,
        format!("{label}: manifest offline_report mismatch"),
    )
}

#[test]
fn published_matrix_matches_manifest_and_keeps_gaps_visible() -> Result<(), String> {
    let root = repo_root();
    let manifest = read_json(&root.join("botsampledocs/manifest.json"))?;
    let matrix = read_json(&root.join("botsampledocs/matrix.json"))?;
    ensure(
        req_str(&manifest, "revision", "manifest")? == REVISION,
        "manifest revision changed",
    )?;
    ensure(
        req_str(&matrix, "revision", "matrix")? == REVISION,
        "matrix revision mismatch",
    )?;
    ensure(req_u64(&matrix, "issue", "matrix")? == 4245, "matrix issue must be 4245")?;
    ensure(
        req_str(&matrix, "status", "matrix")? == "offline-verified-native-pending",
        "matrix status must stay offline-verified-native-pending",
    )?;
    ensure(
        req_str(&matrix, "matrix_kind", "matrix")? == "per-file-per-stage",
        "matrix must remain per-file-per-stage",
    )?;
    let outcomes = req_array(&matrix, "allowed_outcomes", "matrix")?;
    let expected_outcomes = [
        "open verified",
        "round-trip verified",
        "protected read-only",
        "failed",
        "not run",
    ];
    ensure(
        outcomes.len() == expected_outcomes.len()
            && outcomes
                .iter()
                .zip(expected_outcomes)
                .all(|(actual, expected)| actual.as_str() == Some(expected)),
        "allowed_outcomes must match the five required outcomes",
    )?;

    let claim = req(&matrix, "compatibility_claim", "matrix")?;
    ensure(
        !req_bool(claim, "blanket_format_or_percentage_claim", "claim")?,
        "blanket format/percentage claim must be false",
    )?;
    ensure(
        !req_bool(claim, "desktop_office_certified", "claim")?,
        "desktop_office_certified must be false",
    )?;
    let statement = req_str(claim, "statement", "claim")?.to_ascii_lowercase();
    ensure(
        statement.contains("not run") && statement.contains("block"),
        "compatibility statement must disclose not-run and blocked stages",
    )?;

    let manifest_cases = req_array(&manifest, "cases", "manifest")?;
    let matrix_cases = req_array(&matrix, "cases", "matrix")?;
    ensure(
        manifest_cases.len() == 6 && matrix_cases.len() == manifest_cases.len(),
        "matrix must cover all six manifest cases",
    )?;
    for case in manifest_cases {
        let id = req_str(case, "id", "case")?;
        let row = matrix_cases
            .iter()
            .find(|candidate| candidate.get("id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| format!("matrix missing case {id}"))?;
        check_matrix_row(row, case, id)?;
    }

    let manifest_controls = req_array(&manifest, "negative_controls", "manifest")?;
    let matrix_controls = req_array(&matrix, "negative_controls", "matrix")?;
    ensure(
        matrix_controls.len() == manifest_controls.len(),
        format!(
            "matrix has {} negative controls, manifest has {}",
            matrix_controls.len(),
            manifest_controls.len()
        ),
    )?;
    for control in manifest_controls {
        let id = req_str(control, "id", "negative control")?;
        let row = matrix_controls
            .iter()
            .find(|candidate| candidate.get("id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| format!("matrix missing negative control {id}"))?;
        ensure(
            req_str(row, "format", id)? == req_str(control, "format", id)?,
            format!("{id}: format mismatch"),
        )?;
        ensure(
            req_str(row, "expected", id)? == "rejected",
            format!("{id}: expected must be rejected"),
        )?;
        ensure(
            req_str(row, "mutation_kind", id)?
                == req_str(req(control, "mutation", id)?, "kind", id)?,
            format!("{id}: mutation kind mismatch"),
        )?;
    }

    let mut combined = 0u64;
    let mut starters = 0u64;
    let mut counts = [0u64; 7];
    for row in matrix_cases {
        let id = req_str(row, "id", "matrix case")?;
        let stages = req(row, "stages", id)?;
        if req_str(req(stages, "structure_verification", id)?, "status", id)? == "PASS" {
            counts[0] += 1;
        }
        if req_str(req(stages, "unmodified_offline_semantic", id)?, "status", id)? == "PASS" {
            counts[1] += 1;
        }
        let edited_status = req_str(req(stages, "edited_offline_semantic", id)?, "status", id)?;
        if edited_status == "PASS" {
            counts[2] += 1;
            combined += 1;
        } else if edited_status == "not applicable" {
            starters += 1;
        } else {
            return Err(format!("{id}: unexpected edited status {edited_status}"));
        }
        if req_str(req(stages, "libreoffice_render", id)?, "status", id)? == "PASS" {
            counts[3] += 1;
        }
        let native = req_str(stages, "native_desktop_reopen", id)?;
        ensure(
            native == "not run" || native == "verified",
            format!("{id}: unexpected native stage {native}"),
        )?;
        if native == "verified" {
            counts[4] += 1;
        }
        let product = req_str(stages, "product_open_edit_save", id)?;
        ensure(
            product == "not run" || product == "verified",
            format!("{id}: unexpected product stage {product}"),
        )?;
        if product == "verified" {
            counts[5] += 1;
        }
        if req_bool(stages, "failed", id)? || !req_array(row, "known_failures", id)?.is_empty() {
            counts[6] += 1;
        }
    }
    let summary = req(&matrix, "summary", "matrix")?;
    for (key, expected) in [
        ("cases_total", matrix_cases.len() as u64),
        ("combined_cases_total", combined),
        ("starter_controls_total", starters),
        ("offline_structure_passed", counts[0]),
        ("offline_unmodified_semantic_passed", counts[1]),
        ("offline_edited_semantic_passed", counts[2]),
        ("offline_libreoffice_render_passed", counts[3]),
        ("native_desktop_verified", counts[4]),
        ("product_route_verified", counts[5]),
        ("individual_data_loss_failures", counts[6]),
    ] {
        let actual = req_u64(summary, key, "summary")?;
        ensure(
            actual == expected,
            format!("{key}: summary says {actual}, rows compute {expected}"),
        )?;
    }
    ensure(
        !req_bool(summary, "blanket_percentage_override", "summary")?,
        "blanket_percentage_override must stay false",
    )?;

    let mut covered = BTreeSet::new();
    for entry in req_array(&matrix, "unverified_stages", "matrix")? {
        let stages = req_array(entry, "stages", "unverified_stages")?;
        ensure(!stages.is_empty(), "unverified_stages entry has no stages")?;
        ensure(
            !req_str(entry, "reason", "unverified_stages")?.is_empty(),
            "unverified_stages entry has empty reason",
        )?;
        let cases = req_array(entry, "cases", "unverified_stages")?;
        ensure(!cases.is_empty(), "unverified_stages entry has no cases")?;
        for case_id in cases {
            let case_id = case_id
                .as_str()
                .ok_or_else(|| "unverified_stages case id is not a string".to_string())?;
            ensure(
                matrix_cases
                    .iter()
                    .any(|row| row.get("id").and_then(Value::as_str) == Some(case_id)),
                format!("unverified_stages references unknown case {case_id}"),
            )?;
            for stage in stages {
                let stage = stage
                    .as_str()
                    .ok_or_else(|| "unverified_stages stage is not a string".to_string())?;
                covered.insert((case_id.to_string(), stage.to_string()));
            }
        }
    }
    for row in matrix_cases {
        let id = req_str(row, "id", "matrix case")?;
        let stages = req(row, "stages", id)?;
        for stage in LIFECYCLE_STAGES {
            if req_str(stages, stage, id)? == "not run" {
                ensure(
                    covered.contains(&(id.to_string(), stage.to_string())),
                    format!("{id}: not-run stage {stage} is not declared in unverified_stages"),
                )?;
            }
        }
    }

    let known = req_array(&matrix, "known_failures", "matrix")?;
    ensure(!known.is_empty(), "matrix known_failures must not be empty")?;
    for failure in known {
        let id = req_str(failure, "id", "known_failure")?;
        let status = req_str(failure, "status", id)?;
        ensure(
            status == "failed" || status == "not run",
            format!("{id}: unexpected status {status}"),
        )?;
        ensure(
            req_bool(failure, "blocks_certification", id)?,
            format!("{id}: recorded blocker must set blocks_certification true"),
        )?;
        ensure(!req_str(failure, "detail", id)?.is_empty(), format!("{id}: empty detail"))?;
        ensure(!req_str(failure, "evidence", id)?.is_empty(), format!("{id}: empty evidence"))?;
        if let Some(case_id) = failure.get("case").and_then(Value::as_str) {
            ensure(
                matrix_cases
                    .iter()
                    .any(|row| row.get("id").and_then(Value::as_str) == Some(case_id)),
                format!("{id}: unknown case {case_id}"),
            )?;
        }
        if let Some(related) = failure.get("related_issues") {
            ensure(related.is_array(), format!("{id}: related_issues must be an array"))?;
        }
    }
    for case_id in COMBINED {
        let visible = known.iter().any(|failure| {
            failure.get("case").and_then(Value::as_str) == Some(case_id)
                && failure.get("status").and_then(Value::as_str) == Some("failed")
                && failure.get("blocks_certification").and_then(Value::as_bool) == Some(true)
        });
        ensure(
            visible,
            format!("{case_id}: recorded product lifecycle failure is not visible"),
        )?;
    }
    Ok(())
}
