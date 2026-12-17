//! Isolated-service project, branch and RBAC enforcement for the #4337 MCP
//! surface (#4458 acceptance item 4). Runs the real JSON-RPC handler against
//! an in-memory project catalog so project, branch and role decisions are
//! behavioral instead of source-string assertions.

use crate::api::test_support::{
    mcp_rpc_scoped, rpc_request, seed_project_role, seed_scoped_project, test_harness,
    test_user, TestWorkspace,
};
use crate::rbac::ProjectRole;
use serde_json::{json, Value};
use uuid::Uuid;

async fn call_tool(
    harness: &crate::api::test_support::TestHarness,
    user: &botsecurity_auth::auth_api::types::AuthenticatedUser,
    project: Option<&str>,
    project_id: Option<&str>,
    id: &str,
    name: &str,
    arguments: Value,
) -> Value {
    let (status, response) = mcp_rpc_scoped(
        harness,
        user,
        project,
        project_id,
        None,
        rpc_request(json!(id), "tools/call", json!({"name": name, "arguments": arguments})),
    )
    .await;
    assert_eq!(status.as_u16(), 200, "tools/call HTTP status for {id}");
    response.unwrap_or_else(|| panic!("tools/call returned no JSON body for {id}"))
}

#[tokio::test]
async fn isolated_project_branch_roles_enforce_mcp_scope_and_context_injection() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let alpha_branch = Uuid::new_v4();
    let beta_branch = Uuid::new_v4();
    let alpha = seed_scoped_project("scope-alpha", alpha_branch);
    let beta = seed_scoped_project("scope-beta", beta_branch);
    assert_eq!(alpha.branch_id, alpha_branch);
    assert_eq!(beta.branch_id, beta_branch);
    assert_ne!(alpha.id, beta.id);
    workspace.seed_file("scope-alpha", "alpha-initial\n");
    workspace.seed_file("scope-beta", "beta-initial\n");

    let harness = test_harness();
    let developer = test_user();
    let viewer = test_user();
    seed_project_role(alpha.id, developer.user_id, ProjectRole::Developer);
    seed_project_role(alpha.id, viewer.user_id, ProjectRole::Viewer);
    seed_project_role(beta.id, developer.user_id, ProjectRole::Viewer);
    seed_project_role(beta.id, viewer.user_id, ProjectRole::Viewer);

    // A developer's mutating MCP call resolves the selected branch project by
    // UUID, overwrites a spoofed project argument with the canonical slug and
    // changes bytes in that project's isolated workspace.
    let alpha_id = alpha.id.to_string();
    let beta_id = beta.id.to_string();
    let write = call_tool(
        &harness,
        &developer,
        None,
        Some(alpha_id.as_str()),
        "scope-write-alpha",
        "file__write",
        json!({"project": "spoofed-project", "path": "notes.txt", "content": "alpha-marker"}),
    )
    .await;
    assert_eq!(write["id"], json!("scope-write-alpha"));
    assert_eq!(write["result"]["isError"], json!(false));
    let alpha_file = crate::harness::ensure_workspace("scope-alpha")
        .expect("alpha workspace")
        .join("notes.txt");
    assert_eq!(
        std::fs::read_to_string(&alpha_file).expect("read alpha file"),
        "alpha-marker"
    );
    assert!(
        !crate::harness::workspace_root()
            .join("spoofed-project")
            .join("notes.txt")
            .exists(),
        "the spoofed project argument must not be used for the write"
    );
    let beta_file = crate::harness::ensure_workspace("scope-beta")
        .expect("beta workspace")
        .join("notes.txt");
    assert!(!beta_file.exists(), "alpha write must not cross the branch boundary");

    // The same project resolves by name as well as UUID.
    let read_by_name = call_tool(
        &harness,
        &viewer,
        Some("scope-alpha"),
        None,
        "scope-read-by-name",
        "file__read",
        json!({"path": "notes.txt"}),
    )
    .await;
    assert_eq!(read_by_name["result"]["isError"], json!(false));
    assert_eq!(
        read_by_name["result"]["structuredContent"]["content"],
        json!("alpha-marker")
    );

    // A Viewer on the branch project can read but cannot mutate it.
    let viewer_write = call_tool(
        &harness,
        &viewer,
        None,
        Some(alpha_id.as_str()),
        "scope-viewer-write",
        "file__write",
        json!({"path": "blocked.txt", "content": "denied"}),
    )
    .await;
    assert_eq!(viewer_write["error"]["code"], json!(-32602));
    assert!(viewer_write["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("forbidden: this tool requires project developer access"));
    assert!(
        !crate::harness::ensure_workspace("scope-alpha")
            .expect("alpha workspace")
            .join("blocked.txt")
            .exists(),
        "the denied viewer write must not touch the workspace"
    );

    // The developer has Developer only on the alpha branch. Calling the beta
    // branch project resolves its own identity and refuses mutation, while a
    // read stays available to the Viewer role.
    let beta_write = call_tool(
        &harness,
        &developer,
        None,
        Some(beta_id.as_str()),
        "scope-write-beta-denied",
        "file__write",
        json!({"path": "notes.txt", "content": "beta-overwrite"}),
    )
    .await;
    assert_eq!(beta_write["error"]["code"], json!(-32602));
    assert!(beta_write["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("forbidden: this tool requires project developer access"));
    assert!(!beta_file.exists(), "denied branch write must not touch beta");
    let beta_read = call_tool(
        &harness,
        &developer,
        None,
        Some(beta_id.as_str()),
        "scope-read-beta",
        "file__read",
        json!({"path": "README.md"}),
    )
    .await;
    assert_eq!(beta_read["result"]["isError"], json!(false));
    assert_eq!(
        beta_read["result"]["structuredContent"]["content"],
        json!("beta-initial\n")
    );

    // An unknown project cannot be resolved, and the same use case/runtime
    // checks still run after the project guard.
    let missing_id = Uuid::new_v4().to_string();
    let missing = call_tool(
        &harness,
        &developer,
        None,
        Some(missing_id.as_str()),
        "scope-missing-project",
        "file__read",
        json!({"path": "README.md"}),
    )
    .await;
    assert_eq!(missing["error"]["code"], json!(-32602));
    assert!(missing.get("result").is_none());
    let wrong_use_case = {
        let (status, response) = mcp_rpc_scoped(
            &harness,
            &developer,
            None,
            Some(alpha_id.as_str()),
            Some("financial_analysis"),
            rpc_request(
                json!("scope-wrong-use-case"),
                "tools/call",
                json!({"name": "file__read", "arguments": {"path": "notes.txt"}}),
            ),
        )
        .await;
        assert_eq!(status.as_u16(), 200);
        response.expect("wrong use case response")
    };
    assert_eq!(wrong_use_case["error"]["code"], json!(-32602));
    assert!(wrong_use_case["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("not available for use case financial_analysis"));
}
