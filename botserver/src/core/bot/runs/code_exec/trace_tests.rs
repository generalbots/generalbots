//! Tests for the trace: redaction, payload shape, frame validation.

use std::sync::Arc;

use botevents::{DefaultRedactor, EventPipeline};

use super::*;

fn record() -> CallRecord {
    CallRecord {
        call_id: "code-1/call0".to_string(),
        tool: "curl".to_string(),
        args: redact_args(&json!({
            "url": "https://example.invalid/a1",
            "authorization": "Bearer super-secret-canary",
            "api_key": "k-123",
            "nested": { "password": "hunter2", "keep": "visible" }
        })),
        status: CallOutcome::Ok,
        summary: "sandbox completed on local · exit 0".to_string(),
        refusal: None,
        message: None,
        duration_ms: 812,
    }
}

fn trace() -> CodeTrace {
    let mut failed = record();
    failed.call_id = "code-1/call1".to_string();
    failed.status = CallOutcome::Refused;
    failed.refusal = Some(
        "refused: this session has no grant for 'inventory.update' on 'inventory'".to_string(),
    );
    CodeTrace {
        step_id: "code-1".to_string(),
        language: "gbcode/1".to_string(),
        code: "for item in items\n    call curl\nend".to_string(),
        status: CodeStatus::Failed,
        calls: vec![record(), failed],
        duration_ms: 1_400,
        vm_seconds: 2,
        refusal: None,
        message: None,
    }
}

#[test]
fn the_trace_carries_code_calls_and_the_totals() {
    let payload = trace().to_json();
    for key in [
        "step_id",
        "language",
        "code",
        "status",
        "calls",
        "calls_ok",
        "calls_failed",
        "calls_refused",
        "duration_ms",
        "vm_seconds",
    ] {
        assert!(payload.get(key).is_some(), "{key} is missing");
    }
    assert_eq!(payload["calls"][0]["tool"], "curl");
    assert_eq!(payload["calls"][0]["duration_ms"], 812);
    assert_eq!(payload["calls_refused"], 1);
    assert_eq!(payload["vm_seconds"], 2);
}

#[test]
fn arguments_are_redacted_by_key_and_clipped() {
    let redacted = redact_args(&json!({
        "url": "https://example.invalid/a1",
        "authorization": "Bearer super-secret-canary",
        "api_key": "k-123",
        "long": "x".repeat(20_000),
        "nested": { "password": "hunter2", "keep": "visible" }
    }));
    assert_eq!(redacted["authorization"], json!("[redacted]"));
    assert_eq!(redacted["api_key"], json!("[redacted]"));
    assert_eq!(redacted["nested"]["password"], json!("[redacted]"));
    assert_eq!(redacted["nested"]["keep"], json!("visible"));
    assert_eq!(redacted["url"], json!("https://example.invalid/a1"));
    assert!(
        redacted["long"]
            .as_str()
            .is_some_and(|text| text.chars().count() <= MAX_ARG_CHARS),
        "a long value must be clipped"
    );
}

#[test]
fn a_refused_call_is_denied_and_names_no_backend_detail() {
    let refused = CallRecord {
        call_id: "code-1/call1".to_string(),
        tool: "inventory.update".to_string(),
        args: json!({}),
        status: CallOutcome::Refused,
        summary: String::new(),
        refusal: Some("refused: this session has no grant for 'inventory.update'".to_string()),
        message: None,
        duration_ms: 0,
    };
    assert_eq!(refused.status.ledger_status(), "denied");
    let payload = call_detail(&refused);
    assert_eq!(payload["status"], "refused");
    assert!(payload["refusal"]
        .as_str()
        .is_some_and(|text| !text.is_empty()));
}

#[test]
fn the_call_frame_is_a_tool_result_the_validator_accepts() {
    let pipeline = EventPipeline::new(Arc::new(
        DefaultRedactor::new().with_secrets(["super-secret-canary"]),
    ));
    let envelope = pipeline
        .prepare(pending_call("thread-1", "run-1", &record()))
        .unwrap_or_else(|error| panic!("a code-execution call frame must validate: {error}"));
    assert_eq!(envelope.event_type, EventType::ToolCallResult);
    assert_eq!(envelope.data["call_id"], "code-1/call0");
    assert_eq!(envelope.data["status"], "ok");
    assert_eq!(envelope.data["event"], CODE_EXEC_CALL_EVENT);
    assert!(!envelope.data.to_string().contains("super-secret-canary"));
    assert!(!envelope.data.to_string().contains("k-123"));
}

#[test]
fn the_summary_frame_keeps_the_code_and_the_vm_seconds() {
    let pipeline = EventPipeline::new(Arc::new(DefaultRedactor::new()));
    let envelope = pipeline
        .prepare(pending_trace("thread-1", "run-1", &trace()))
        .unwrap_or_else(|error| panic!("a code-execution frame must validate: {error}"));
    assert_eq!(envelope.data["event"], CODE_EXEC_EVENT);
    assert_eq!(envelope.data["result"]["vm_seconds"], 2);
    assert_eq!(envelope.data["result"]["calls"][1]["status"], "refused");
    assert!(envelope.data["result"]["code"]
        .as_str()
        .is_some_and(|code| code.contains("call curl")));
}

#[test]
fn a_run_that_never_reached_the_sandbox_still_leaves_a_frame() {
    let pipeline = EventPipeline::new(Arc::new(DefaultRedactor::new()));
    let envelope = pipeline
        .prepare(pending_empty(
            "thread-1",
            "run-1",
            "code-9",
            "gbcode/1\nitems: 0\nend",
            CodeStatus::Unavailable,
            Some("this node did not build a sandbox registry"),
        ))
        .unwrap_or_else(|error| panic!("an empty frame must validate: {error}"));
    assert_eq!(envelope.data["status"], "error");
    assert_eq!(envelope.data["result"]["status"], "unavailable");
    assert_eq!(
        envelope.data["result"]["calls"].as_array().map(Vec::len),
        Some(0)
    );
}

/// A stopped run reports the run-event `timeout` status: it did not finish.
#[test]
fn every_status_maps_to_the_run_event_vocabulary() {
    assert_eq!(CodeStatus::Completed.ledger_status(), "ok");
    assert_eq!(CodeStatus::Refused.ledger_status(), "denied");
    assert_eq!(CodeStatus::TimedOut.ledger_status(), "timeout");
    assert_eq!(CodeStatus::Stopped.ledger_status(), "timeout");
    assert_eq!(CodeStatus::Unavailable.ledger_status(), "error");
    assert_eq!(CodeStatus::Failed.ledger_status(), "error");
}
