//! Registry-wide discovery, preservation and transcript coverage for #4337.

use super::test_support::*;
use super::mcp::VibeMcpQuery;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use crate::agent_loop::sanitize_tool_name_for_llm;
use crate::tool_executor::{ToolCategory, ToolDescriptor, ToolFuture, ToolHandler, ToolSchema};
use crate::types::{VibeToolResult, VibeUseCase};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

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
async fn mcp_cancellation_returns_no_false_success() {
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
                schema: ToolSchema::new("fixture/wait", "Waits until cancelled"),
                category: ToolCategory::Deployment,
            },
            handler,
        )
        .await;
    let api = harness.api.clone();
    let state = harness.state.clone();
    let telemetry = harness.telemetry.clone();
    let registry = harness.registry.clone();
    let executor = harness.executor.clone();
    let call_user = user.clone();
    let task = tokio::spawn(async move {
        let harness = TestHarness {
            api,
            state,
            telemetry,
            registry,
            executor,
        };
        mcp_rpc(
            &harness,
            &call_user,
            VibeMcpQuery::default(),
            rpc_request(
                json!("cancel-1"),
                "tools/call",
                json!({"name": "fixture__wait", "arguments": {}}),
            ),
        )
        .await
    });
    tokio::time::timeout(Duration::from_secs(2), started.notified())
        .await
        .expect("handler started");
    let (status, body) = mcp_rpc(
        &harness,
        &user,
        VibeMcpQuery::default(),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": {"requestId": "cancel-1"}
        }),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::ACCEPTED);
    assert!(body.is_none());
    let joined = tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .expect("cancelled call returned")
        .expect("task join");
    assert_eq!(joined.0, axum::http::StatusCode::ACCEPTED);
    assert!(joined.1.is_none(), "cancelled call must not return success");
}

#[tokio::test]
async fn mcp_registry_matrix_tracks_use_cases_and_registry_mutations() {
    let harness = test_harness();
    let user = test_user();
    let cases = [
        ("software_development", VibeUseCase::SoftwareDevelopment),
        ("customer_support", VibeUseCase::CustomerSupport),
        ("financial_analysis", VibeUseCase::FinancialAnalysis),
    ];
    for (param, use_case) in cases {
        let entries = list_all_tools(&harness, &user, Some(param)).await;
        let actual: Vec<String> = entries
            .iter()
            .map(|entry| entry["name"].as_str().expect("tool name").to_string())
            .collect();
        let mut expected: Vec<String> = harness
            .registry
            .list_tools_for_use_case(use_case)
            .await
            .into_iter()
            .filter(|descriptor| {
                !matches!(descriptor.schema.name.as_str(), "shell/run" | "test/run")
            })
            .map(|descriptor| sanitize_tool_name_for_llm(&descriptor.schema.name))
            .collect();
        expected.sort();
        assert_eq!(actual, expected, "discovery matches the live registry for {param}");
    }
    let development = list_all_tools(&harness, &user, Some("software_development")).await;
    let development_names: Vec<&str> = development
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .collect();
    assert!(development_names.contains(&"file__read"));
    assert!(development_names.contains(&"deploy_app"));
    let support = list_all_tools(&harness, &user, Some("customer_support")).await;
    let support_names: Vec<&str> = support
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .collect();
    assert!(support_names.contains(&"search_contacts"));
    assert!(support_names.contains(&"create_ticket"));
    assert!(!support_names.contains(&"file__read"));
    let finance = list_all_tools(&harness, &user, Some("financial_analysis")).await;
    let finance_names: Vec<&str> = finance
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .collect();
    assert!(finance_names.contains(&"fetch_market_data"));
    assert!(finance_names.contains(&"analyze_sentiment"));
    assert!(!finance_names.contains(&"search_contacts"));

    // A new registry entry appears in discovery without any shadow catalog.
    assert!(!development_names.contains(&"fixture__dynamic"));
    harness
        .registry
        .register(
            ToolDescriptor {
                schema: ToolSchema::new("fixture/dynamic", "Dynamic discovery fixture")
                    .with_parameters(json!({
                        "type": "object",
                        "properties": {"value": {"type": "string"}},
                        "required": ["value"]
                    })),
                category: ToolCategory::Deployment,
            },
            ok_handler(),
        )
        .await;
    let after = list_all_tools(&harness, &user, Some("software_development")).await;
    let dynamic = after
        .iter()
        .find(|entry| entry["name"] == "fixture__dynamic")
        .expect("new registry entry reflected in discovery");
    assert_eq!(dynamic["description"], "Dynamic discovery fixture");
    assert_eq!(dynamic["inputSchema"]["required"][0], "value");
    assert_eq!(dynamic["_meta"]["vibe/toolName"], "fixture/dynamic");
}

#[tokio::test]
async fn rest_tool_list_and_project_execution_contracts_are_preserved() {
    let _guard = crate::harness::WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "mcp-rest";
    workspace.seed_file(project, "Draft\n");
    let harness = test_harness();
    let user = test_user();

    let tools = rest_list_tools(&harness).await;
    let names: Vec<&str> = tools
        .iter()
        .map(|descriptor| descriptor.schema.name.as_str())
        .collect();
    assert!(names.contains(&"file/read"));
    assert!(names.contains(&"shell/run"));

    let (status, response) = direct_tool_call(
        &harness,
        &user,
        "file/read",
        json!({"project": project, "path": "README.md"}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK);
    assert_eq!(response["success"], true);
    assert_eq!(response["tool"], "file/read");
    assert_eq!(response["result"]["content"], "Draft\n");

    let (status, response) = direct_tool_call(
        &harness,
        &user,
        "file/read",
        json!({"project": project, "path": "missing.txt"}),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response["success"], false);
    assert_eq!(response["failure_kind"], "handler_failed");
}

#[test]
fn redacted_handshake_and_invocation_transcript_is_consistent() {
    const REDACTED_TRANSCRIPT: &str = r#"[
      {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"independent-mcp-client","version":"0.1.0"}}},
      {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","serverInfo":{"name":"gb-vibe","version":"redacted"},"capabilities":{"tools":{"listChanged":false}}}},
      {"jsonrpc":"2.0","method":"notifications/initialized"},
      {"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}},
      {"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"file__read","description":"Read a file from the project workspace","inputSchema":{"type":"object"},"_meta":{"vibe/toolName":"file/read","vibe/source":{"type":"local"},"vibe/requiresApproval":false,"vibe/mutating":false},"annotations":{"readOnlyHint":true,"destructiveHint":false}}]}},
      {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"file__read","arguments":{"project":"fixture","path":"README.md"}}},
      {"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"project\":\"fixture\",\"path\":\"README.md\",\"size\":6,\"content\":\"Draft\\n\"}"}],"isError":false,"structuredContent":{"project":"fixture","path":"README.md","size":6,"content":"Draft\n"},"_meta":{"tool":"file/read","vibe/toolName":"file/read","latency_ms":1}}}
    ]"#;
    let entries: Vec<Value> =
        serde_json::from_str(REDACTED_TRANSCRIPT).expect("transcript must be valid JSON");
    assert!(entries.iter().any(|entry| {
        entry.get("method").and_then(Value::as_str) == Some("notifications/initialized")
            && entry.get("id").is_none()
    }));
    for id in ["1", "2", "3"] {
        let wanted = id.parse::<i64>().expect("numeric id");
        assert!(entries.iter().any(|entry| {
            entry.get("id").and_then(Value::as_i64) == Some(wanted)
                && entry.get("result").is_some()
        }));
    }
    let call = entries
        .iter()
        .find(|entry| entry.get("method").and_then(Value::as_str) == Some("tools/call"))
        .expect("invocation entry");
    assert_eq!(call["params"]["name"], "file__read");
    let lower = REDACTED_TRANSCRIPT.to_ascii_lowercase();
    for secret_marker in ["bearer ", "authorization", "password", "api_key", "access_token"] {
        assert!(!lower.contains(secret_marker), "transcript must stay redacted");
    }
}
