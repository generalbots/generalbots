//! Offline Rust botcheck regression for #4336.
//!
//! The Vibe surfaces must only report tool success when the handler recorded
//! an explicit successful result. Dispatch completion alone, a missing result,
//! a refusal, invalid arguments and a failed handler result must stay distinct
//! in direct REST, run execution, MCP, persisted history and telemetry.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..");
    let path = root.join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: must not contain `{needle}`");
}

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing start marker `{start}`"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing end marker `{end}`"));
    &rest[..finish]
}

#[test]
fn handler_success_is_explicit_and_missing_results_are_diagnosed() {
    let types = repo_file("botserver/crates/botvibe/src/types/run.rs");
    assert_contains(
        &types,
        "!self.skipped && self.result.as_ref().is_some_and(|result| result.success)",
        "success requires a recorded successful handler result",
    );
    assert_contains(
        &types,
        "tool '{}' completed dispatch without recording a result",
        "missing result has an actionable diagnostic",
    );
    assert_contains(
        &types,
        "tool '{}' reported failure without a diagnostic",
        "failed result without error has a diagnostic",
    );
    assert_contains(
        &types,
        "pub fn recorded_failure_kind(&self) -> Option<&'static str>",
        "outcome kind keeps failure classes distinct",
    );
    assert_contains(&types, "Some(\"missing_result\")", "missing result kind");
    assert_contains(&types, "Some(\"handler_failed\")", "handler failure kind");

    let file_tools = repo_file("botserver/crates/botvibe/src/harness/file_tools.rs");
    assert_contains(&file_tools, "Err(e) => err(e)", "file read failure is not success");
    assert_contains(
        &file_tools,
        "error: Some(msg)",
        "file read failure keeps the diagnostic",
    );

    let executor = repo_file("botserver/crates/botvibe/src/tool_executor/executor.rs");
    assert_contains(
        &executor,
        "tool_call.result = Some(VibeToolResult {",
        "executor records the handler result",
    );
    assert_contains(
        &executor,
        "latency_ms: latency,",
        "executor records measured latency",
    );
    assert_contains(&executor, "..result", "executor preserves handler data and error");

    let schema = repo_file("botserver/crates/botvibe/src/types/schema.rs");
    assert_contains(
        &schema,
        "pub result: Option<VibeToolResult>,",
        "missing results stay representable as None",
    );
}

#[test]
fn direct_rest_never_turns_dispatch_or_error_flag_into_success() {
    let tools = repo_file("botserver/crates/botvibe/src/api/tools.rs");
    let direct = between(
        &tools,
        "pub(crate) async fn execute_tool_direct(",
        "pub(crate) fn run_to_response(",
    );
    assert_contains(
        direct,
        "Ok(()) => match call.result.as_ref() {",
        "direct dispatch checks the recorded result",
    );
    assert_contains(
        direct,
        "Some(recorded) if recorded.success => Json(serde_json::json!({",
        "direct success requires recorded success",
    );
    assert_contains(direct, "\"result\": recorded.data", "success keeps actual result");
    assert_contains(
        direct,
        "\"latency_ms\": recorded.latency_ms",
        "success keeps actual latency",
    );
    assert_contains(direct, "\"handler_failed\"", "handler failure is distinct");
    assert_contains(direct, "\"missing_result\"", "missing result is distinct");
    assert_contains(direct, "\"refused\"", "refusal is distinct");
    assert_contains(direct, "call\n                    .recorded_failure()", "failure keeps safe diagnostic");
    assert_contains(direct, "\"tool\": tool_name", "failure preserves original tool identity");
    assert_contains(
        direct,
        "\"result\": recorded.map(|r| r.data.clone())",
        "handler failure preserves actual result",
    );
    assert_contains(
        direct,
        "dispatch_failure_kind(&e)",
        "dispatch failures are classified separately",
    );
    assert_contains(
        direct,
        "\"result\": result_payload",
        "dispatch failure response carries result field",
    );
    assert_contains(
        direct,
        "\"latency_ms\": latency_ms",
        "dispatch failure response carries measured latency",
    );
    assert_absent(direct, "StatusCode::ACCEPTED", "no accepted job inferred from an error flag");
    assert_absent(direct, "\"executed\": true", "no substitute success payload");
    assert_absent(direct, "unwrap_or_else(|| serde_json::json!({ \"executed\"", "no synthetic result");

    let core = repo_file("botserver/crates/botvibe/src/api/core.rs");
    assert_contains(&core, "pub tool: Option<String>", "action response preserves tool identity");
    assert_contains(&core, "pub result: Option<serde_json::Value>", "action response preserves result");
    assert_contains(&core, "pub latency_ms: Option<u64>", "action response preserves latency");
    assert_contains(&core, "pub failure_kind: Option<String>", "action response preserves failure class");
    assert_contains(&core, "\"unknown_tool\"", "unknown tool classified");
    assert_contains(&core, "\"unavailable_capability\"", "capability refusal classified");
    assert_contains(&core, "\"invalid_arguments\"", "invalid arguments classified");
    assert_contains(&core, "\"execution_failed\"", "execution failure classified");
}

#[test]
fn run_execution_persists_failure_telemetry_and_stops_dependent_calls() {
    let api = repo_file("botserver/crates/botvibe/src/api/tool_capabilities.rs");
    let execute = between(
        &api,
        "pub(crate) async fn execute_run(",
        "\n}\n",
    );
    assert_contains(execute, "owned.recorded_failure()", "run checks recorded result");
    assert_contains(execute, "owned.handler_succeeded()", "run requires handler success");
    assert_contains(execute, "dispatch_failure_kind(&error)", "run classifies dispatch failures");
    assert_contains(execute, "\"refused\"", "run refusal is distinct");
    assert_contains(execute, "\"handler_failed\"", "run handler failure is distinct");
    assert_contains(execute, "\"missing_result\"", "run missing result is distinct");
    assert_contains(execute, "metadata.insert(\"failure_kind\"", "telemetry carries failure class");
    assert_contains(execute, "success,", "telemetry carries truthful success");
    assert_contains(execute, "error: recorded_error.clone()", "telemetry carries diagnostic");
    assert_contains(execute, "persist run {run_id} after tool result failed", "result persisted before verdict");
    assert_contains(execute, "transition(VibeRunState::Failed)", "run is marked failed");
    assert_contains(execute, "pending.skipped = true", "dependent calls stop after failure");
    assert_contains(execute, "pending.attempts = 0", "dependent calls never count as executed");
    assert_contains(execute, "tool: Some(tool_call.tool_name.clone())", "run failure keeps tool identity");
    assert_contains(execute, "result: Some(result_payload)", "run failure keeps actual result");
    assert_contains(execute, "latency_ms: Some(latency_ms)", "run failure keeps latency");
    assert_contains(execute, "failure_kind: failure_kind.map(str::to_string)", "run failure keeps class");
    let failure_branch = execute
        .find("if !success {")
        .unwrap_or_else(|| panic!("missing failure branch"));
    let success_log = execute
        .find("info!(\"Tool {} executed successfully\"")
        .unwrap_or_else(|| panic!("missing success log"));
    assert!(
        failure_branch < success_log,
        "success log must follow the failure return"
    );

    let store = repo_file("botserver/crates/botvibe/src/run_store.rs");
    assert_contains(&store, "let tool_calls = serde_json::to_value(&run.tool_calls)", "history persists tool calls");
    assert_contains(&store, "let skipped_tool_calls = serde_json::to_value(&run.skipped_tool_calls)", "history persists skipped calls");
    assert_contains(&store, "tool_calls::text AS tool_calls", "history reload keeps handler results");

    let emit = repo_file("botserver/crates/botvibe/src/telemetry/emit.rs");
    assert_contains(
        &emit,
        "VibeTelemetryEventType::ToolCallCompleted",
        "successful telemetry event",
    );
    assert_contains(
        &emit,
        "VibeTelemetryEventType::ToolCallFailed",
        "failed telemetry event",
    );
    assert_contains(
        &emit,
        "if record.success {",
        "telemetry event type follows the handler result",
    );
}

#[test]
fn mcp_handler_failures_are_tool_errors_while_protocol_errors_stay_distinct() {
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let call = between(
        &mcp,
        "let response = match dispatch {",
        "Some(rpc_result(id.clone(), response))",
    );
    assert_contains(&call, "Err(error) => {", "dispatch failure is a tool result, not method error");
    assert_contains(&call, "dispatch_failure_kind(&error)", "MCP dispatch failure class");
    assert_contains(
        &call,
        "tool_error_result(&original_name, &error, failure_kind, None, elapsed)",
        "MCP dispatch failure returns tool error with identity and latency",
    );
    assert_contains(&call, "if recorded.success", "MCP success requires recorded success");
    assert_contains(
        &call,
        "tool_success_result(&original_name, &recorded.data, recorded.latency_ms)",
        "MCP success preserves original identity, result and latency",
    );
    assert_contains(&call, "\"handler_failed\"", "MCP handler failure is distinct");
    assert_contains(&call, "Some(recorded.data.clone())", "MCP failure preserves actual result");
    assert_contains(&call, "recorded.latency_ms", "MCP failure preserves latency");
    assert_contains(&call, "\"missing_result\"", "MCP missing result is distinct");
    assert_absent(&call, "rpc_error_value", "handler failure must not become a protocol error");
    assert_contains(&mcp, "\"method not found: {other}\"", "unknown JSON-RPC method stays a protocol error");
    assert_contains(&mcp, "-32601", "method not found code");
    assert_contains(&mcp, "-32602", "invalid params code");
    assert_contains(&mcp, "\"refused\"", "MCP approval refusal is a tool error");

    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");
    assert_contains(&support, "\"id\": id, \"result\": result", "MCP tool response preserves the request id in the JSON-RPC envelope");
    assert_contains(&support, "\"isError\": false", "MCP success result");
    assert_contains(&support, "\"isError\": true", "MCP handler failure result");
    assert_contains(&support, "\"failure_kind\": failure_kind", "MCP error keeps failure class");
    assert_contains(&support, "\"latency_ms\": latency_ms", "MCP errors keep latency");
    assert_contains(&support, "\"tool\": tool_name", "MCP errors keep original tool identity");
}

#[test]
fn stub_outcomes_keep_empty_success_distinct_from_missing_result() {
    let tools = repo_file("botserver/crates/botvibe/src/api/tools.rs");
    let direct = between(
        &tools,
        "pub(crate) async fn execute_tool_direct(",
        "pub(crate) fn run_to_response(",
    );
    assert_contains(
        direct,
        "\"result\": recorded.data",
        "an empty or null successful result is still returned as success data",
    );
    assert_contains(
        direct,
        "if recorded.is_some() {",
        "missing result is separated from a failed result",
    );
    assert_contains(
        direct,
        "\"result\": recorded.map(|r| r.data.clone())",
        "missing result serializes as null while failed result keeps data",
    );
    assert_absent(direct, "\"executed\": true", "missing result is not replaced by a synthetic success");

    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");
    assert_contains(
        &support,
        "let structured = if data.is_object() {",
        "MCP success preserves an empty object result",
    );
    assert_contains(
        &support,
        "serde_json::json!({ \"value\": data.clone() })",
        "MCP success preserves a null value result",
    );

    let types = repo_file("botserver/crates/botvibe/src/types/run.rs");
    assert_contains(
        &types,
        "Some(result) if result.success => None,",
        "empty success has no failure diagnostic",
    );
    assert_contains(
        &types,
        "None => Some(format!(",
        "missing result has a diagnostic",
    );

    let runner = repo_file("botserver/crates/botvibe/src/agent_loop/run_loop.rs");
    assert_contains(
        &runner,
        "run.tool_calls.iter().all(|call| !call.handler_succeeded())",
        "all failed handlers fail the run",
    );
    assert_contains(&runner, "run.transition(VibeRunState::Failed);", "failed run state");
    assert_contains(&runner, "run.final_response = None;", "failed run drops success response");
    assert_contains(&runner, "self.broadcast_event(run, \"failed\", &error, 100);", "failed run event");

    let loop_calls = repo_file("botserver/crates/botvibe/src/agent_loop/llm_tool_calls.rs");
    assert_contains(
        &loop_calls,
        "let success = tool_call.handler_succeeded();",
        "agent loop telemetry uses handler success",
    );
    assert_contains(
        &loop_calls,
        "let failure_diagnostic = tool_call.recorded_failure();",
        "agent loop records handler failure diagnostic",
    );
    assert_contains(
        &loop_calls,
        "metadata.insert(\"failure_kind\".to_string(), kind.to_string());",
        "agent loop telemetry keeps failure class",
    );
    assert_contains(
        &loop_calls,
        "crate::api::dispatch_failure_kind(&e).to_string()",
        "agent loop classify dispatch failure",
    );

    let pipeline = repo_file("botserver/crates/botvibe/src/pipeline/runner.rs");
    assert_contains(
        &pipeline,
        "tool_call.recorded_failure(),",
        "pipeline stage uses the handler failure diagnostic",
    );
}
