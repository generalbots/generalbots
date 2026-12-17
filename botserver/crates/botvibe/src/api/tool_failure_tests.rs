//! Deterministic behavioral coverage for #4336: handler success truthfulness
//! across direct REST, run execution, MCP, persisted history and telemetry.

use super::test_support::*;
use super::mcp::{register_test_project, VibeMcpQuery};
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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use uuid::Uuid;

async fn register_side_effect(harness: &TestHarness, counter: Arc<AtomicUsize>) {
    let handler: ToolHandler = Arc::new(
        move |_args: Value, _state: &dyn crate::types::VibeState| -> ToolFuture {
            let counter = counter.clone();
            Box::pin(async move {
                counter.fetch_add(1, Ordering::SeqCst);
                VibeToolResult {
                    success: true,
                    data: json!({"side_effect": true}),
                    error: None,
                    latency_ms: 0,
                }
            })
        },
    );
    harness
        .registry
        .register(
            ToolDescriptor {
                schema: ToolSchema::new("fixture/side-effect", "Counts side effects"),
                category: ToolCategory::Deployment,
            },
            handler,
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
async fn existing_file_succeeds_and_missing_file_stops_dependent_work_across_surfaces() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "failure-fixture";
    workspace.seed_file(project, "control\n");
    let harness = test_harness();
    let user = test_user();
    register_test_project(project);
    let side_effects = Arc::new(AtomicUsize::new(0));
    register_side_effect(&harness, side_effects.clone()).await;

    // Direct REST: existing vs missing with the same valid project.
    let (status, existing) = direct_tool_call(
        &harness,
        &user,
        "file/read",
        json!({"project": project, "path": "README.md"}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(existing["success"], true);
    assert_eq!(existing["result"]["content"], "control\n");
    let (status, missing) = direct_tool_call(
        &harness,
        &user,
        "file/read",
        json!({"project": project, "path": "missing.txt"}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing["success"], false);
    assert_eq!(missing["failure_kind"], "handler_failed");
    assert_eq!(missing["tool"], "file/read");
    assert!(missing["error"].as_str().is_some_and(|text| !text.is_empty()));
    assert!(missing["latency_ms"].is_u64());
    assert_eq!(missing["result"], Value::Null);

    // MCP: only the existing file yields a successful read.
    let (_, existing_mcp) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("rest-existing"),
            "tools/call",
            json!({"name": "file__read", "arguments": {"project": project, "path": "README.md"}}),
        ),
    )
    .await;
    let existing_mcp = existing_mcp.expect("existing MCP response");
    assert_eq!(existing_mcp["result"]["isError"], false);
    assert_eq!(existing_mcp["result"]["structuredContent"]["content"], "control\n");
    let (_, missing_mcp) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("rest-missing"),
            "tools/call",
            json!({"name": "file__read", "arguments": {"project": project, "path": "missing.txt"}}),
        ),
    )
    .await;
    let missing_mcp = missing_mcp.expect("missing MCP response");
    assert_eq!(missing_mcp["result"]["isError"], true);
    assert_eq!(missing_mcp["result"]["structuredContent"]["failure_kind"], "handler_failed");
    assert!(missing_mcp.get("error").is_none());

    // Run execution: existing read lets the dependent call proceed.
    let existing_run = insert_run(
        &harness,
        &user,
        "Read README.md",
        vec![
            (
                "file/read",
                json!({"project": project, "path": "README.md"}),
            ),
            ("fixture/side-effect", json!({})),
        ],
    )
    .await;
    let (status, response) = execute_run(&harness, existing_run).await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(response["success"], true);
    assert_eq!(side_effects.load(Ordering::SeqCst), 1);
    let run = harness
        .api
        .runs
        .read()
        .await
        .get(&existing_run)
        .cloned()
        .expect("completed run retained");
    assert_eq!(run.state, VibeRunState::Completed);
    assert!(run.tool_calls.iter().all(|call| call.handler_succeeded()));
    let persisted = latest_persisted(&harness, existing_run);
    assert_eq!(persisted.state, VibeRunState::Completed);
    assert_eq!(persisted.tool_calls.len(), 2);
    let stored = harness
        .api
        .runs_store
        .get_run(existing_run)
        .expect("completed run persisted through VibeRunStore::save_run");
    assert_eq!(stored.state, VibeRunState::Completed);
    assert_eq!(stored.tool_calls.len(), 2);
    assert!(stored.tool_calls.iter().all(|call| call.handler_succeeded()));
    let existing_events = harness
        .telemetry
        .get_events_for_run(existing_run, 100)
        .await;
    assert!(existing_events.iter().any(|event| {
        event.event_type == VibeTelemetryEventType::ToolCallCompleted
            && event.tool_name.as_deref() == Some("fixture/side-effect")
            && event.success
    }));

    // Run execution: missing read fails and the dependent call never runs.
    let missing_run = insert_run(
        &harness,
        &user,
        "Read missing.txt",
        vec![
            (
                "file/read",
                json!({"project": project, "path": "missing.txt"}),
            ),
            ("fixture/side-effect", json!({})),
        ],
    )
    .await;
    let (status, response) = execute_run(&harness, missing_run).await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(response["success"], false);
    assert_eq!(response["failure_kind"], "handler_failed");
    assert_eq!(response["tool"], "file/read");
    assert!(response["error"]
        .as_str()
        .is_some_and(|text| text.contains("file/read")));
    assert_eq!(side_effects.load(Ordering::SeqCst), 1);
    let run = harness
        .api
        .runs
        .read()
        .await
        .get(&missing_run)
        .cloned()
        .expect("failed run retained");
    assert_eq!(run.state, VibeRunState::Failed);
    assert_eq!(run.tool_calls.len(), 2);
    assert!(run.tool_calls[0]
        .result
        .as_ref()
        .is_some_and(|result| !result.success));
    assert!(run.tool_calls[1].skipped);
    assert_eq!(run.tool_calls[1].attempts, 0);
    let persisted = latest_persisted(&harness, missing_run);
    assert_eq!(persisted.state, VibeRunState::Failed);
    assert!(persisted.tool_calls[1].skipped);
    assert_eq!(persisted.tool_calls[1].attempts, 0);
    let stored = harness
        .api
        .runs_store
        .get_run(missing_run)
        .expect("failed run persisted through VibeRunStore::save_run");
    assert_eq!(stored.state, VibeRunState::Failed);
    assert!(stored.tool_calls[0]
        .result
        .as_ref()
        .is_some_and(|result| !result.success));
    assert!(stored.tool_calls[1].skipped);
    assert_eq!(stored.tool_calls[1].attempts, 0);
    let missing_events = harness
        .telemetry
        .get_events_for_run(missing_run, 100)
        .await;
    let read_event = find_run_tool(&missing_events, "file/read").expect("failed read event");
    assert_eq!(read_event.event_type, VibeTelemetryEventType::ToolCallFailed);
    assert!(!read_event.success);
    assert_eq!(
        read_event.metadata.get("failure_kind").map(String::as_str),
        Some("handler_failed")
    );
    assert!(find_run_tool(&missing_events, "fixture/side-effect").is_none());
}

