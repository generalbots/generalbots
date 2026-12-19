//! Offline Rust contract for #4334/#4337: the Vibe MCP surface must derive
//! tools through the selected project's scoped registry (including verified
//! external MCP tools from #4345) and dispatch through the scoped executor.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: must not contain `{needle}`");
}

#[test]
fn mcp_discovery_is_project_scoped_and_marks_remote_sources() {
    let source = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    assert_contains(
        &source,
        "resolve_query_project(api, user, query)",
        "tools/list validates the requested project",
    );
    assert_contains(
        &source,
        "list_tools_for_use_case_scoped(api.state.db_pool(), project_id.as_deref(), use_case)",
        "tools/list uses the project-scoped registry",
    );
    assert_contains(
        &source,
        "\"vibe/source\": &descriptor.schema.source",
        "discovery distinguishes local and external MCP sources",
    );
    assert_absent(
        &source,
        ".registry()",
        "MCP discovery and call must not bypass the scoped executor",
    );
}

#[test]
fn mcp_calls_validate_and_execute_with_project_scope() {
    let source = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    assert_contains(
        &source,
        "list_tools_scoped(api.state.db_pool(), project_id.as_deref())",
        "tools/call resolves the scoped descriptor",
    );
    assert_contains(
        &source,
        "validate_arguments_scoped(",
        "tools/call validates remote schema and local arguments together",
    );
    assert_contains(
        &source,
        "execute_scoped(",
        "tools/call dispatches through the scoped executor",
    );
    assert_absent(
        &source,
        "get_descriptor(wire_name)",
        "tools/call must not look only in the global registry",
    );
}

#[test]
fn mcp_tool_errors_stay_tool_errors_after_scoped_dispatch() {
    let source = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    let support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");
    assert_contains(&support, "\"isError\": true", "handler failures return tool errors");
    assert_contains(
        &support,
        "\"failure_kind\": failure_kind",
        "handler failures carry a failure kind",
    );
    assert_contains(
        &source,
        "\"handler_failed\"",
        "handler failures keep a distinguishable failure kind",
    );
    assert_contains(
        &source,
        "\"missing_result\"",
        "missing results stay distinguishable from success",
    );
}
