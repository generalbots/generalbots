//! Offline Rust contract for #4337: the Vibe MCP surface must speak the
//! JSON-RPC lifecycle correctly over Streamable HTTP, reject malformed
//! requests, suppress replies to notifications, support cancellation, and
//! keep the generated-app resource server and REST tool paths intact.

use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[test]
fn mcp_endpoint_is_registered_authenticated_and_versioned() {
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let tools = repo_file("botserver/crates/botvibe/src/api/tools.rs");
    let inventory = repo_file("botserver/src/core/bot/endpoint_inventory_ui_billing.rs");
    let docs = repo_file("botbook/src/07-user-interface/apps/vibe.md");

    contains(
        &tools,
        "\"/api/vibe/mcp\",\n            axum::routing::get(super::mcp::vibe_mcp_info).post(super::mcp::vibe_mcp_rpc),",
        "GET/POST route mounts both the discovery info and JSON-RPC RPC",
    );
    contains(&inventory, "path: \"/api/vibe/mcp\"", "endpoint inventory");
    contains(&inventory, "MCP 2025-06-18/2025-03-26/2024-11-05", "inventory versions");
    contains(&mcp, "\"transport\": \"streamable-http\"", "discovery transport");
    contains(&mcp, "\"endpoint\": \"/api/vibe/mcp\"", "discovery endpoint");
    contains(&mcp, "\"authentication\": \"required\"", "discovery auth");
    contains(
        &mcp,
        "SUPPORTED_MCP_VERSIONS: &[&str] = &[\"2025-06-18\", \"2025-03-26\", \"2024-11-05\"]",
        "supported protocol versions",
    );
    contains(&mcp, "LATEST_MCP_VERSION: &str = \"2025-06-18\"", "latest version");
    contains(&mcp, "if !user.is_authenticated()", "authentication gate");
    contains(&mcp, "StatusCode::UNAUTHORIZED", "unauthenticated status");
    contains(&mcp, "\"code\": -32001", "unauthenticated JSON-RPC error");

    contains(&docs, "`POST /api/vibe/mcp`", "documented endpoint");
    contains(&docs, "`2025-06-18`,", "documented supported versions");
    contains(&docs, "`2025-03-26` and `2024-11-05`", "documented legacy versions");
    contains(&docs, "`notifications/cancelled` are accepted without a JSON-RPC reply", "documented notifications");
}

#[test]
fn mcp_lifecycle_negotiates_capabilities_and_correlates_ids() {
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");

    contains(&mcp, "\"initialize\" => Some(rpc_result(id, initialize_result(&params)))", "initialize");
    contains(&mcp, "\"ping\" => Some(rpc_result(id, serde_json::json!({})))", "ping");
    contains(&mcp, "\"tools/list\" =>", "tools/list");
    contains(&mcp, "\"tools/call\" => call_tool(api, user, query, &id, &params).await", "tools/call");
    contains(&support, "\"protocolVersion\": negotiated", "negotiated protocolVersion");
    contains(&support, "requested\n        .filter(|version| SUPPORTED_MCP_VERSIONS.contains(version))", "version negotiation");
    contains(&support, "\"capabilities\": { \"tools\": { \"listChanged\": false } }", "tools capability");
    contains(&support, "\"serverInfo\"", "server info");
    contains(&mcp, "rpc_result(id, result)", "request id is preserved in results");
    contains(&support, "serde_json::json!({ \"jsonrpc\": \"2.0\", \"id\": id, \"result\": result })", "result envelope id");
    contains(&support, "\"id\": id,", "error envelope id");
    contains(&mcp, "if let Some(batch) = request.as_array()", "batch handling");
    contains(&mcp, "if responses.is_empty()", "notification-only batch has no response");
    contains(&mcp, "StatusCode::ACCEPTED.into_response()", "notifications return 202");
}

#[test]
fn mcp_protocol_errors_and_notifications_are_separated() {
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");

    // Malformed requests without an id are still invalid requests and must
    // not be mistaken for notifications.
    absent(&mcp, "id_present.then", "malformed requests must not be silently dropped");
    let method_check = mcp
        .find("let Some(method) = object.get(\"method\").and_then(Value::as_str)")
        .unwrap_or_else(|| panic!("missing method validation"));
    let notification_check = mcp
        .find("if !id_present {")
        .unwrap_or_else(|| panic!("missing notification branch"));
    assert!(
        method_check < notification_check,
        "request envelope is validated before notifications are returned without a reply"
    );
    contains(&mcp, "-32700", "parse error code");
    contains(&mcp, "-32600", "invalid request code");
    contains(&mcp, "-32601", "method not found code");
    contains(&mcp, "format!(\"method not found: {other}\")", "unknown method error");
    contains(&mcp, "params must be an object", "params validation");
    contains(&mcp, "if id_present && !valid_id", "invalid id validation");
    contains(&mcp, "Notifications (initialized, cancelled, …) never receive a reply.", "notification rule");

    // Tool execution failures stay MCP tool errors, not false success.
    contains(&support, "\"isError\": false", "success result");
    contains(&support, "\"isError\": true", "error result");
    contains(&mcp, "\"handler_failed\"", "handler failure kind");
    contains(&mcp, "\"missing_result\"", "missing result failure kind");
    contains(&mcp, "unknown tool: {wire_name}", "unknown tool protocol error");
    contains(&mcp, "is not available for use case {use_case}", "unavailable capability protocol error");
    contains(&mcp, "requires an authorized project VM run", "restricted command refusal");
}

#[test]
fn mcp_cancellation_marks_inflight_request_and_suppresses_false_success() {
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");

    contains(&mcp, "if method == \"notifications/cancelled\"", "cancelled notification branch");
    contains(&mcp, ".and_then(|params| params.get(\"requestId\"))", "cancellation request id");
    contains(&mcp, "cancel_pending_request(user, request_id)", "cancellation dispatch");
    contains(&mcp, "let (cancel_key, pending) = begin_pending_request(user, id)", "in-flight registration");
    contains(&mcp, "finish_pending_request(&cancel_key)", "in-flight cleanup");
    contains(&mcp, "pending.cancelled.load(Ordering::SeqCst)", "cancellation pre-check");
    contains(&mcp, "tokio::select!", "cancellation races in-flight handler");
    contains(&mcp, "_ = pending.notify.notified() => None", "cancelled request gets no reply");
    contains(&mcp, "let Some(dispatch) = dispatch else {\n        return None;\n    };", "cancelled dispatch returns no success");

    contains(&support, "struct PendingRequest", "pending request state");
    contains(&support, "AtomicBool", "cancellation flag");
    contains(&support, "tokio::sync::Notify", "cancellation wakeup");
    contains(&support, "pending.notify.notify_one()", "cancellation notification");
    contains(&support, "pending_map.remove(key)", "cleanup after request");
}

#[test]
fn mcp_project_scoping_resolution_is_synchronous_and_permission_checked() {
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");

    // Regression for the scoped fix that introduced an async call without an
    // await inside the crate; keep project resolution synchronous.
    contains(
        &support,
        "pub(super) fn resolve_query_project(",
        "project resolution helper stays synchronous",
    );
    absent(
        &support,
        "resolve_project_for_mcp(api, user, project_ref).await",
        "sync helper must not be awaited",
    );
    contains(&mcp, "resolve_query_project(api, user, query)", "list validates project");
    absent(
        &mcp,
        "resolve_query_project(api, user, query).await",
        "caller matches the synchronous helper",
    );
    contains(&mcp, "resolve_project_for_mcp(api, user, project_ref)", "call validates project");
    contains(&support, "ProjectRole::Viewer", "viewer permission at call time");
    contains(&support, "ProjectRole::Developer", "developer permission for mutations");
    contains(&support, "is_mutating_tool(tool_name)", "mutation classification");
    contains(&mcp, "authorize_project_mutation(api, user, project, &original_name)", "call permission recheck");
    contains(&support, "project not found or not accessible", "non-enumerable project refusal");
}

#[test]
fn mcp_discovery_dispatch_and_rest_apps_contracts_are_preserved() {
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");
    let tools = repo_file("botserver/crates/botvibe/src/api/tools.rs");
    let apps = repo_file("botserver/src/core/bot/mcp_apps.rs");

    contains(&mcp, "sanitize_tool_name_for_llm", "wire-safe names");
    contains(&mcp, "restore_tool_name_from_llm", "original name restored for dispatch");
    contains(&mcp, "\"vibe/toolName\": descriptor.schema.name", "original name in discovery metadata");
    contains(&mcp, "\"vibe/source\": &descriptor.schema.source", "source metadata");
    contains(&mcp, "entries.sort_by(|left, right| left.0.cmp(&right.0))", "deterministic ordering");
    contains(&mcp, "result[\"nextCursor\"]", "pagination cursor");
    contains(&mcp, "TOOLS_PAGE_SIZE", "bounded pages");
    contains(&mcp, "tools.retain(|descriptor| direct_call_available(&descriptor.schema.name))", "unavailable commands hidden");
    contains(&support, "!matches!(tool_name, \"shell/run\" | \"test/run\")", "VM-only commands blocked");
    contains(&mcp, "list_tools_scoped(api.state.db_pool(), project_id.as_deref())", "scoped descriptor lookup");
    contains(&mcp, "validate_arguments_scoped(", "scoped validation");
    contains(&mcp, "execute_scoped(", "scoped dispatch");
    contains(&support, "\"vibe/toolName\": tool_name", "original name in results");
    contains(&support, "\"structuredContent\"", "structured result content");

    // Existing REST direct call and generated-app resource MCP remain present.
    contains(&tools, "pub(crate) async fn execute_tool_direct(", "REST direct tool call preserved");
    contains(&tools, "matches!(tool_name.as_str(), \"shell/run\" | \"test/run\")", "REST VM refusal preserved");
    contains(&tools, "list_tools_scoped(api.state.db_pool(), query.project_id.as_deref())", "REST scoped tool list");
    contains(&apps, "pub fn router() -> Router<Arc<AppState>>", "generated app router preserved");
    contains(&apps, "/api/mcp/apps", "generated app endpoint preserved");
    contains(&apps, "\"resources/list\" =>", "resources/list preserved");
    contains(&apps, "\"resources/read\" =>", "resources/read preserved");
    contains(&apps, "read_resource_with_drive", "resources/read runtime seam preserved");
    contains(&apps, "list_resources_from_drive", "resources/list runtime seam preserved");
}

#[test]
fn mcp_behavioral_http_suite_and_redacted_transcript_are_committed() {
    let transcript_source = repo_file(
        "botserver/crates/botvibe/tests/fixtures/issue_4337/redacted_transcript.json",
    );
    let transcript: serde_json::Value =
        serde_json::from_str(&transcript_source).expect("transcript fixture is valid JSON");
    assert_eq!(transcript["endpoint"], "/api/vibe/mcp");
    assert_eq!(transcript["transport"], "streamable-http");
    assert_eq!(transcript["negotiatedProtocolVersion"], "2025-06-18");
    let exchanges = transcript["exchanges"]
        .as_array()
        .expect("transcript exchanges array");
    assert_eq!(exchanges.len(), 3, "initialize, initialized, tools/call");
    assert_eq!(exchanges[0]["httpStatus"], 200);
    assert_eq!(exchanges[0]["response"]["id"], exchanges[0]["request"]["id"]);
    assert_eq!(
        exchanges[0]["response"]["result"]["protocolVersion"],
        "2025-06-18"
    );
    assert!(exchanges[1]["request"].get("id").is_none());
    assert_eq!(exchanges[1]["httpStatus"], 202);
    assert!(exchanges[1]["response"].is_null());
    assert_eq!(exchanges[2]["response"]["id"], exchanges[2]["request"]["id"]);
    assert_eq!(exchanges[2]["request"]["params"]["name"], "file__read");
    assert_eq!(
        exchanges[2]["response"]["result"]["structuredContent"]["content"],
        "Draft\n"
    );
    let lower = transcript_source.to_ascii_lowercase();
    for secret_marker in ["bearer ", "authorization", "password", "api_key", "access_token"] {
        assert!(
            !lower.contains(secret_marker),
            "committed transcript must stay redacted"
        );
    }

    let http_tests = repo_file("botserver/crates/botvibe/src/api/mcp_http_tests.rs");
    let lifecycle_tests =
        repo_file("botserver/crates/botvibe/src/api/mcp_http_lifecycle_tests.rs");
    let support = repo_file("botserver/crates/botvibe/src/api/mcp_http_test_support.rs");
    let surface_tests = repo_file("botserver/crates/botvibe/src/api/mcp_surface_tests.rs");
    let registry_tests = repo_file("botserver/crates/botvibe/src/api/mcp_registry_tests.rs");
    let apps_tests = repo_file("botserver/src/core/bot/mcp_apps_tests.rs");

    contains(
        &http_tests,
        "discover_tools(&connection, &auth, 5)",
        "independent MCP client discovers over Streamable HTTP",
    );
    contains(
        &http_tests,
        "invoke_tool_remote(",
        "independent MCP client calls tools over Streamable HTTP",
    );
    contains(
        &http_tests,
        "captured_http_transcript_matches_committed_redacted_fixture",
        "captured transcript test present",
    );
    contains(
        &http_tests,
        "include_str!(\n        \"../../tests/fixtures/issue_4337/redacted_transcript.json\"\n    )",
        "transcript test compares committed fixture",
    );
    contains(
        &support,
        "tokio::net::TcpListener::bind(\"127.0.0.1:0\")",
        "real loopback Streamable HTTP transport",
    );
    contains(&support, "router(VibeApiDeps {", "real Vibe router mounted");
    contains(
        &lifecycle_tests,
        "http_endpoint_requires_authentication_and_reports_discovery",
        "HTTP auth/discovery test present",
    );
    contains(
        &lifecycle_tests,
        "http_cancellation_returns_accepted_without_false_success",
        "HTTP cancellation test present",
    );
    contains(
        &lifecycle_tests,
        "http_project_scope_rechecks_permissions_and_rejects_viewer_mutation",
        "HTTP project permission test present",
    );
    contains(
        &surface_tests,
        "mcp_client_paginates_reads_replaces_and_reads_back_fixture_bytes",
        "surface fixture read/replace test present",
    );
    contains(
        &surface_tests,
        "mcp_error_matrix_separates_protocol_and_tool_errors",
        "error matrix test present",
    );
    contains(
        &registry_tests,
        "mcp_registry_matrix_tracks_use_cases_and_registry_mutations",
        "use-case/registry mutation matrix test present",
    );
    contains(
        &apps_tests,
        "generated_app_resources_list_and_read_round_trip",
        "generated app resources runtime test present",
    );

    let ci = repo_file(".github/workflows/ci.yml");
    contains(&ci, "          - botvibe\n", "botvibe library tests selected in CI matrix");
    let botcheck_workflow = repo_file(".github/workflows/botcheck.yml");
    contains(
        &botcheck_workflow,
        "cargo test --locked -p botvibe --lib api::mcp_",
        "Botcheck workflow executes Vibe MCP behavioral tests",
    );
    contains(
        &botcheck_workflow,
        "cargo test --locked -p botserver --bin botserver core::bot::mcp_apps::tests",
        "Botcheck workflow executes generated-app resource tests",
    );
}
