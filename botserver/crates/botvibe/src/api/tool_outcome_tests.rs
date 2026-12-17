//! Stub-handler outcome truthfulness (failed / missing / empty success)
//! for direct REST, MCP and run execution (#4336).

use super::run_to_response;
use super::test_support::*;
use super::mcp::VibeMcpQuery;
use crate::tool_executor::{
    ToolCategory, ToolDescriptor, ToolFuture, ToolHandler, ToolSchema,
};
use crate::types::{
    VibeRun, VibeRunConfig, VibeRunState, VibeState, VibeTelemetryEventType, VibeToolCall, VibeToolResult,
};
use axum::extract::{Extension, Path};
use axum::response::IntoResponse;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

fn fixed_handler(result: VibeToolResult) -> ToolHandler {
    Arc::new(
        move |_args: Value, _state: &dyn crate::types::VibeState| -> ToolFuture {
            let result = result.clone();
            Box::pin(async move { result })
        },
    )
}

async fn register_stub(harness: &TestHarness, name: &str, result: VibeToolResult) {
    harness
        .registry
        .register(
            ToolDescriptor {
                schema: ToolSchema::new(name, format!("Stub {name}")),
                category: ToolCategory::Deployment,
            },
            fixed_handler(result),
        )
        .await;
}

async fn insert_run(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    intent: &str,
    calls: Vec<(&str, Value)>,
) -> Uuid {
    let mut config = VibeRunConfig::default();
    config.max_tool_calls = 10;
    let mut run = VibeRun::new(
        Uuid::new_v4(),
        Uuid::new_v4(),
        user.user_id,
        intent.to_string(),
        config,
    );
    for (name, arguments) in calls {
        let mut call = VibeToolCall::new(run.run_id, name.to_string(), arguments, false);
        call.approved = true;
        run.tool_calls.push(call);
    }
    let run_id = run.run_id;
    harness.api.runs.write().await.insert(run_id, run.clone());
    harness
        .state
        .active_runs()
        .write()
        .await
        .insert(run_id, run);
    run_id
}

async fn execute_run(harness: &TestHarness, run_id: Uuid) -> (axum::http::StatusCode, Value) {
    let response = super::tool_capabilities::execute_run(
        Extension(harness.api.clone()),
        Path(run_id),
    )
    .await
    .into_response();
    read_json(response).await
}

fn latest_persisted(harness: &TestHarness, run_id: Uuid) -> VibeRun {
    harness
        .state
        .persisted_for(run_id)
        .into_iter()
        .last()
        .expect("run snapshot persisted through VibeState::persist_run")
}

#[tokio::test]
async fn stub_outcomes_keep_empty_success_distinct_from_missing_and_failed_results() {
    let harness = test_harness();
    let user = test_user();
    register_stub(
        &harness,
        "fixture/fail",
        VibeToolResult {
            success: false,
            data: json!({"partial": true}),
            error: Some("simulated handler failure".to_string()),
            latency_ms: 0,
        },
    )
    .await;
    register_stub(
        &harness,
        "fixture/empty",
        VibeToolResult {
            success: true,
            data: Value::Null,
            error: None,
            latency_ms: 0,
        },
    )
    .await;
    register_stub(
        &harness,
        "fixture/missing",
        VibeToolResult {
            success: true,
            data: json!({"unrecorded": true}),
            error: None,
            latency_ms: 0,
        },
    )
    .await;
    harness.executor.simulate_missing_result("fixture/missing").await;

    // Immediate direct REST responses.
    let (status, failed) = direct_tool_call(&harness, &user, "fixture/fail", json!({})).await;
    assert_eq!(status, axum::http::StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(failed["success"], false);
    assert_eq!(failed["failure_kind"], "handler_failed");
    assert_eq!(failed["tool"], "fixture/fail");
    assert_eq!(failed["result"]["partial"], true);
    assert_eq!(failed["error"], "simulated handler failure");
    assert!(failed["latency_ms"].is_u64());

    let (status, missing) = direct_tool_call(&harness, &user, "fixture/missing", json!({})).await;
    assert_eq!(status, axum::http::StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing["success"], false);
    assert_eq!(missing["failure_kind"], "missing_result");
    assert_eq!(missing["result"], Value::Null);
    assert!(missing["error"]
        .as_str()
        .is_some_and(|text| text.contains("without recording a result")));

    let (status, empty) = direct_tool_call(&harness, &user, "fixture/empty", json!({})).await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(empty["success"], true);
    assert_eq!(empty["result"], Value::Null);
    assert!(empty.get("error").is_none());
    assert!(empty["latency_ms"].is_u64());

    // Immediate MCP tool-envelope responses.
    let (_, failed_mcp) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("mcp-fail"),
            "tools/call",
            json!({"name": "fixture__fail", "arguments": {}}),
        ),
    )
    .await;
    let failed_mcp = failed_mcp.expect("failed MCP response");
    assert_eq!(failed_mcp["result"]["isError"], true);
    assert_eq!(failed_mcp["result"]["structuredContent"]["failure_kind"], "handler_failed");
    assert_eq!(failed_mcp["result"]["structuredContent"]["result"]["partial"], true);
    assert_eq!(failed_mcp["result"]["_meta"]["vibe/toolName"], "fixture/fail");

    let (_, missing_mcp) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("mcp-missing"),
            "tools/call",
            json!({"name": "fixture__missing", "arguments": {}}),
        ),
    )
    .await;
    let missing_mcp = missing_mcp.expect("missing MCP response");
    assert_eq!(missing_mcp["result"]["isError"], true);
    assert_eq!(missing_mcp["result"]["structuredContent"]["failure_kind"], "missing_result");
    assert!(missing_mcp["result"]["structuredContent"].get("result").is_none());
    assert!(missing_mcp["result"]["content"][0]["text"]
        .as_str()
        .is_some_and(|text| text.contains("without recording a result")));

    let (_, empty_mcp) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("mcp-empty"),
            "tools/call",
            json!({"name": "fixture__empty", "arguments": {}}),
        ),
    )
    .await;
    let empty_mcp = empty_mcp.expect("empty MCP response");
    assert_eq!(empty_mcp["result"]["isError"], false);
    assert_eq!(empty_mcp["result"]["content"][0]["text"], "null");
    assert_eq!(empty_mcp["result"]["structuredContent"]["value"], Value::Null);
    assert_eq!(empty_mcp["result"]["_meta"]["vibe/toolName"], "fixture/empty");

    // Run execution persists and telemetries each outcome distinctly.
    let failed_run = insert_run(&harness, &user, "Run failing stub", vec![("fixture/fail", json!({}))]).await;
    let (_, response) = execute_run(&harness, failed_run).await;
    assert_eq!(response["success"], false);
    assert_eq!(response["failure_kind"], "handler_failed");
    assert_eq!(response["result"]["partial"], true);
    let persisted = latest_persisted(&harness, failed_run);
    assert_eq!(persisted.state, VibeRunState::Failed);
    assert_eq!(persisted.tool_calls.len(), 1);
    assert_eq!(
        persisted.tool_calls[0].result.as_ref().map(|result| result.success),
        Some(false)
    );
    let stored = harness
        .api
        .runs_store
        .get_run(failed_run)
        .expect("failed stub outcome persisted through VibeRunStore::save_run");
    assert_eq!(stored.state, VibeRunState::Failed);
    assert_eq!(
        stored.tool_calls[0].result.as_ref().and_then(|result| result.error.as_deref()),
        Some("simulated handler failure")
    );
    let events = harness.telemetry.get_events_for_run(failed_run, 100).await;
    let event = find_run_tool(&events, "fixture/fail").expect("failed telemetry");
    assert_eq!(event.event_type, VibeTelemetryEventType::ToolCallFailed);
    assert!(!event.success);
    assert_eq!(event.metadata.get("failure_kind").map(String::as_str), Some("handler_failed"));
    assert_eq!(event.error.as_deref(), Some("simulated handler failure"));
    let terminal = run_to_response(&persisted);
    assert_eq!(terminal.state, "failed");
    assert_eq!(terminal.failed_tool_call_count, 1);
    assert_eq!(terminal.last_tool_success, Some(false));
    assert_eq!(terminal.last_tool_error.as_deref(), Some("simulated handler failure"));

    let missing_run = insert_run(&harness, &user, "Run missing-result stub", vec![("fixture/missing", json!({}))]).await;
    let (_, response) = execute_run(&harness, missing_run).await;
    assert_eq!(response["success"], false);
    assert_eq!(response["failure_kind"], "missing_result");
    assert!(response["error"]
        .as_str()
        .is_some_and(|text| text.contains("without recording a result")));
    let persisted = latest_persisted(&harness, missing_run);
    assert_eq!(persisted.state, VibeRunState::Failed);
    assert!(persisted.tool_calls[0].result.is_none());
    let stored = harness
        .api
        .runs_store
        .get_run(missing_run)
        .expect("missing-result outcome persisted through VibeRunStore::save_run");
    assert_eq!(stored.state, VibeRunState::Failed);
    assert!(stored.tool_calls[0].result.is_none());
    let events = harness.telemetry.get_events_for_run(missing_run, 100).await;
    let event = find_run_tool(&events, "fixture/missing").expect("missing telemetry");
    assert_eq!(event.event_type, VibeTelemetryEventType::ToolCallFailed);
    assert_eq!(event.metadata.get("failure_kind").map(String::as_str), Some("missing_result"));
    let terminal = run_to_response(&persisted);
    assert_eq!(terminal.state, "failed");
    assert_eq!(terminal.failed_tool_call_count, 1);
    assert_eq!(terminal.last_tool_success, None);
    assert!(terminal
        .last_tool_error
        .as_deref()
        .is_some_and(|text| text.contains("without recording a result")));

    let empty_run = insert_run(&harness, &user, "Run empty-success stub", vec![("fixture/empty", json!({}))]).await;
    let (_, response) = execute_run(&harness, empty_run).await;
    assert_eq!(response["success"], true);
    assert!(response.get("result").is_some());
    assert_eq!(response["result"], Value::Null);
    let persisted = latest_persisted(&harness, empty_run);
    assert_eq!(persisted.state, VibeRunState::Completed);
    assert_eq!(
        persisted.tool_calls[0].result.as_ref().map(|result| result.success),
        Some(true)
    );
    let stored = harness
        .api
        .runs_store
        .get_run(empty_run)
        .expect("empty-success outcome persisted through VibeRunStore::save_run");
    assert_eq!(stored.state, VibeRunState::Completed);
    assert_eq!(
        stored.tool_calls[0].result.as_ref().map(|result| result.success),
        Some(true)
    );
    assert_eq!(
        stored.tool_calls[0].result.as_ref().map(|result| result.data.clone()),
        Some(Value::Null)
    );
    let events = harness.telemetry.get_events_for_run(empty_run, 100).await;
    let event = find_run_tool(&events, "fixture/empty").expect("empty telemetry");
    assert_eq!(event.event_type, VibeTelemetryEventType::ToolCallCompleted);
    assert!(event.success);
    let terminal = run_to_response(&persisted);
    assert_eq!(terminal.state, "completed");
    assert_eq!(terminal.failed_tool_call_count, 0);
    assert_eq!(terminal.last_tool_success, Some(true));
    assert_eq!(terminal.last_result_summary.as_deref(), Some("no data returned"));
}
