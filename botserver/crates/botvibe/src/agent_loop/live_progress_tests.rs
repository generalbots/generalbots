//! #4342. Inspect the live map while the next HTTP model reply is still withheld.
use super::model_fixture::{run_fixture_with_state, tool_call_response};
use crate::api::test_support::{TestState, TestWorkspace};
use crate::harness::{ensure_workspace, read_rel_file, WORKSPACE_ENV_LOCK};
use crate::types::VibeRunState;
use serde_json::json;
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn active_run_counts_each_result_before_the_next_model_response() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let _workspace = TestWorkspace::new();
    let project = "live-progress-4342";
    ensure_workspace(project).expect("workspace");
    let page = "<title>Run 4342</title><h1>Verified progress</h1>";
    let state = Arc::new(TestState::new());
    let observed = Arc::new(Mutex::new(Vec::new()));
    let snapshots = observed.clone();
    let live = state.clone();
    let hook = Box::new(move |turn: usize| {
        // The fixture server runs on a dedicated thread. The loop cannot
        // advance to another command until this callback returns.
        let runs = live.runs.blocking_read();
        let Some(run) = runs.values().next() else {
            return;
        };
        let stored = live.persisted_for(run.run_id).pop();
        snapshots.lock().unwrap().push((turn, run.clone(), stored));
    });
    let outcome = run_fixture_with_state(
        project,
        "Create index.html with heading Verified progress and read it back. Leave untouched.html alone.",
        vec![
            tool_call_response("file/list", json!({"path": ""})),
            tool_call_response("file/write", json!({"path": "index.html", "content": page})),
            tool_call_response("file/read", json!({"path": "index.html"})),
            "The page is ready.".to_string(),
        ],
        Some(hook),
        state,
    ).await;
    let snapshots = observed.lock().unwrap();
    assert_eq!(
        snapshots.len(),
        4,
        "each model turn must see the active run"
    );
    let tools = ["file/list", "file/write", "file/read"];
    for (turn, run, stored) in snapshots.iter() {
        assert_eq!(run.run_id, outcome.run.run_id);
        assert_eq!(run.state, VibeRunState::Running);
        let response = crate::api::run_to_response(run);
        assert_eq!(response.tool_call_count, *turn);
        assert_eq!(
            response.waiting_condition.as_deref(),
            Some("Waiting for model response")
        );
        let persisted = stored.as_ref().expect("persisted progress");
        assert_eq!(persisted.tool_calls.len(), *turn);
        if *turn > 0 {
            assert_eq!(response.last_tool_name.as_deref(), Some(tools[*turn - 1]));
            assert_eq!(response.last_tool_success, Some(true));
        }
    }
    assert_eq!(
        outcome.run.state,
        VibeRunState::Completed,
        "{:?}",
        outcome.run.error
    );
    assert_eq!(outcome.run.tool_calls.len(), 3);
    assert_eq!(
        read_rel_file(project, "index.html", 1024).unwrap(),
        page.as_bytes()
    );
    assert!(read_rel_file(project, "untouched.html", 1024).is_err());
}
