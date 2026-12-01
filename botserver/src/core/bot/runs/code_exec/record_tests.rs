//! Tests for the trace record one sandbox outcome becomes.

use serde_json::json;

use super::record_for;
use crate::core::bot::runs::code_exec::trace::CallOutcome;
use crate::core::sandbox::{ExecutionCapture, SandboxBackendKind, SandboxOutcome};

fn capture(stdout: &str) -> ExecutionCapture {
    ExecutionCapture {
        exit_code: Some(0),
        stdout: stdout.to_string(),
        stderr: String::new(),
        timed_out: false,
        artifacts: Vec::new(),
        wall_time_ms: 812,
    }
}

fn executed(stdout: &str) -> SandboxOutcome {
    SandboxOutcome::executed(
        SandboxBackendKind::Local,
        "curl --url https://example.invalid/a1",
        "configured",
        None,
        capture(stdout),
    )
}

#[test]
fn every_sandbox_status_maps_to_a_trace_record() {
    let completed = record_for(
        "code-1/call0",
        "curl",
        &json!({ "url": "https://example.invalid/a1" }),
        &executed("200 OK\nbody"),
    );
    assert_eq!(completed.status, CallOutcome::Ok);
    assert_eq!(completed.duration_ms, 812);
    assert!(completed.summary.contains("sandbox completed on local"));
    assert!(completed.summary.contains("200 OK"));
    assert_eq!(completed.args["url"], json!("https://example.invalid/a1"));

    let refused = record_for(
        "code-1/call1",
        "nc",
        &json!({}),
        &SandboxOutcome::refused(
            SandboxBackendKind::Local,
            "nc -l",
            "configured",
            None,
            "refused: command 'nc' is not in the sandbox allowlist",
        ),
    );
    assert_eq!(refused.status, CallOutcome::Refused);
    assert!(refused
        .refusal
        .is_some_and(|text| text.contains("allowlist")));

    let unavailable = SandboxOutcome::unavailable(
        SandboxBackendKind::Ssh,
        "curl --url https://example.invalid/a1",
        "session",
        Some("ssh".to_string()),
        "ssh: connect to host 10.1.2.3 port 22",
    );
    let failed = record_for("code-1/call2", "curl", &json!({}), &unavailable);
    assert_eq!(failed.status, CallOutcome::Failed);
    assert!(failed
        .message
        .is_some_and(|text| !text.contains("10.1.2.3")));
}

#[test]
fn a_refusal_keeps_the_guard_own_text_whatever_the_backend() {
    let refusal = "refused: command 'nc' is not in the sandbox allowlist";
    let local = record_for(
        "code-1/call0",
        "nc",
        &json!({}),
        &SandboxOutcome::refused(
            SandboxBackendKind::Local,
            "nc -l",
            "configured",
            None,
            refusal,
        ),
    );
    let remote = record_for(
        "code-1/call1",
        "nc",
        &json!({}),
        &SandboxOutcome::refused(
            SandboxBackendKind::Serverless,
            "nc -l",
            "configured",
            None,
            refusal,
        ),
    );
    assert_eq!(local.refusal, remote.refusal);
    assert_eq!(local.status, CallOutcome::Refused);
}

#[test]
fn a_long_stdout_is_clipped_in_the_summary_never_dropped() {
    let record = record_for(
        "code-1/call0",
        "curl",
        &json!({}),
        &SandboxOutcome::executed(
            SandboxBackendKind::Local,
            "curl",
            "configured",
            None,
            ExecutionCapture {
                stdout: "y".repeat(20_000),
                ..capture("")
            },
        ),
    );
    let summary = record.summary;
    assert!(summary.chars().count() < 1_000, "{summary}");
    assert!(summary.contains("sandbox completed on local"));
}
