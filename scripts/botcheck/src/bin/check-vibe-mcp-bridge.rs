//! Offline source-contract checks for #4345.
//!
//! Verifies the Vibe project Chat bridge reuses the standard MCP lifecycle,
//! keeps remote tools project-scoped and collision-safe, prevents stale calls
//! and never silently retries remote side effects. No server or process is
//! started here.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> Result<String, String> {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).map_err(|error| format!("read {}: {error}", path.display()))
}

fn require(source: &str, needle: &str, label: &str) -> Result<(), String> {
    if source.contains(needle) {
        Ok(())
    } else {
        Err(format!("{label}: missing `{needle}`"))
    }
}

fn reject(source: &str, needle: &str, label: &str) -> Result<(), String> {
    if source.contains(needle) {
        Err(format!("{label}: forbidden `{needle}`"))
    } else {
        Ok(())
    }
}

fn check_protocol_http() -> Result<(), String> {
    let http = read("botserver/crates/botbasic_ai/src/keywords/mcp_client/protocol_http.rs")?;
    let common = read("botserver/crates/botbasic_ai/src/keywords/mcp_client/protocol.rs")?;
    let client = read("botserver/crates/botbasic_ai/src/keywords/mcp_client/protocol_client.rs")?;
    require(&http, "notifications/initialized", "http lifecycle")?;
    require(&http, "http_list_tools", "http tools/list")?;
    require(&http, "http_call_tool", "http tools/call")?;
    require(&http, "http_legacy_list_tools", "legacy REST list")?;
    require(&http, "http_legacy_call_tool", "legacy REST call")?;
    require(&http, "invalid JSON-RPC response", "invalid response failure")?;
    require(&common, "mismatched id", "request id correlation")?;
    require(&common, "parse_initialize_info", "initialize parsing")?;
    require(&common, "validate_rpc_envelope", "JSON-RPC envelope validation")?;
    require(&common, "capabilities_from_initialize", "capability negotiation")?;
    require(&common, "nextCursor", "tools/list pagination")?;
    require(&common, "isError", "tool isError handling")?;
    require(
        &client,
        "MCP server does not advertise the tools capability",
        "tools capability",
    )?;
    Ok(())
}

fn check_protocol_stdio() -> Result<(), String> {
    let stdio = read("botserver/crates/botbasic_ai/src/keywords/mcp_client/protocol_stdio.rs")?;
    require(&stdio, "notifications/initialized", "stdio lifecycle")?;
    require(&stdio, ".write_all(line.as_bytes())", "stdio sends request to stdin")?;
    require(&stdio, "read_response", "stdio reads correlated response")?;
    require(&stdio, "parse_tools_list", "stdio pagination")?;
    require(&stdio, "parse_tool_result", "stdio tool result")?;
    require(&stdio, "MCP stdio response timed out", "stdio timeout")?;
    Ok(())
}

fn check_bridge() -> Result<(), String> {
    let bridge = read("botserver/crates/botvibe/src/mcp_bridge.rs")?;
    let support = read("botserver/crates/botvibe/src/mcp_bridge_support.rs")?;
    require(&bridge, "project_bot_id", "project -> bot mapping")?;
    require(&bridge, "\"bot_id\"", "payload bot mapping")?;
    require(&bridge, "mcp_discovery::snapshot", "shared discovery snapshot")?;
    require(&bridge, "mcp_discovery::probe_and_record", "shared verified discovery")?;
    require(&bridge, "discover_tools", "MCP schema discovery")?;
    require(&bridge, "invoke_tool_remote", "MCP tool invocation")?;
    require(&bridge, "ToolSource::Mcp", "remote source distinction")?;
    require(&bridge, "McpCsvLoader::new", "per-bot mcp.csv scoping")?;
    reject(&bridge, ".register(", "remote tools never enter global registry")?;
    require(&support, "MCP_TOOL_PREFIX: &str = \"mcp/\"", "remote name prefix")?;
    require(&support, "used_canonical.contains", "canonical collision check")?;
    require(&support, "used_wire.contains", "wire collision check")?;
    require(&support, "validate_schema_arguments", "remote argument validation")?;
    Ok(())
}

fn check_agent_loop() -> Result<(), String> {
    let request = read("botserver/crates/botvibe/src/agent_loop/llm_request.rs")?;
    let calls = read("botserver/crates/botvibe/src/agent_loop/llm_tool_calls.rs")?;
    let scoped = read("botserver/crates/botvibe/src/tool_executor/scoped.rs")?;
    require(&request, "list_tools_for_use_case_scoped", "agent request gets project tools")?;
    require(&calls, "validate_arguments_scoped", "scoped validation")?;
    require(&calls, "execute_scoped", "scoped execution")?;
    require(&calls, "retry_allowed", "remote retry gate")?;
    require(
        &calls,
        "!crate::mcp_bridge::is_remote_tool_name(&tool_call.tool_name)",
        "no remote retries",
    )?;
    require(&scoped, "list_tools_scoped", "scoped discovery")?;
    require(&scoped, "execute_scoped", "scoped executor")?;
    require(&scoped, "is_remote_tool_name", "remote dispatch branch")?;
    reject(&scoped, ".register(", "no global MCP registration in scoped executor")?;
    reject(&scoped, "tools.insert", "no global MCP registration in scoped executor")?;
    Ok(())
}

fn check_discovery_and_ui() -> Result<(), String> {
    let capabilities = read("botserver/crates/botvibe/src/capability_registry.rs")?;
    let scoped_api = read("botserver/crates/botvibe/src/api/tool_capabilities.rs")?;
    let tools_api = read("botserver/crates/botvibe/src/api/tools.rs")?;
    let graph = read("botui/ui/suite/vibe/graph/02_graph_data.js")?;
    require(&capabilities, "ToolSource::Mcp", "capabilities separate remote sources")?;
    require(&capabilities, "format!(\"MCP: {server}\")", "per-server capability title")?;
    require(&capabilities, "format!(\"mcp/{server}/{use_case}\")", "per-server capability id")?;
    require(&scoped_api, "ScopedToolsQuery", "project query on capabilities")?;
    require(&scoped_api, "list_tools_scoped", "scoped capabilities list")?;
    require(&scoped_api, "project_id.as_deref()", "project scope forwarded")?;
    require(&tools_api, "list_tools_scoped", "scoped REST tools list")?;
    require(&graph, "?project_id=", "UI sends selected project")?;
    require(&graph, "_capabilitiesSeq", "UI ignores stale project responses")?;
    Ok(())
}

fn run() -> Result<(), String> {
    check_protocol_http()?;
    check_protocol_stdio()?;
    check_bridge()?;
    check_agent_loop()?;
    check_discovery_and_ui()?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => {
            println!("check-vibe-mcp-bridge: OK");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("check-vibe-mcp-bridge: FAIL: {error}");
            ExitCode::FAILURE
        }
    }
}
