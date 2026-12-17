//! Offline handler-capture contract for #4458 git commands against a real
//! isolated repository fixture.

use super::contract_test_support::{invoke, MockState, WorkspaceFixture};
use crate::harness::git_tools::git_init_tool;
use crate::tool_executor::{ToolRegistry, VibeToolExecutor};
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn git_handlers_observe_cached_diff_limit_status_and_snapshot() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let _workspace = WorkspaceFixture::new("git");
    let executor = VibeToolExecutor::new(Arc::new(ToolRegistry::new()));

    // git/init, git/commit, git/diff cached, git/log limit, git/status and
    // git/snapshot-previous run against the real isolated git fixture.
    let project = "gitfixture";
    let init = invoke(&executor, "git/init", json!({"project": project})).await;
    assert!(init.success && init.data["initialized"] == json!(true));
    let init_again = invoke(&executor, "git/init", json!({"project": project})).await;
    assert!(init_again.success && init_again.data["already_initialized"] == json!(true));
    let state = MockState::new();
    let init_handler = git_init_tool();
    let clone_attempt = init_handler(
        json!({"project":"clone-project","clone_url":"https://example.invalid/repo.git"}),
        &state,
    )
    .await;
    assert!(!clone_attempt.success);
    assert!(clone_attempt
        .error
        .unwrap_or_default()
        .contains("project import"));
    assert!(
        !crate::harness::workspace_root().join("clone-project").exists(),
        "git/init must reject clone_url before touching the workspace"
    );
    invoke(
        &executor,
        "file/write",
        json!({"project":project,"path":"app.txt","content":"v1\n"}),
    )
    .await;
    let first_commit = invoke(
        &executor,
        "git/commit",
        json!({"project":project,"message":"first commit"}),
    )
    .await;
    assert!(first_commit.success);
    invoke(
        &executor,
        "file/write",
        json!({"project":project,"path":"app.txt","content":"v2\n"}),
    )
    .await;
    let unstaged_diff = invoke(
        &executor,
        "git/diff",
        json!({"project":project,"cached":false}),
    )
    .await;
    let cached_empty = invoke(
        &executor,
        "git/diff",
        json!({"project":project,"cached":true}),
    )
    .await;
    assert!(unstaged_diff.success);
    assert!(unstaged_diff.data["output"]
        .as_str()
        .unwrap_or("")
        .contains("+v2"));
    assert!(!cached_empty.data["output"]
        .as_str()
        .unwrap_or("")
        .contains("+v2"));
    let added = invoke(
        &executor,
        "shell/run",
        json!({"project":project,"command":"git","args":["add","app.txt"],"timeout_secs":30}),
    )
    .await;
    assert!(added.success);
    let cached_diff = invoke(
        &executor,
        "git/diff",
        json!({"project":project,"cached":true}),
    )
    .await;
    let worktree_diff = invoke(
        &executor,
        "git/diff",
        json!({"project":project,"cached":false}),
    )
    .await;
    assert!(cached_diff.data["output"]
        .as_str()
        .unwrap_or("")
        .contains("+v2"));
    assert!(!worktree_diff.data["output"]
        .as_str()
        .unwrap_or("")
        .contains("+v2"));
    let second_commit = invoke(
        &executor,
        "git/commit",
        json!({"project":project,"message":"second commit"}),
    )
    .await;
    assert!(second_commit.success);
    let log_one = invoke(&executor, "git/log", json!({"project":project,"limit":1})).await;
    let log_two = invoke(&executor, "git/log", json!({"project":project,"limit":2})).await;
    let one_lines: Vec<&str> = log_one.data["output"]
        .as_str()
        .unwrap_or("")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let two_lines: Vec<&str> = log_two.data["output"]
        .as_str()
        .unwrap_or("")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(one_lines.len(), 1);
    assert!(one_lines[0].contains("second commit"));
    assert_eq!(two_lines.len(), 2);
    assert!(two_lines.iter().any(|line| line.contains("first commit")));
    invoke(
        &executor,
        "file/write",
        json!({"project":project,"path":"untracked.txt","content":"u\n"}),
    )
    .await;
    let status = invoke(&executor, "git/status", json!({"project":project})).await;
    assert!(status.success);
    assert!(status.data["output"]
        .as_str()
        .unwrap_or("")
        .contains("untracked.txt"));
    let snapshot = invoke(&executor, "git/snapshot-previous", json!({"project": project})).await;
    assert!(snapshot.success && snapshot.data["snapshot"] == json!(true));
    assert!(snapshot.data["branch"]
        .as_str()
        .unwrap_or("")
        .starts_with("release/prev-"));
    let empty_snapshot = invoke(
        &executor,
        "git/snapshot-previous",
        json!({"project":"empty-project"}),
    )
    .await;
    assert!(empty_snapshot.success);
    assert_eq!(empty_snapshot.data["snapshot"], json!(false));
}
