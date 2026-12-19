//! Explicit retry contract for incomplete runs (#4335): preserve the earlier
//! run's results, keep the configured budget unchanged and never automatically
//! replay side-effectful calls.

use super::retry::{prepare_retry_run, retry_run};
use super::test_support::*;
use crate::types::{
    VibeRun, VibeRunConfig, VibeRunState, VibeState, VibeToolCall, VibeToolResult,
};
use axum::extract::{Extension, Path};
use axum::Json;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use uuid::Uuid;

#[tokio::test]
async fn explicit_retry_preserves_results_keeps_budget_and_does_not_replay_side_effects() {
    let harness = test_harness();
    let user = test_user();
    let side_effects = Arc::new(AtomicUsize::new(0));
    let counter = side_effects.clone();
    harness
        .registry
        .register(
            crate::tool_executor::ToolDescriptor {
                schema: crate::tool_executor::ToolSchema::new(
                    "fixture/side-effect",
                    "Counts side effects",
                ),
                category: crate::tool_executor::ToolCategory::Deployment,
            },
            Arc::new(
                move |_args: serde_json::Value, _state: &dyn crate::types::VibeState| -> crate::tool_executor::ToolFuture {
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
            ),
        )
        .await;

    let mut config = VibeRunConfig::default();
    config.max_tool_calls = 1;
    config.budget_cents = 25;
    config.timeout_seconds = 1;
    config.llm_url = Some("http://127.0.0.1:1/v1/chat/completions".to_string());
    config.project_name = Some("retry-fixture".to_string());
    let mut source = VibeRun::new(
        Uuid::new_v4(),
        Uuid::new_v4(),
        user.user_id,
        "Edit README.md to replace Draft with Ready".to_string(),
        config,
    );
    source.transition(VibeRunState::Running);
    let mut executed = VibeToolCall::new(
        source.run_id,
        "fixture/side-effect".to_string(),
        json!({}),
        false,
    );
    executed.approved = true;
    executed.attempts = 1;
    executed.result = Some(VibeToolResult {
        success: true,
        data: json!({"side_effect": true}),
        error: None,
        latency_ms: 4,
    });
    source.tool_calls.push(executed);
    source
        .skipped_tool_calls
        .push("file/replace".to_string());
    source.transition(VibeRunState::Failed);
    source.error = Some(
        "Tool-call limit (1) reached — skipped requested tool call(s): file/replace".to_string(),
    );
    let source_id = source.run_id;
    harness
        .api
        .runs
        .write()
        .await
        .insert(source_id, source.clone());
    harness
        .state
        .active_runs()
        .write()
        .await
        .insert(source_id, source.clone());
    harness.state.persist_run(&source);

    // Pure retry plan preserves the configured budget and links the child.
    let planned = prepare_retry_run(&source, &user).expect("failed run is retryable");
    assert_eq!(planned.config.max_tool_calls, 1);
    assert_eq!(planned.config.budget_cents, 25);
    assert_eq!(planned.config.retry_of, Some(source_id));
    assert_eq!(planned.intent, source.intent);
    assert!(planned.tool_calls.is_empty());
    assert_eq!(side_effects.load(Ordering::SeqCst), 0);

    // Completed and still-active runs are refused explicitly.
    let mut completed = source.clone();
    completed.state = VibeRunState::Completed;
    assert!(prepare_retry_run(&completed, &user)
        .expect_err("completed run is not retried")
        .contains("already completed"));
    let mut active = source.clone();
    active.state = VibeRunState::Running;
    assert!(prepare_retry_run(&active, &user)
        .expect_err("active run is not retried")
        .contains("still active"));

    // Explicit retry creates a linked child without mutating or replaying source.
    let Json(response) = retry_run(
        Extension(harness.api.clone()),
        Extension(user.clone()),
        Path(source_id),
    )
    .await;
    assert!(response.success);
    assert_eq!(response.previous_run_id, source_id);
    let child_id = response.run_id.expect("retry child run id");
    assert_ne!(child_id, source_id);
    assert_eq!(response.state, "pending");
    assert_eq!(response.max_tool_calls, 1);
    assert_eq!(response.preserved_tool_calls, 1);
    assert_eq!(response.skipped_tool_calls, vec!["file/replace".to_string()]);
    assert!(response.error.is_none());
    assert_eq!(side_effects.load(Ordering::SeqCst), 0);

    let stored_source = harness
        .api
        .runs
        .read()
        .await
        .get(&source_id)
        .cloned()
        .expect("source run preserved");
    assert_eq!(stored_source.state, VibeRunState::Failed);
    assert_eq!(stored_source.tool_calls.len(), 1);
    assert_eq!(
        stored_source.tool_calls[0]
            .result
            .as_ref()
            .map(|result| result.success),
        Some(true)
    );
    assert_eq!(
        stored_source.tool_calls[0]
            .result
            .as_ref()
            .and_then(|result| result.data.get("side_effect")),
        Some(&json!(true))
    );
    assert_eq!(
        stored_source.skipped_tool_calls,
        vec!["file/replace".to_string()]
    );
    assert!(stored_source.error.is_some());

    let child = harness
        .api
        .runs
        .read()
        .await
        .get(&child_id)
        .cloned()
        .expect("retry child persisted in live run map");
    assert_eq!(child.config.retry_of, Some(source_id));
    assert_eq!(child.config.max_tool_calls, 1);
    assert_eq!(child.config.budget_cents, 25);
    assert!(child.tool_calls.is_empty());
    assert_eq!(side_effects.load(Ordering::SeqCst), 0);

    let snapshot = harness
        .state
        .persisted_for(source_id)
        .into_iter()
        .last()
        .expect("earlier durable snapshot preserved");
    assert_eq!(snapshot.state, VibeRunState::Failed);
    assert_eq!(snapshot.tool_calls.len(), 1);

    // A retry request for an unknown/foreign run never leaks another run.
    let mut foreign = source.clone();
    foreign.user_id = Uuid::new_v4();
    assert_eq!(
        prepare_retry_run(&foreign, &user).expect_err("foreign run hidden"),
        "Run not found"
    );
}
