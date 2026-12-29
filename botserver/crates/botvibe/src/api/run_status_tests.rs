//! Server contracts for #4342/#4344: a just-created run must be readable by
//! its id and its event stream, events must stay scoped to that run, foreign
//! callers still receive 404, and Chat/session bot binding must win over the
//! tenant fallback so run status and consent share one scope.

use super::preferred_run_bot_id;
use super::run_metrics::get_run;
use super::test_support::*;
use crate::telemetry::ToolCallRecord;
use crate::types::{VibeRun, VibeRunConfig, VibeRunState, VibeUseCase};
use axum::extract::{Extension, Path};
use axum::http::{HeaderMap, StatusCode};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

async fn register_created_run(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    intent: &str,
) -> VibeRun {
    let mut run = VibeRun::new(
        Uuid::new_v4(),
        Uuid::new_v4(),
        user.user_id,
        intent.to_string(),
        VibeRunConfig::default(),
    );
    run.transition(VibeRunState::Running);
    harness
        .api
        .runs_store
        .save_run(&run)
        .expect("new run persists before response");
    harness.api.runs.write().await.insert(run.run_id, run.clone());
    harness
        .state
        .runs
        .write()
        .await
        .insert(run.run_id, run.clone());
    harness.telemetry.record_run_start(&run).await;
    run
}

fn record_tool(run_id: Uuid, tool_name: &str) -> ToolCallRecord {
    ToolCallRecord {
        run_id,
        use_case: VibeUseCase::SoftwareDevelopment,
        tool_name: tool_name.to_string(),
        latency_ms: 1,
        tokens: None,
        cost: 0.0,
        success: true,
        error: None,
        metadata: Default::default(),
    }
}

async fn read_run(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    run_id: Uuid,
) -> (StatusCode, serde_json::Value) {
    let response = get_run(
        Extension(harness.api.clone()),
        Extension(user.clone()),
        HeaderMap::new(),
        Path(run_id),
    )
    .await;
    read_json(response).await
}

async fn read_events(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    run_id: Uuid,
) -> (StatusCode, serde_json::Value) {
    let response = super::run::get_run_events(
        Extension(harness.api.clone()),
        Extension(user.clone()),
        HeaderMap::new(),
        Path(run_id),
    )
    .await;
    read_json(response).await
}

#[tokio::test]
async fn newly_created_run_is_readable_by_id_and_events_immediately() {
    let harness = test_harness();
    let user = test_user();
    let run = register_created_run(&harness, &user, "inspect project").await;

    let (status, body) = read_run(&harness, &user, run.run_id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["run_id"].as_str(), Some(run.run_id.to_string().as_str()));
    assert_eq!(body["state"], "running");

    let (status, events) = read_events(&harness, &user, run.run_id).await;
    assert_eq!(status, StatusCode::OK);
    let events = events.as_array().expect("event array");
    assert_eq!(events.len(), 1, "run_started is visible immediately");
    assert_eq!(events[0]["run_id"].as_str(), Some(run.run_id.to_string().as_str()));
}

#[tokio::test]
async fn events_and_totals_never_bleed_across_runs() {
    let harness = test_harness();
    let user = test_user();
    let first = register_created_run(&harness, &user, "first run").await;
    let second = register_created_run(&harness, &user, "second run").await;
    harness
        .telemetry
        .record_tool_call(record_tool(first.run_id, "file/read"))
        .await;
    harness
        .telemetry
        .record_tool_call(record_tool(second.run_id, "file/write"))
        .await;
    harness
        .telemetry
        .record_tool_call(record_tool(first.run_id, "file/list"))
        .await;

    let (status, first_events) = read_events(&harness, &user, first.run_id).await;
    assert_eq!(status, StatusCode::OK);
    let first_events = first_events.as_array().expect("array");
    let first_id = first.run_id.to_string();
    assert!(first_events
        .iter()
        .all(|event| event["run_id"].as_str() == Some(first_id.as_str())));
    assert!(!first_events
        .iter()
        .any(|event| event["tool_name"] == "file/write"));

    let (_, first_run) = read_run(&harness, &user, first.run_id).await;
    assert_eq!(first_run["tool_call_count"], 2);
    assert_eq!(first_run["last_tool_name"], "file/list");

    let (_, second_events) = read_events(&harness, &user, second.run_id).await;
    let second_events = second_events.as_array().expect("array");
    assert_eq!(
        second_events
            .iter()
            .filter(|event| event["event_type"] == "tool_call_completed")
            .count(),
        1
    );
    assert!(second_events
        .iter()
        .any(|event| event["tool_name"] == "file/write"));
}

#[tokio::test]
async fn foreign_caller_and_unknown_id_stay_404() {
    let harness = test_harness();
    let owner = test_user();
    let other = AuthenticatedUser::new(Uuid::new_v4(), "other@example.com".to_string());
    let run = register_created_run(&harness, &owner, "private run").await;

    let (status, body) = read_run(&harness, &other, run.run_id).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "Run not found");
    let (status, _) = read_events(&harness, &other, run.run_id).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let unknown = Uuid::new_v4();
    let (status, _) = read_run(&harness, &owner, unknown).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = read_events(&harness, &owner, unknown).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn persisted_run_stays_readable_when_memory_map_is_empty() {
    let harness = test_harness();
    let user = test_user();
    let run = register_created_run(&harness, &user, "persisted run").await;
    harness.api.runs.write().await.remove(&run.run_id);
    harness
        .state
        .runs
        .write()
        .await
        .remove(&run.run_id);

    let (status, body) = read_run(&harness, &user, run.run_id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["run_id"].as_str(), Some(run.run_id.to_string().as_str()));

    let (status, events) = read_events(&harness, &user, run.run_id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(events.as_array().map(|list| list.len()), Some(1));
}

#[test]
fn session_bot_binding_wins_over_effective_fallback() {
    let requested = Uuid::new_v4();
    let session = Uuid::new_v4();
    assert_eq!(preferred_run_bot_id(Some(requested), Some(session)), Some(requested));
    assert_eq!(preferred_run_bot_id(None, Some(session)), Some(session));
    assert_eq!(preferred_run_bot_id(Some(Uuid::nil()), Some(session)), Some(session));
    assert_eq!(preferred_run_bot_id(None, Some(Uuid::nil())), None);
    assert_eq!(preferred_run_bot_id(None, None), None);
}

#[tokio::test]
async fn cancel_checks_owner_and_selected_project_before_mutating_live_state() {
    let harness = test_harness();
    let owner = test_user();
    let mut run = register_created_run(&harness, &owner, "Stop fixture").await;
    run.config.project_id = Some("selected".into());
    harness.state.runs.write().await.insert(run.run_id, run.clone());
    harness.api.runs.write().await.insert(run.run_id, run.clone());
    let cancel = |user, project: &str| {
        super::run_metrics::cancel_run(
            Extension(harness.api.clone()),
            Extension(user),
            HeaderMap::new(),
            Path(run.run_id),
            axum::Json(super::CancelRunRequest {
                project_id: Some(project.to_owned()),
                reason: None,
            }),
        )
    };
    assert_eq!(cancel(test_user(), "selected").await.status(), StatusCode::NOT_FOUND);
    assert_eq!(cancel(owner.clone(), "previous").await.status(), StatusCode::NOT_FOUND);
    assert_eq!(harness.state.runs.read().await[&run.run_id].state, VibeRunState::Running);
    let (_, accepted) = read_json(cancel(owner.clone(), "selected").await).await;
    assert_eq!(accepted["success"], true);
    let (_, duplicate) = read_json(cancel(owner.clone(), "selected").await).await;
    assert_eq!(duplicate["success"], false);
    let (_, snapshot) = read_run(&harness, &owner, run.run_id).await;
    assert_eq!(snapshot["state"], "cancelled");
}
