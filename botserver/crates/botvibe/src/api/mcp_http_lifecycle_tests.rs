//! HTTP auth, cancellation and permission checks for #4337 MCP surface.

use super::test_support::*;
use super::mcp_http_test_support::*;
use crate::harness::WORKSPACE_ENV_LOCK;
use crate::tool_executor::{ToolCategory, ToolDescriptor, ToolFuture, ToolHandler, ToolSchema};
use crate::types::VibeToolResult;
use axum::http::StatusCode;
use botbasic_ai::keywords::mcp_client::discover_tools;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use super::mcp::{register_test_project, register_test_project_role};

#[tokio::test]
async fn http_endpoint_requires_authentication_and_reports_discovery() {
    let harness = test_harness();
    let (base, server) = spawn_server(&harness, AuthenticatedUser::anonymous()).await;
    let client = reqwest::Client::new();
    let endpoint = format!("{base}/api/vibe/mcp");

    let info = client
        .get(&endpoint)
        .send()
        .await
        .expect("GET endpoint discovery");
    assert_eq!(info.status(), StatusCode::OK);
    let info: Value = info.json().await.expect("discovery JSON");
    assert_eq!(info["name"], "gb-vibe");
    assert_eq!(info["transport"], "streamable-http");
    assert_eq!(info["authentication"], "required");
    assert_eq!(info["protocolVersions"][0], "2025-06-18");

    let response = client
        .post(&endpoint)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping", "params": {}}))
        .send()
        .await
        .expect("unauthenticated POST");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body: Value = response.json().await.expect("unauthenticated JSON body");
    assert_eq!(body["error"]["code"], -32001);

    let connection = http_connection(&endpoint);
    let error = discover_tools(&connection, &no_auth(), 5)
        .await
        .expect_err("unauthenticated MCP client must be refused");
    assert!(error.contains("401"), "unexpected auth error: {error}");
    drop(server);
}

#[tokio::test]
async fn http_cancellation_returns_accepted_without_false_success() {
    let harness = test_harness();
    let user = test_user();
    let started = Arc::new(tokio::sync::Notify::new());
    let started_in_handler = started.clone();
    let handler: ToolHandler = Arc::new(
        move |_args: Value, _state: &dyn crate::types::VibeState| -> ToolFuture {
            let started = started_in_handler.clone();
            Box::pin(async move {
                started.notify_one();
                std::future::pending::<()>().await;
                VibeToolResult {
                    success: true,
                    data: json!({}),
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
                schema: ToolSchema::new("fixture/http-wait", "Waits until cancelled"),
                category: ToolCategory::Deployment,
            },
            handler,
        )
        .await;
    let (base, server) = spawn_server(&harness, user).await;
    let endpoint = format!("{base}/api/vibe/mcp");
    let client = reqwest::Client::new();
    let call_client = client.clone();
    let call_url = endpoint.clone();
    let call = tokio::spawn(async move {
        call_client
            .post(&call_url)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": "cancel-http",
                "method": "tools/call",
                "params": {"name": "fixture__http-wait", "arguments": {}}
            }))
            .send()
            .await
            .expect("in-flight call response")
    });
    tokio::time::timeout(Duration::from_secs(3), started.notified())
        .await
        .expect("handler started");
    let cancel = client
        .post(&endpoint)
        .json(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": {"requestId": "cancel-http"}
        }))
        .send()
        .await
        .expect("cancel notification");
    assert_eq!(cancel.status(), StatusCode::ACCEPTED);
    assert!(cancel.text().await.expect("cancel body").is_empty());
    let response = tokio::time::timeout(Duration::from_secs(3), call)
        .await
        .expect("cancelled call returns")
        .expect("join call task")
        .expect("cancelled response");
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert!(response.text().await.expect("cancelled body").is_empty());
    drop(server);
}

#[tokio::test]
async fn http_project_scope_rechecks_permissions_and_rejects_viewer_mutation() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "mcp-http-roles";
    workspace.seed_file(project, "Draft\n");
    let harness = test_harness();
    let user = test_user();
    let seeded = register_test_project(project);
    register_test_project_role(seeded.id, user.user_id, crate::rbac::ProjectRole::Viewer);
    let (base, server) = spawn_server(&harness, user).await;
    let endpoint = format!("{base}/api/vibe/mcp?project_id={}", seeded.id);
    let client = reqwest::Client::new();

    let (status, read) = post_json(
        &client,
        &endpoint,
        json!({
            "jsonrpc": "2.0",
            "id": "viewer-read",
            "method": "tools/call",
            "params": {"name": "file__read", "arguments": {"path": "README.md"}}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read["result"]["isError"], false);
    assert_eq!(read["result"]["structuredContent"]["content"], "Draft\n");

    let (status, mutating) = post_json(
        &client,
        &endpoint,
        json!({
            "jsonrpc": "2.0",
            "id": "viewer-replace",
            "method": "tools/call",
            "params": {
                "name": "file__replace",
                "arguments": {"path": "README.md", "old": "Draft", "new": "Ready"}
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mutating["id"], "viewer-replace");
    assert_eq!(mutating["error"]["code"], -32602);
    assert!(mutating["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("project developer access"));
    assert!(mutating.get("result").is_none());
    let bytes = std::fs::read(
        crate::harness::ensure_workspace(project)
            .expect("project workspace")
            .join("README.md"),
    )
    .expect("read unchanged bytes");
    assert_eq!(bytes, b"Draft\n");

    // Unknown project scopes fail as protocol errors without touching a file.
    let unknown_endpoint = format!(
        "{base}/api/vibe/mcp?project_id={}",
        uuid::Uuid::new_v4()
    );
    let (status, unknown) = post_json(
        &client,
        &unknown_endpoint,
        json!({
            "jsonrpc": "2.0",
            "id": "unknown-project",
            "method": "tools/call",
            "params": {"name": "file__read", "arguments": {"path": "README.md"}}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unknown["id"], "unknown-project");
    assert_eq!(unknown["error"]["code"], -32602);
    assert!(unknown.get("result").is_none());
    drop(server);
}
