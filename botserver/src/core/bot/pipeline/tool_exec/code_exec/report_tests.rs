use serde_json::json;

use super::{CallReport, CallStatus, ProgramReport};
use crate::core::sandbox::{ExecutionCapture, SandboxBackendKind, SandboxOutcome};

fn capture(exit: i32, stdout: &str, stderr: &str) -> ExecutionCapture {
    ExecutionCapture {
        exit_code: Some(exit),
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
        timed_out: false,
        artifacts: Vec::new(),
        wall_time_ms: 120,
    }
}

fn outcome(exit: i32, stdout: &str) -> SandboxOutcome {
    SandboxOutcome::executed(
        SandboxBackendKind::Local,
        "pandoc --in a.md",
        "configured",
        None,
        capture(exit, stdout, ""),
    )
}

#[test]
fn a_zero_exit_call_is_ok_and_keeps_its_fields() {
    let report = CallReport::from_outcome(0, 0, "pandoc", &outcome(0, "done"), 2_000);
    assert_eq!(report.status, CallStatus::Ok);
    assert_eq!(report.code, "ok");
    assert_eq!(report.exit, Some(0));
    assert_eq!(report.duration_ms, 120);
    assert!(!report.truncated);
    let payload = report.to_json();
    assert_eq!(payload["stdout"], "done");
    assert_eq!(payload["exit"], 0);
}

#[test]
fn a_non_zero_exit_is_a_typed_failure_and_not_a_refusal() {
    let report = CallReport::from_outcome(0, 0, "pandoc", &outcome(3, ""), 2_000);
    assert_eq!(report.status, CallStatus::Failed);
    assert_eq!(report.code, "exit_non_zero");
}

#[test]
fn a_timed_out_sandbox_is_typed_not_rendered_as_output() {
    let mut capture = capture(0, "", "");
    capture.timed_out = true;
    capture.exit_code = None;
    let timed_out =
        SandboxOutcome::executed(SandboxBackendKind::Ssh, "sleep 60", "run", None, capture);
    let report = CallReport::from_outcome(0, 0, "sh", &timed_out, 2_000);
    assert_eq!(report.status, CallStatus::TimedOut);
    assert_eq!(report.code, "sandbox_timeout");
    assert_eq!(report.to_json()["code"], "sandbox_timeout");
}

#[test]
fn a_long_stream_is_clipped_and_flagged_truncated() {
    let long = "a".repeat(5_000);
    let report = CallReport::from_outcome(0, 0, "pandoc", &outcome(0, &long), 2_000);
    assert!(report.truncated);
    assert_eq!(report.stdout.chars().count(), 2_003);
    assert_eq!(report.to_json()["truncated"], true);
}

#[test]
fn an_all_ok_program_is_completed() {
    let calls = vec![
        CallReport::from_outcome(0, 0, "pandoc", &outcome(0, "a"), 2_000),
        CallReport::from_outcome(1, 1, "pandoc", &outcome(0, "b"), 2_000),
    ];
    let report = ProgramReport::from_calls(2, calls, 400, None);
    assert_eq!(report.status, "completed");
    assert_eq!(report.code, "ok");
    assert_eq!(report.sandbox_ms, 240);
    assert!(report.headline().contains("2 ok"));
}

#[test]
fn a_mixed_program_is_partial_and_names_its_first_non_ok_code() {
    let calls = vec![
        CallReport::from_outcome(0, 0, "pandoc", &outcome(0, "a"), 2_000),
        CallReport::refused(1, 0, "pandoc", "tool_not_associated", "refused: no grant"),
    ];
    let report = ProgramReport::from_calls(2, calls, 400, None);
    assert_eq!(report.status, "partial");
    assert_eq!(report.code, "tool_not_associated");
    assert_eq!(report.to_json()["code"], "tool_not_associated");
}

#[test]
fn a_program_that_spent_its_budget_stops_with_that_code() {
    let calls = vec![
        CallReport::from_outcome(0, 0, "pandoc", &outcome(0, "a"), 2_000),
        CallReport::skipped(1, 1, "pandoc", "budget_exhausted"),
    ];
    let report = ProgramReport::from_calls(2, calls, 130_000, Some("budget_exhausted"));
    assert_eq!(report.status, "stopped");
    assert_eq!(report.code, "budget_exhausted");
    assert!(report.headline().contains("1 not run"));
}

#[test]
fn an_invalid_program_reports_its_own_code_and_no_calls() {
    let report = ProgramReport::invalid("program_too_large", "too many calls");
    assert_eq!(report.status, "refused");
    assert_eq!(report.code, "program_too_large");
    assert!(report.calls.is_empty());
    assert_eq!(report.to_json()["detail"], json!("too many calls"));
}

#[test]
fn the_model_reads_json_and_never_a_bare_stream() {
    let calls = vec![CallReport::from_outcome(
        0,
        0,
        "pandoc",
        &outcome(0, "raw bytes here"),
        2_000,
    )];
    let report = ProgramReport::from_calls(1, calls, 120, None);
    let text = report.for_model();
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("model text is JSON");
    assert_eq!(parsed["calls"][0]["stdout"], "raw bytes here");
    assert_eq!(parsed["calls"][0]["code"], "ok");
}

#[test]
fn a_long_report_is_compacted_into_valid_json_within_the_followup_budget() {
    let long = "x".repeat(5_000);
    let calls: Vec<CallReport> = (0..24)
        .map(|index| CallReport::from_outcome(index, index, "pandoc", &outcome(0, &long), 2_000))
        .collect();
    let report = ProgramReport::from_calls(calls.len(), calls, 2_880, None);
    let text = report.for_model();
    assert!(
        text.chars().count() <= super::MODEL_REPORT_CHARS,
        "the document must fit the follow-up budget: {} chars",
        text.chars().count()
    );
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("compacted text is JSON");
    let calls = parsed["calls"].as_array().expect("calls stay an array");
    assert_eq!(calls.len(), 24);
    assert_eq!(calls[0]["truncated"], true);
}
