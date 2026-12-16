//! Rust port of scripts/tests/test_office_key_lifecycle_3721_report.py.

use crate::core::{EvidenceError, REQUIRED_CHECKS, SOURCE_MARKERS};
use crate::drill::run_drill;
use crate::report::{
    detect_build, evaluate, lifecycle_cli, render_text, repo_root, source_contract,
    write_evidence_file,
};
use crate::tests_common::{clean_build, control_record, read_json, seed_source, TempDir};
use serde_json::Value;
use std::fs;
use std::path::Path;

fn row<'a>(report: &'a Value, id: &str) -> &'a Value {
    static NULL_VALUE: Value = Value::Null;
    match report
        .get("rows")
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter().find(|row| {
                row.get("id").and_then(Value::as_str) == Some(id)
            })
        }) {
        Some(value) => value,
        None => &NULL_VALUE,
    }
}

fn opt_path(path: &Path) -> Option<&Path> {
    Some(path)
}

fn seed_temp() -> Result<TempDir, String> {
    let temp = TempDir::new()?;
    seed_source(temp.path())?;
    Ok(temp)
}

#[test]
fn test_validate_only_is_never_green() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let build = clean_build();
    let report = evaluate(
        root,
        false,
        Some(&build),
        opt_path(&root.join("missing.json")),
        opt_path(&root.join("control.json")),
        None,
        false,
        true,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(report.get("result").and_then(Value::as_str), Some("NOT PROVEN"));
    assert_eq!(
        report.get("counts").and_then(|c| c.get("pass")).and_then(Value::as_i64),
        Some(0)
    );
    let gaps: Vec<&str> = report
        .get("gap_list")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    assert!(gaps.contains(&"evidence.machine-transcript"));
    Ok(())
}

#[test]
fn test_missing_evidence_is_gap_after_a_passing_drill() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let build = clean_build();
    let report = evaluate(
        root,
        true,
        Some(&build),
        opt_path(&root.join("missing.json")),
        opt_path(&root.join("control.json")),
        None,
        false,
        true,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(report.get("result").and_then(Value::as_str), Some("NOT PROVEN"));
    let evidence_row = row(&report, "evidence.machine-transcript");
    assert_eq!(evidence_row.get("status").and_then(Value::as_str), Some("GAP"));
    assert!(evidence_row
        .get("detail")
        .and_then(Value::as_str)
        .unwrap_or("")
        .contains("missing evidence record"));
    assert!(
        report
            .get("counts")
            .and_then(|c| c.get("pass"))
            .and_then(Value::as_i64)
            .unwrap_or(0)
            >= REQUIRED_CHECKS.len() as i64
    );
    Ok(())
}

#[test]
fn test_written_evidence_passes_but_missing_control_is_gap() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let evidence_path = root.join("evidence.json");
    let build = clean_build();
    let report = evaluate(
        root,
        true,
        Some(&build),
        opt_path(&evidence_path),
        opt_path(&root.join("control.json")),
        opt_path(&evidence_path),
        false,
        true,
    )
    .map_err(|e| e.to_string())?;
    assert!(evidence_path.is_file());
    let data = read_json(&evidence_path)?;
    assert_eq!(report.get("result").and_then(Value::as_str), Some("NOT PROVEN"));
    let evidence_row = row(&report, "evidence.machine-transcript");
    assert_eq!(evidence_row.get("status").and_then(Value::as_str), Some("PASS"));
    let control_row = row(&report, "control.reviewed-record-3727");
    assert_eq!(control_row.get("status").and_then(Value::as_str), Some("GAP"));
    assert!(control_row
        .get("detail")
        .and_then(Value::as_str)
        .unwrap_or("")
        .contains("does not manufacture"));
    assert_eq!(data.get("issue").and_then(Value::as_i64), Some(3721));
    Ok(())
}

#[test]
fn test_valid_reviewed_control_makes_the_report_pass() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let evidence_path = root.join("evidence.json");
    let control_path = root.join("control.json");
    let build = clean_build();
    evaluate(
        root,
        true,
        Some(&build),
        opt_path(&evidence_path),
        opt_path(&control_path),
        opt_path(&evidence_path),
        false,
        true,
    )
    .map_err(|e| e.to_string())?;
    let evidence = read_json(&evidence_path)?;
    let control = control_record(&evidence);
    fs::write(
        &control_path,
        serde_json::to_string(&control).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let report = evaluate(
        root,
        true,
        Some(&build),
        opt_path(&evidence_path),
        opt_path(&control_path),
        None,
        false,
        false,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(
        report.get("result").and_then(Value::as_str),
        Some("PASS"),
        "gaps={:?} fails={:?}",
        report.get("gap_list"),
        report.get("fail_list")
    );
    assert_eq!(
        report.get("counts").and_then(|c| c.get("fail")).and_then(Value::as_i64),
        Some(0)
    );
    assert_eq!(
        report.get("counts").and_then(|c| c.get("gap")).and_then(Value::as_i64),
        Some(0)
    );
    assert_eq!(
        report.get("counts").and_then(|c| c.get("support")).and_then(Value::as_i64),
        Some(2)
    );
    Ok(())
}

#[test]
fn test_stale_record_is_gap_without_allow_stale() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let evidence_path = root.join("evidence.json");
    let build = clean_build();
    let drill = run_drill(Some(&build), None)?;
    write_evidence_file(&evidence_path, &drill.evidence, false).map_err(|e| e.to_string())?;
    let report = evaluate(
        root,
        true,
        Some(&build),
        opt_path(&evidence_path),
        opt_path(&root.join("control.json")),
        None,
        false,
        true,
    )
    .map_err(|e| e.to_string())?;
    let evidence_row = row(&report, "evidence.machine-transcript");
    assert_eq!(evidence_row.get("status").and_then(Value::as_str), Some("GAP"));
    assert!(evidence_row
        .get("detail")
        .and_then(Value::as_str)
        .unwrap_or("")
        .contains("another drill run"));
    Ok(())
}

#[test]
fn test_write_evidence_refuses_overwrite_without_force() -> Result<(), String> {
    let temp = TempDir::new()?;
    let path = temp.path().join("evidence.json");
    let build = clean_build();
    let drill = run_drill(Some(&build), None)?;
    write_evidence_file(&path, &drill.evidence, false).map_err(|e| e.to_string())?;
    let second: Result<(), EvidenceError> = write_evidence_file(&path, &drill.evidence, false);
    assert!(second.is_err());
    write_evidence_file(&path, &drill.evidence, true).map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn test_cli_without_run_exits_nonzero_with_unrun_rows() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let code = lifecycle_cli(&[
        "--root".to_string(),
        root.to_string_lossy().to_string(),
        "--evidence".to_string(),
        root.join("missing.json").to_string_lossy().to_string(),
        "--control".to_string(),
        root.join("control.json").to_string_lossy().to_string(),
        "--revision".to_string(),
        "abc1234".to_string(),
        "--dirty".to_string(),
        "false".to_string(),
    ]);
    assert_eq!(code, 1);
    let build = clean_build();
    let report = evaluate(
        root,
        false,
        Some(&build),
        opt_path(&root.join("missing.json")),
        opt_path(&root.join("control.json")),
        None,
        false,
        true,
    )
    .map_err(|e| e.to_string())?;
    let text = render_text(&report);
    assert!(text.contains("UNRUN"));
    assert!(text.contains("RESULT: NOT PROVEN"));
    Ok(())
}

#[test]
fn test_cli_write_evidence_requires_run() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let code = lifecycle_cli(&[
        "--root".to_string(),
        root.to_string_lossy().to_string(),
        "--write-evidence".to_string(),
        root.join("evidence.json").to_string_lossy().to_string(),
    ]);
    assert_eq!(code, 2);
    Ok(())
}

#[test]
fn test_cli_json_report_is_written() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let evidence = root.join("evidence.json");
    let report_path = root.join("report.json");
    let code = lifecycle_cli(&[
        "--root".to_string(),
        root.to_string_lossy().to_string(),
        "--run".to_string(),
        "--json".to_string(),
        "--revision".to_string(),
        "abc1234".to_string(),
        "--dirty".to_string(),
        "false".to_string(),
        "--evidence".to_string(),
        evidence.to_string_lossy().to_string(),
        "--control".to_string(),
        root.join("control.json").to_string_lossy().to_string(),
        "--write-evidence".to_string(),
        evidence.to_string_lossy().to_string(),
        "--report".to_string(),
        report_path.to_string_lossy().to_string(),
    ]);
    assert_eq!(code, 1);
    let on_disk = read_json(&report_path)?;
    assert_eq!(on_disk.get("issue").and_then(Value::as_i64), Some(3721));
    assert_eq!(on_disk.get("result").and_then(Value::as_str), Some("NOT PROVEN"));
    assert!(evidence.is_file());
    Ok(())
}

#[test]
fn test_real_checkout_has_the_rust_contract() {
    let root = repo_root();
    let (status, detail) = source_contract(&root);
    assert_eq!(status, "SUPPORT", "{detail}");
}

#[test]
fn test_missing_source_marker_fails() -> Result<(), String> {
    let temp = seed_temp()?;
    let root = temp.path();
    let relative = SOURCE_MARKERS[0].0;
    fs::write(root.join(relative), "no markers here\n").map_err(|e| e.to_string())?;
    let (status, detail) = source_contract(root);
    assert_eq!(status, "FAIL");
    assert!(detail.contains("missing marker"));
    Ok(())
}

#[test]
fn test_detect_build_reads_the_checkout() {
    let build = detect_build(Path::new(&repo_root()));
    let revision = build.get("revision").and_then(Value::as_str).unwrap_or("");
    assert!(!revision.is_empty());
    match build.get("dirty") {
        Some(Value::Bool(_)) | Some(Value::Null) => {}
        other => assert!(false, "unexpected dirty value: {other:?}"),
    }
}
