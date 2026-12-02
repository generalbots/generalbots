//! Tests for the code-execution step itself.

use async_trait::async_trait;
use serde_json::json;

use super::*;

fn tool_call(tool: &str, args: serde_json::Value) -> ToolCall {
    ToolCall {
        tool: tool.to_string(),
        args,
        timeout_ms: None,
    }
}

fn step() -> CodeStep {
    CodeStep::fresh(
        "11111111-1111-1111-1111-111111111111",
        "run-1",
        uuid::Uuid::new_v4(),
        Some(uuid::Uuid::new_v4()),
        None,
    )
}

/// A gate with no grant for `inventory.update` and one for everything else.
struct Gate;

#[async_trait]
impl crate::core::bot::runs::code_exec::consent::GrantGate for Gate {
    async fn decide(
        &self,
        request: &crate::core::bot::runs::code_exec::consent::CallRequest<'_>,
    ) -> GrantDecision {
        if request.tool == "inventory.update" {
            return GrantDecision::Denied {
                reason: "refused: no stored grant for 'update' on 'inventory'".to_string(),
            };
        }
        GrantDecision::Allowed
    }
}

#[test]
fn the_tool_name_is_the_one_the_model_calls() {
    assert_eq!(TOOL, "code_exec");
}

#[tokio::test]
async fn a_call_the_session_has_no_grant_for_never_reaches_a_backend() {
    let gate = Gate;
    let item = json!({ "sku": "A1" });
    let step = step();
    let context = LoopContext {
        selection: &SandboxSelection::new(),
        gate: &gate,
        var: "item",
        step: &step,
        index: 0,
        remaining_ms: None,
    };
    let denied = admit(
        &context,
        &tool_call("inventory.update", json!({ "sku": "${item.sku}" })),
        &item,
    )
    .await
    .expect_err("a call without a grant is refused before dispatch");
    assert_eq!(denied.status, CallOutcome::Refused);
    assert_eq!(denied.call_id, format!("{}/call0", step.step_id));
    assert!(
        denied
            .refusal
            .is_some_and(|text| text.contains("no stored grant"))
    );
    assert_eq!(denied.duration_ms, 0);

    let allowed = admit(
        &context,
        &tool_call("curl", json!({ "url": "https://example.invalid" })),
        &item,
    )
    .await
    .expect("a granted call is admitted");
    assert_eq!(allowed.command.program, "curl");
    assert_eq!(allowed.call_id, format!("{}/call0", step.step_id));
    assert_eq!(allowed.args["url"], json!("https://example.invalid"));
}

#[tokio::test]
async fn a_call_with_no_argument_is_refused_before_dispatch() {
    let gate = Gate;
    let step = step();
    let context = LoopContext {
        selection: &SandboxSelection::new(),
        gate: &gate,
        var: "item",
        step: &step,
        index: 2,
        remaining_ms: None,
    };
    let refused = admit(&context, &tool_call("curl", json!({})), &json!({}))
        .await
        .expect_err("a call with no argument is refused before dispatch");
    assert_eq!(refused.call_id, format!("{}/call2", step.step_id));
    assert!(
        refused
            .refusal
            .is_some_and(|text| text.contains("refused:"))
    );
}

#[test]
fn the_overall_status_follows_the_calls() {
    let ok = |id: &str| CallRecord {
        call_id: id.to_string(),
        tool: "curl".to_string(),
        args: json!({}),
        status: CallOutcome::Ok,
        summary: String::new(),
        refusal: None,
        message: None,
        duration_ms: 1,
    };
    let refused = |id: &str| CallRecord {
        call_id: id.to_string(),
        tool: "curl".to_string(),
        args: json!({}),
        status: CallOutcome::Refused,
        summary: String::new(),
        refusal: Some("no grant".to_string()),
        message: None,
        duration_ms: 0,
    };
    let failed = |id: &str| CallRecord {
        call_id: id.to_string(),
        tool: "curl".to_string(),
        args: json!({}),
        status: CallOutcome::Failed,
        summary: String::new(),
        refusal: None,
        message: None,
        duration_ms: 1,
    };
    assert_eq!(overall(&[]).0, CodeStatus::Completed);
    assert_eq!(overall(&[ok("a")]).0, CodeStatus::Completed);
    assert_eq!(overall(&[refused("a")]).0, CodeStatus::Refused);
    assert_eq!(overall(&[ok("a"), refused("b")]).0, CodeStatus::Failed);
    assert_eq!(overall(&[ok("a"), failed("b")]).0, CodeStatus::Failed);
    let (status, refusal, message) = overall(&[refused("a")]);
    assert_eq!(status, CodeStatus::Refused);
    assert!(refusal.is_some_and(|text| text.contains("no grant")));
    assert!(message.is_none());
}

#[test]
fn the_final_summary_reports_the_calls_and_the_stop_reason() {
    let program = program::parse(&json!({
        "language": "gbcode/1",
        "items": [{ "sku": "A1" }, { "sku": "B2" }],
        "calls": [{ "tool": "curl", "args": { "url": "https://example.invalid/${item.sku}" } }]
    }))
    .expect("a valid program parses");
    let budget = CodeBudget::start(RunCaps {
        max_tokens: 0,
        max_seconds: 1,
    });
    let no_stop: Option<String> = None;
    let records = vec![record::record_for(
        "code-1/call0",
        "curl",
        &json!({}),
        &executed("200 OK"),
    )];
    let summary = final_summary(
        &program,
        CodeStatus::Completed,
        &records,
        &budget,
        Duration::from_millis(1_200),
        &no_stop,
    );
    assert!(summary.starts_with("completed over 2 items"), "{summary}");
    assert!(
        summary.contains("1 calls, 1 ok, 0 refused, 0 failed in 1s"),
        "{summary}"
    );

    let stopped = final_summary(
        &program,
        CodeStatus::Stopped,
        &records,
        &budget,
        Duration::from_millis(1_200),
        &Some("Run stopped — time cap reached (1s; cap 1s).".to_string()),
    );
    assert!(
        stopped.contains("Run stopped — time cap reached (1s; cap 1s)."),
        "{stopped}"
    );
}

/// One executed sandbox outcome, for the summary arithmetic.
fn executed(stdout: &str) -> crate::core::sandbox::SandboxOutcome {
    use crate::core::sandbox::{ExecutionCapture, SandboxBackendKind, SandboxOutcome};
    SandboxOutcome::executed(
        SandboxBackendKind::Local,
        "curl --url https://example.invalid/a1",
        "configured",
        None,
        ExecutionCapture {
            exit_code: Some(0),
            stdout: stdout.to_string(),
            stderr: String::new(),
            timed_out: false,
            artifacts: Vec::new(),
            wall_time_ms: 812,
        },
    )
}
