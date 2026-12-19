//! Deterministic behavioral coverage for #4337: independent MCP-style client
//! flows through the real Vibe JSON-RPC handler, plus REST and generated-app
//! preservation contracts.

use super::test_support::*;
use super::mcp::{register_test_project, VibeMcpQuery};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use crate::agent_loop::sanitize_tool_name_for_llm;
use crate::tool_executor::{ToolCategory, ToolDescriptor, ToolFuture, ToolHandler, ToolSchema};
use crate::types::VibeToolResult;
use serde_json::{json, Value};
use std::sync::Arc;

fn ok_handler() -> ToolHandler {
    Arc::new(
        |_args: Value, _state: &dyn crate::types::VibeState| -> ToolFuture {
            Box::pin(async {
                VibeToolResult {
                    success: true,
                    data: json!({"ok": true}),
                    error: None,
                    latency_ms: 0,
                }
            })
        },
    )
}

async fn register_fixture_tools(harness: &TestHarness, count: usize) {
    for index in 0..count {
        let name = format!("fixture/tool-{index:02}");
        let descriptor = ToolDescriptor {
            schema: ToolSchema::new(name, format!("Fixture tool {index}"))
                .with_parameters(json!({"type": "object", "properties": {}})),
            category: ToolCategory::Deployment,
        };
        harness.registry.register(descriptor, ok_handler()).await;
    }
}

async fn list_all_tools(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    use_case: Option<&str>,
) -> Vec<Value> {
    let mut cursor: Option<String> = None;
    let mut entries = Vec::new();
    for page in 0..20 {
        let id = format!("list-{}-{page}", use_case.unwrap_or("default"));
        let mut params = json!({});
        if let Some(cursor) = cursor.as_deref() {
            params["cursor"] = json!(cursor);
        }
        if let Some(use_case) = use_case {
            params["useCase"] = json!(use_case);
        }
        let (status, response) = mcp_rpc(
            harness,
            user,
            VibeMcpQuery::default(),
            rpc_request(json!(id.clone()), "tools/list", params),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
        let response = response.expect("tools/list response");
        assert_eq!(response["id"], json!(id), "request id is correlated");
        let tools = response["result"]["tools"]
            .as_array()
            .expect("tools array");
        entries.extend(tools.iter().cloned());
        match response["result"]["nextCursor"].as_str() {
            Some(next) if !next.is_empty() => cursor = Some(next.to_string()),
            _ => return entries,
        }
    }
    panic!("tools/list pagination did not terminate");
}

#[tokio::test]
async fn mcp_client_paginates_reads_replaces_and_reads_back_fixture_bytes() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "mcp-fixture";
    workspace.seed_file(project, "Draft\n");
    let harness = test_harness();
    let user = test_user();
    register_test_project(project);
    register_fixture_tools(&harness, 55).await;

    // initialize / version negotiation / ping / initialized notification
    let (status, initialize) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("init-1"),
            "initialize",
            json!({"protocolVersion": "2025-03-26", "clientInfo": {"name": "independent-client"}}),
        ),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let initialize = initialize.expect("initialize response");
    assert_eq!(initialize["id"], "init-1");
    assert_eq!(initialize["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(initialize["result"]["capabilities"]["tools"]["listChanged"], false);
    assert_eq!(initialize["result"]["serverInfo"]["name"], "gb-vibe");

    let notification = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let (status, body) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        notification,
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::ACCEPTED);
    assert!(body.is_none(), "notifications get no JSON-RPC reply");

    let (status, ping) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(json!(2), "ping", json!({})),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let ping = ping.expect("ping response");
    assert_eq!(ping["id"], 2);
    assert_eq!(ping["result"], json!({}));

    // list every page and verify deterministic wire-safe discovery
    let entries = list_all_tools(&harness, &user, None).await;
    assert!(entries.len() > 50, "registry fixture must span multiple pages");
    let names: Vec<String> = entries
        .iter()
        .map(|entry| entry["name"].as_str().expect("tool name").to_string())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(names, sorted, "tools/list is deterministically sorted and unique");
    assert!(names.contains(&"file__read".to_string()));
    assert!(names.contains(&"fixture__tool-00".to_string()));
    assert!(!names.contains(&"shell__run".to_string()));
    assert!(!names.contains(&"test__run".to_string()));
    for entry in &entries {
        let wire = entry["name"].as_str().expect("tool name");
        let original = entry["_meta"]["vibe/toolName"]
            .as_str()
            .expect("original tool name metadata");
        assert_eq!(sanitize_tool_name_for_llm(original), wire);
        assert!(entry["description"].is_string());
        assert!(entry["inputSchema"].is_object());
        assert!(entry["_meta"]["vibe/source"].is_object());
    }

    // call file/read through MCP and read the known fixture
    let read_id = "call-read-1";
    let (status, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!(read_id),
            "tools/call",
            json!({"name": "file__read", "arguments": {"project": project, "path": "README.md"}}),
        ),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let response = response.expect("read response");
    assert_eq!(response["id"], read_id);
    assert_eq!(response["result"]["isError"], false);
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    let parsed: Value = serde_json::from_str(text).expect("file result payload");
    assert_eq!(parsed["content"], "Draft\n");
    assert_eq!(response["result"]["structuredContent"]["content"], "Draft\n");
    assert_eq!(response["result"]["_meta"]["vibe/toolName"], "file/read");

    // replace exact text in the disposable workspace
    let (status, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("call-replace"),
            "tools/call",
            json!({
                "name": "file__replace",
                "arguments": {"project": project, "path": "README.md", "old": "Draft", "new": "Ready"}
            }),
        ),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let response = response.expect("replace response");
    assert_eq!(response["id"], "call-replace");
    assert_eq!(response["result"]["isError"], false);
    assert_eq!(response["result"]["structuredContent"]["replacements"], 1);

    let actual_bytes = std::fs::read(
        crate::harness::ensure_workspace(project)
            .expect("project workspace")
            .join("README.md"),
    )
    .expect("read actual file bytes");
    assert_eq!(actual_bytes, b"Ready\n");

    // read back through MCP and compare the result bytes to the file on disk
    let (status, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("call-read-2"),
            "tools/call",
            json!({"name": "file__read", "arguments": {"project": project, "path": "README.md"}}),
        ),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let response = response.expect("read-back response");
    assert_eq!(response["id"], "call-read-2");
    assert_eq!(response["result"]["isError"], false);
    let read_back: Value = serde_json::from_str(
        response["result"]["content"][0]["text"]
            .as_str()
            .expect("read-back text"),
    )
    .expect("read-back json");
    assert_eq!(
        read_back["content"].as_str().expect("read-back content").as_bytes(),
        actual_bytes.as_slice()
    );
}

#[tokio::test]
async fn mcp_error_matrix_separates_protocol_and_tool_errors() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "mcp-errors";
    workspace.seed_file(project, "Draft\n");
    let harness = test_harness();
    let user = test_user();
    register_test_project(project);

    // absent file: valid tools/call -> MCP tool error, never false success
    let (status, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("absent"),
            "tools/call",
            json!({"name": "file__read", "arguments": {"project": project, "path": "missing.txt"}}),
        ),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    let response = response.expect("absent file response");
    assert_eq!(response["id"], "absent");
    assert!(response.get("error").is_none(), "absent file is a tool error");
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(response["result"]["structuredContent"]["failure_kind"], "handler_failed");
    assert_eq!(response["result"]["_meta"]["vibe/toolName"], "file/read");
    let absent_text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("absent file text");
    assert!(!absent_text.is_empty());

    // missing required parameter -> protocol error -32602 with request id
    let (_, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("missing-param"),
            "tools/call",
            json!({"name": "file__read", "arguments": {"project": project}}),
        ),
    )
    .await;
    let response = response.expect("missing parameter response");
    assert_eq!(response["id"], "missing-param");
    assert_eq!(response["error"]["code"], -32602);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("path"));
    assert!(response.get("result").is_none());

    // missing tool name -> protocol error
    let (_, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(json!("missing-name"), "tools/call", json!({"arguments": {}})),
    )
    .await;
    let response = response.expect("missing name response");
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(response["id"], "missing-name");

    // unknown tool -> protocol error
    let (_, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("unknown-tool"),
            "tools/call",
            json!({"name": "fixture__missing", "arguments": {}}),
        ),
    )
    .await;
    let response = response.expect("unknown tool response");
    assert_eq!(response["id"], "unknown-tool");
    assert_eq!(response["error"]["code"], -32602);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("unknown tool"));
    assert!(response.get("result").is_none());

    // unavailable capability for the requested use case -> protocol error
    let (_, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("unavailable"),
            "tools/call",
            json!({
                "name": "file__read",
                "arguments": {"project": project, "path": "README.md"},
                "useCase": "customer_support"
            }),
        ),
    )
    .await;
    let response = response.expect("unavailable capability response");
    assert_eq!(response["id"], "unavailable");
    assert_eq!(response["error"]["code"], -32602);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("not available for use case customer_support"));

    // restricted VM-only command is not advertised as directly callable
    let (_, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(
            json!("restricted"),
            "tools/call",
            json!({"name": "shell__run", "arguments": {"project": project, "command": "echo"}}),
        ),
    )
    .await;
    let response = response.expect("restricted response");
    assert_eq!(response["error"]["code"], -32602);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("requires an authorized project VM run"));

    // unknown method is a protocol error, not a tool error
    let (_, response) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        rpc_request(json!("method"), "does/not/exist", json!({})),
    )
    .await;
    let response = response.expect("unknown method response");
    assert_eq!(response["error"]["code"], -32601);
}
