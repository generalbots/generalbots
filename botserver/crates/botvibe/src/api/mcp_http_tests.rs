//! Independent MCP client + Streamable HTTP coverage for #4337.
//!
//! Uses the existing `botbasic_ai` MCP protocol client against the real Vibe
//! router bound to a loopback TCP port, so lifecycle negotiation, pagination,
//! request-ID validation, tool calls and the captured transcript run through
//! the actual `/api/vibe/mcp` HTTP surface.

use super::test_support::*;
use super::mcp_http_test_support::*;
use super::mcp::register_test_project;
use crate::harness::WORKSPACE_ENV_LOCK;
use axum::http::StatusCode;
use botbasic_ai::keywords::mcp_client::{discover_tools, invoke_tool_remote};
use serde_json::{json, Value};

#[tokio::test]
async fn independent_mcp_client_over_http_paginates_reads_replaces_and_reads_back() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "mcp-http-fixture";
    workspace.seed_file(project, "Draft\n");
    let harness = test_harness();
    let user = test_user();
    let seeded = register_test_project(project);
    register_pagination_tools(&harness).await;

    let (base, server) = spawn_server(&harness, user.clone()).await;
    let url = format!("{base}/api/vibe/mcp?project_id={}", seeded.id);
    let connection = http_connection(&url);
    let auth = no_auth();

    let tools = discover_tools(&connection, &auth, 5)
        .await
        .expect("independent MCP client discovers tools");
    assert!(tools.len() > 50, "tools/list must span multiple pages");
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
    assert!(names.contains(&"file__read"));
    assert!(names.contains(&"fixture__http-00"));
    assert!(!names.contains(&"shell__run"));
    assert!(!names.contains(&"test__run"));

    let read = invoke_tool_remote(
        &connection,
        &auth,
        "vibe-mcp",
        "file__read",
        json!({"path": "README.md"}),
        Some(5),
        request_context(),
    )
    .await
    .expect("independent MCP client reads fixture");
    assert!(read.success, "read failed: {:?}", read.error);
    let read_result = read.result.expect("read result");
    assert_eq!(read_result["isError"], false);
    assert_eq!(read_result["structuredContent"]["project"], project);
    assert_eq!(read_result["structuredContent"]["content"], "Draft\n");
    assert_eq!(read_result["_meta"]["vibe/toolName"], "file/read");

    let replace = invoke_tool_remote(
        &connection,
        &auth,
        "vibe-mcp",
        "file__replace",
        json!({"path": "README.md", "old": "Draft", "new": "Ready"}),
        Some(5),
        request_context(),
    )
    .await
    .expect("independent MCP client replaces fixture text");
    assert!(replace.success, "replace failed: {:?}", replace.error);
    let replace_result = replace.result.expect("replace result");
    assert_eq!(replace_result["isError"], false);
    assert_eq!(replace_result["structuredContent"]["replacements"], 1);

    let actual_bytes = std::fs::read(
        crate::harness::ensure_workspace(project)
            .expect("project workspace")
            .join("README.md"),
    )
    .expect("read actual file bytes");
    assert_eq!(actual_bytes, b"Ready\n");

    let read_back = invoke_tool_remote(
        &connection,
        &auth,
        "vibe-mcp",
        "file__read",
        json!({"path": "README.md"}),
        Some(5),
        request_context(),
    )
    .await
    .expect("independent MCP client reads back fixture");
    assert!(read_back.success, "read back failed: {:?}", read_back.error);
    let read_back_result = read_back.result.expect("read-back result");
    assert_eq!(read_back_result["structuredContent"]["content"], "Ready\n");
    assert_eq!(
        read_back_result["structuredContent"]["content"]
            .as_str()
            .expect("read-back content")
            .as_bytes(),
        actual_bytes.as_slice()
    );

    // Error matrix exercised through the same independent HTTP client.
    let absent = invoke_tool_remote(
        &connection,
        &auth,
        "vibe-mcp",
        "file__read",
        json!({"path": "missing.txt"}),
        Some(5),
        request_context(),
    )
    .await
    .expect("absent-file tool error response");
    assert!(!absent.success);
    let absent_error = absent.error.expect("absent error");
    assert_eq!(absent_error.code, "TOOL_ERROR");
    assert!(absent
        .result
        .as_ref()
        .is_some_and(|result| result["isError"] == json!(true)));
    assert_eq!(
        absent_error
            .details
            .as_ref()
            .expect("tool error details")["structuredContent"]["failure_kind"],
        "handler_failed"
    );

    let missing_parameter = invoke_tool_remote(
        &connection,
        &auth,
        "vibe-mcp",
        "file__read",
        json!({}),
        Some(5),
        request_context(),
    )
    .await
    .expect("missing-parameter protocol error response");
    assert!(!missing_parameter.success);
    let missing_error = missing_parameter.error.expect("missing parameter error");
    assert_eq!(missing_error.code, "JSON_RPC_ERROR");
    assert!(missing_error.message.contains("path"));
    assert!(missing_parameter.result.is_none());

    let unknown = invoke_tool_remote(
        &connection,
        &auth,
        "vibe-mcp",
        "fixture__does-not-exist",
        json!({}),
        Some(5),
        request_context(),
    )
    .await
    .expect("unknown-tool protocol error response");
    assert!(!unknown.success);
    let unknown_error = unknown.error.expect("unknown tool error");
    assert_eq!(unknown_error.code, "JSON_RPC_ERROR");
    assert!(unknown_error.message.contains("unknown tool"));

    let unavailable_url = format!(
        "{base}/api/vibe/mcp?project_id={}&use_case=financial_analysis",
        seeded.id
    );
    let unavailable_connection = http_connection(&unavailable_url);
    let unavailable = invoke_tool_remote(
        &unavailable_connection,
        &auth,
        "vibe-mcp",
        "file__read",
        json!({"path": "README.md"}),
        Some(5),
        request_context(),
    )
    .await
    .expect("unavailable-capability protocol error response");
    assert!(!unavailable.success);
    let unavailable_error = unavailable.error.expect("unavailable capability error");
    assert_eq!(unavailable_error.code, "JSON_RPC_ERROR");
    assert!(unavailable_error
        .message
        .contains("not available for use case financial_analysis"));
    drop(server);
}

#[tokio::test]
async fn captured_http_transcript_matches_committed_redacted_fixture() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let workspace = TestWorkspace::new();
    let project = "transcript-fixture";
    workspace.seed_file(project, "Draft\n");
    let harness = test_harness();
    let user = test_user();
    let seeded = register_test_project(project);
    let (base, server) = spawn_server(&harness, user).await;
    let endpoint = format!("{base}/api/vibe/mcp?project_id={}", seeded.id);
    let client = reqwest::Client::new();

    let initialize_request = json!({
        "jsonrpc": "2.0",
        "id": "1",
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "clientInfo": {"name": "independent-mcp-client", "version": "0.1.0"},
            "capabilities": {}
        }
    });
    let (status, mut initialize_response) = post_json(&client, &endpoint, initialize_request.clone()).await;
    assert_eq!(status, StatusCode::OK);
    initialize_response["result"]["serverInfo"]["version"] = json!("redacted");

    let initialized_request = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let initialized = client
        .post(&endpoint)
        .json(&initialized_request)
        .send()
        .await
        .expect("initialized notification");
    assert_eq!(initialized.status(), StatusCode::ACCEPTED);
    assert!(initialized.text().await.expect("notification body").is_empty());

    let call_request = json!({
        "jsonrpc": "2.0",
        "id": "2",
        "method": "tools/call",
        "params": {
            "name": "file__read",
            "arguments": {"path": "README.md"}
        }
    });
    let (status, mut call_response) = post_json(&client, &endpoint, call_request.clone()).await;
    assert_eq!(status, StatusCode::OK);
    call_response["result"]["_meta"]["latency_ms"] = json!(0);

    let transcript = json!({
        "endpoint": "/api/vibe/mcp",
        "transport": "streamable-http",
        "authentication": "required (test principal redacted)",
        "negotiatedProtocolVersion": "2025-06-18",
        "exchanges": [
            {"request": initialize_request, "httpStatus": 200, "response": initialize_response},
            {"request": initialized_request, "httpStatus": 202, "response": Value::Null},
            {"request": call_request, "httpStatus": 200, "response": call_response}
        ]
    });
    let fixture: Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/redacted_transcript_fixture/redacted_transcript.json"
    ))
    .expect("redacted transcript fixture parses");
    assert_eq!(
        transcript, fixture,
        "captured HTTP transcript must match the committed redacted fixture"
    );
    let serialized = transcript.to_string().to_ascii_lowercase();
    for secret_marker in [
        "bearer ",
        "authorization",
        "password",
        "api_key",
        "access_token",
    ] {
        assert!(
            !serialized.contains(secret_marker),
            "transcript must stay redacted: {secret_marker}"
        );
    }
    drop(server);
}
