//! Deterministic run matrix for #4335: budget exhaustion, failed reads,
//! failed verification, read-only completion and verified edits persist and
//! report the same truthful outcome across API, events, telemetry and durable
//! snapshots.

use super::*;
use crate::api::test_support::{TestState, TestWorkspace};
use crate::prompt_manager::VibePromptManager;
use crate::telemetry::VibeTelemetry;
use crate::tool_executor::{ToolRegistry, VibeToolExecutor};
use crate::types::{
    VibeRun, VibeRunConfig, VibeRunState, VibeState, VibeTelemetryEventType, VibeUseCase,
};
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

fn scripted_agent(
    state: Arc<TestState>,
    telemetry: Arc<VibeTelemetry>,
    script: Vec<String>,
) -> AgentLoop {
    let state_dyn: Arc<dyn VibeState> = state;
    AgentLoop::new(
        Arc::new(VibePromptManager::new()),
        Arc::new(VibeToolExecutor::new(Arc::new(ToolRegistry::new()))),
        telemetry,
        state_dyn,
    )
    .with_scripted_completions(script)
}

async fn execute_scripted(
    project: &str,
    intent: &str,
    max_tool_calls: u32,
    script: Vec<String>,
) -> (VibeRun, Arc<TestState>, Arc<VibeTelemetry>) {
    let state = Arc::new(TestState::new());
    let telemetry = Arc::new(VibeTelemetry::new());
    let agent = scripted_agent(state.clone(), telemetry.clone(), script);
    let mut config = VibeRunConfig::default();
    config.use_case = VibeUseCase::SoftwareDevelopment;
    config.max_tool_calls = max_tool_calls;
    config.project_name = Some(project.to_string());
    config.llm_url = Some("https://fixture.invalid/v1/chat/completions".to_string());
    let mut run = VibeRun::new(
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        intent.to_string(),
        config,
    );
    agent.execute_run(&mut run).await;
    (run, state, telemetry)
}

fn latest_persisted(state: &TestState, run_id: Uuid) -> VibeRun {
    state
        .persisted_for(run_id)
        .into_iter()
        .last()
        .expect("durable run snapshot recorded")
}

fn event_steps(state: &TestState) -> Vec<String> {
    state
        .events_snapshot()
        .into_iter()
        .map(|event| event.step)
        .collect()
}

#[tokio::test]
async fn cap_exhaustion_records_only_read_and_reports_skipped_replacement() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "budget-cap";
    workspace.seed_file(project, "Draft\n");
    let script = vec![json!({
        "tool_calls": [
            {"tool_name": "file/read", "arguments": {"path": "README.md"}},
            {"tool_name": "file/replace", "arguments": {"path": "README.md", "old": "Draft", "new": "Ready"}}
        ]
    })
    .to_string()];
    let (run, state, telemetry) = execute_scripted(
        project,
        "Edit README.md to replace Draft with Ready",
        1,
        script,
    )
    .await;

    assert_eq!(run.state, VibeRunState::Failed);
    assert_eq!(run.tool_calls.len(), 1, "exactly one read appears in history");
    assert_eq!(run.tool_calls[0].tool_name, "file/read");
    assert!(run.tool_calls[0].handler_succeeded());
    assert_eq!(run.skipped_tool_calls, vec!["file/replace".to_string()]);
    let error = run.error.as_deref().expect("failure diagnostic");
    assert!(error.contains("Tool-call limit (1)"), "{error}");
    assert!(error.contains("file/replace"), "{error}");
    assert!(error.contains("requested edit was not applied"), "{error}");
    assert!(run.final_response.is_none());
    assert_eq!(
        crate::harness::read_rel_file(project, "README.md", 1024).expect("fixture bytes"),
        b"Draft\n"
    );
    let steps = event_steps(&state);
    assert!(steps.iter().any(|step| step == "failed"));
    assert!(!steps.iter().any(|step| step == "completed"));
    let events = telemetry.get_events_for_run(run.run_id, 200).await;
    assert!(!events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunCompleted));
    let failed = events
        .iter()
        .find(|event| event.event_type == VibeTelemetryEventType::RunFailed)
        .expect("run failed telemetry");
    assert!(!failed.success);
    assert!(failed
        .error
        .as_deref()
        .is_some_and(|message| message.contains("file/replace")));
    let skipped = events
        .iter()
        .find(|event| {
            event.event_type == VibeTelemetryEventType::ToolCallSkipped
                && event.tool_name.as_deref() == Some("file/replace")
        })
        .expect("skipped tool telemetry");
    assert_eq!(
        skipped.metadata.get("reason").map(String::as_str),
        Some("tool_call_limit")
    );
    assert!(!events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::ToolCallFailed));
    let persisted = latest_persisted(&state, run.run_id);
    assert_eq!(persisted.state, VibeRunState::Failed);
    assert_eq!(persisted.tool_calls.len(), 1);
    assert_eq!(persisted.skipped_tool_calls, vec!["file/replace".to_string()]);
    assert!(persisted.error.as_deref().is_some_and(|message| message.contains("file/replace")));
    let terminal = crate::api::run_to_response(&run);
    assert_eq!(terminal.state, "failed");
    assert_eq!(terminal.tool_call_count, 1);
    assert_eq!(terminal.skipped_tool_call_count, 1);
    assert_eq!(terminal.skipped_tool_calls, vec!["file/replace".to_string()]);
    assert!(terminal.error.as_deref().is_some_and(|message| message.contains("file/replace")));
}

#[tokio::test]
async fn failed_read_and_skipped_replacement_fail_without_false_success() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "budget-failed-read";
    workspace.seed_file(project, "Draft\n");
    let script = vec![json!({
        "tool_calls": [
            {"tool_name": "file/read", "arguments": {"path": "missing.txt"}},
            {"tool_name": "file/replace", "arguments": {"path": "README.md", "old": "Draft", "new": "Ready"}}
        ]
    })
    .to_string()];
    let (run, state, telemetry) = execute_scripted(
        project,
        "Edit README.md to replace Draft with Ready",
        1,
        script,
    )
    .await;

    assert_eq!(run.state, VibeRunState::Failed);
    assert_eq!(run.tool_calls.len(), 1);
    assert_eq!(run.tool_calls[0].tool_name, "file/read");
    assert!(!run.tool_calls[0].handler_succeeded());
    assert_eq!(
        run.tool_calls[0].recorded_failure_kind(),
        Some("handler_failed")
    );
    assert_eq!(run.skipped_tool_calls, vec!["file/replace".to_string()]);
    let error = run.error.as_deref().expect("failure diagnostic");
    assert!(error.contains("Tool-call limit (1)"), "{error}");
    assert!(error.contains("file/replace"), "{error}");
    assert!(error.contains("failed or unverified action"), "{error}");
    assert_eq!(
        crate::harness::read_rel_file(project, "README.md", 1024).expect("fixture bytes"),
        b"Draft\n"
    );
    let steps = event_steps(&state);
    assert!(steps.iter().any(|step| step == "failed"));
    assert!(!steps.iter().any(|step| step == "completed"));
    let events = telemetry.get_events_for_run(run.run_id, 200).await;
    assert!(!events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunCompleted));
    assert!(events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunFailed && !event.success));
    assert!(events.iter().any(|event| {
        event.event_type == VibeTelemetryEventType::ToolCallFailed
            && event.tool_name.as_deref() == Some("file/read")
    }));
    assert!(events.iter().any(|event| {
        event.event_type == VibeTelemetryEventType::ToolCallSkipped
            && event.tool_name.as_deref() == Some("file/replace")
    }));
    let persisted = latest_persisted(&state, run.run_id);
    assert_eq!(persisted.state, VibeRunState::Failed);
    assert_eq!(
        persisted.tool_calls[0].recorded_failure_kind(),
        Some("handler_failed")
    );
    let terminal = crate::api::run_to_response(&run);
    assert_eq!(terminal.state, "failed");
    assert_eq!(terminal.failed_tool_call_count, 1);
    assert_eq!(terminal.skipped_tool_call_count, 1);
    assert_eq!(terminal.last_tool_success, Some(false));
    assert!(terminal.last_tool_error.is_some());
}

#[tokio::test]
async fn failed_write_verification_keeps_produced_file_but_fails_run() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "budget-verify";
    workspace.seed_file(project, "Draft\n");
    let script = vec![
        json!({
            "tool_calls": [
                {"tool_name": "file/write", "arguments": {"path": "README.md", "content": "Broken\n"}}
            ]
        })
        .to_string(),
        "FAILED".to_string(),
        "Done.".to_string(),
    ];
    let (run, state, telemetry) = execute_scripted(
        project,
        "Edit README.md to replace Draft with Ready",
        4,
        script,
    )
    .await;

    assert_eq!(run.state, VibeRunState::Failed);
    assert_eq!(run.tool_calls.len(), 1);
    assert_eq!(run.tool_calls[0].tool_name, "file/write");
    assert!(run.tool_calls[0].handler_succeeded());
    assert!(run.skipped_tool_calls.is_empty());
    let error = run.error.as_deref().expect("verification failure diagnostic");
    assert!(error.contains("Verification"), "{error}");
    assert!(error.contains("Produced files remain"), "{error}");
    assert!(run.final_response.is_none());
    assert_eq!(
        crate::harness::read_rel_file(project, "README.md", 1024).expect("produced file retained"),
        b"Broken\n"
    );
    let steps = event_steps(&state);
    assert!(steps.iter().any(|step| step == "failed"));
    assert!(!steps.iter().any(|step| step == "completed"));
    let events = telemetry.get_events_for_run(run.run_id, 200).await;
    assert!(!events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunCompleted));
    assert!(events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunFailed && !event.success));
    assert!(events.iter().any(|event| {
        event.event_type == VibeTelemetryEventType::ToolCallCompleted
            && event.tool_name.as_deref() == Some("file/write")
            && event.success
    }));
    let persisted = latest_persisted(&state, run.run_id);
    assert_eq!(persisted.state, VibeRunState::Failed);
    assert!(persisted.tool_calls[0].handler_succeeded());
    assert!(persisted.error.as_deref().is_some_and(|message| message.contains("review")));
    let terminal = crate::api::run_to_response(&run);
    assert_eq!(terminal.state, "failed");
    assert!(terminal.error.is_some());
}

#[tokio::test]
async fn read_only_intent_within_budget_completes_truthfully() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "budget-readonly";
    workspace.seed_file(project, "Draft\n");
    let script = vec![json!({
        "tool_calls": [{"tool_name": "file/list", "arguments": {"path": ""}}]
    })
    .to_string()];
    let (run, state, telemetry) =
        execute_scripted(project, "List the project files", 1, script).await;

    assert_eq!(run.state, VibeRunState::Completed);
    assert_eq!(run.tool_calls.len(), 1);
    assert_eq!(run.tool_calls[0].tool_name, "file/list");
    assert!(run.tool_calls[0].handler_succeeded());
    assert!(run.skipped_tool_calls.is_empty());
    assert!(run.error.is_none());
    assert_eq!(
        crate::harness::read_rel_file(project, "README.md", 1024).expect("fixture bytes"),
        b"Draft\n"
    );
    let steps = event_steps(&state);
    assert!(steps.iter().any(|step| step == "completed"));
    assert!(!steps.iter().any(|step| step == "failed"));
    let events = telemetry.get_events_for_run(run.run_id, 200).await;
    assert!(events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunCompleted && event.success));
    assert!(!events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunFailed));
    let persisted = latest_persisted(&state, run.run_id);
    assert_eq!(persisted.state, VibeRunState::Completed);
    assert!(persisted.error.is_none());
    let terminal = crate::api::run_to_response(&run);
    assert_eq!(terminal.state, "completed");
    assert!(terminal.error.is_none());
    assert_eq!(terminal.skipped_tool_call_count, 0);
    assert_eq!(terminal.failed_tool_call_count, 0);
    assert_eq!(terminal.last_tool_success, Some(true));
}

#[tokio::test]
async fn verified_edit_with_enough_budget_completes_and_retains_file() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "budget-verified";
    workspace.seed_file(project, "Draft\n");
    let script = vec![
        json!({
            "tool_calls": [
                {"tool_name": "file/replace", "arguments": {"path": "README.md", "old": "Draft", "new": "Ready"}}
            ]
        })
        .to_string(),
        "VERIFIED".to_string(),
        "Done.".to_string(),
    ];
    let (run, state, telemetry) = execute_scripted(
        project,
        "Edit README.md to replace Draft with Ready",
        5,
        script,
    )
    .await;

    assert_eq!(run.state, VibeRunState::Completed);
    assert_eq!(run.tool_calls.len(), 1);
    assert_eq!(run.tool_calls[0].tool_name, "file/replace");
    assert!(run.tool_calls[0].handler_succeeded());
    assert!(run.skipped_tool_calls.is_empty());
    assert!(run.error.is_none());
    assert_eq!(
        crate::harness::read_rel_file(project, "README.md", 1024).expect("edited bytes"),
        b"Ready\n"
    );
    let steps = event_steps(&state);
    assert!(steps.iter().any(|step| step == "completed"));
    assert!(!steps.iter().any(|step| step == "failed"));
    let events = telemetry.get_events_for_run(run.run_id, 200).await;
    assert!(events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunCompleted && event.success));
    assert!(!events
        .iter()
        .any(|event| event.event_type == VibeTelemetryEventType::RunFailed));
    assert!(events.iter().any(|event| {
        event.event_type == VibeTelemetryEventType::ToolCallCompleted
            && event.tool_name.as_deref() == Some("file/replace")
            && event.success
    }));
    let persisted = latest_persisted(&state, run.run_id);
    assert_eq!(persisted.state, VibeRunState::Completed);
    assert!(persisted.tool_calls[0].handler_succeeded());
    assert!(persisted.error.is_none());
    let terminal = crate::api::run_to_response(&run);
    assert_eq!(terminal.state, "completed");
    assert!(terminal.error.is_none());
    assert_eq!(terminal.failed_tool_call_count, 0);
    assert_eq!(terminal.skipped_tool_call_count, 0);
    assert_eq!(terminal.last_tool_success, Some(true));
}

#[tokio::test]
async fn acknowledged_cancellation_prevents_next_turn_and_preserves_artifact() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "cancel-before-next-turn";
    workspace.seed_file(project, "Existing artifact\n");
    let state = Arc::new(TestState::new());
    let completion = json!({
        "tool_calls": [{"tool_name":"file/write","arguments":{
            "path":"README.md","content":"Unexpected overwrite"
        }}]
    }).to_string();
    let agent = scripted_agent(
        state.clone(),
        Arc::new(VibeTelemetry::new()),
        vec![completion.clone()],
    );
    let mut config = VibeRunConfig::default();
    config.project_name = Some(project.into());
    let mut worker = VibeRun::new(
        Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(),
        "Edit README.md".into(), config,
    );
    worker.transition(VibeRunState::Running);
    let mut acknowledged = worker.clone();
    acknowledged.transition(VibeRunState::Cancelled);
    state.runs.write().await.insert(worker.run_id, acknowledged);
    agent.execute_run(&mut worker).await;
    assert_eq!(worker.state, VibeRunState::Cancelled);
    assert_eq!(latest_persisted(&state, worker.run_id).state, VibeRunState::Cancelled);
    assert_eq!(agent.next_scripted_completion(), Some(completion));
    assert!(worker.tool_calls.is_empty());
    assert_eq!(
        crate::harness::read_rel_file(project, "README.md", 1024).unwrap(),
        b"Existing artifact\n"
    );
}
