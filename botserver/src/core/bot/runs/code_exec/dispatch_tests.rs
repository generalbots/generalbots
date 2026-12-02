//! Tests for the command one admitted tool call dispatches.

use serde_json::json;

use super::{command_for, MAX_ARGV_CHARS};
use crate::core::bot::runs::code_exec::program::ToolCall;

fn tool_call(tool: &str, args: serde_json::Value) -> ToolCall {
    ToolCall {
        tool: tool.to_string(),
        args,
        timeout_ms: None,
    }
}

#[test]
fn a_command_carries_the_tool_as_its_program_and_the_args_as_argv() {
    let args = json!({
        "url": "https://example.invalid/a1",
        "silent": true,
        "skip": null
    });
    let command = command_for(&tool_call("curl", args.clone()), &args, None)
        .expect("a call with arguments builds a command");
    assert_eq!(command.program, "curl");
    // `serde_json`'s map is ordered, so the argv is deterministic regardless of
    // how the model wrote the object: --silent before --url, and the null
    // `skip` never becomes an empty entry.
    assert_eq!(
        command.argv(),
        "curl --silent true --url https://example.invalid/a1"
    );
    assert_eq!(command.timeout_ms, Some(60_000));
}

#[test]
fn a_call_with_no_argument_or_no_tool_builds_no_command() {
    assert!(command_for(&tool_call("curl", json!({})), &json!({}), None).is_none());
    assert!(command_for(&tool_call("  ", json!({})), &json!({ "url": "x" }), None).is_none());
    assert!(command_for(
        &tool_call("curl", json!("x")),
        &json!("not-an-object"),
        None
    )
    .is_none());
}

#[test]
fn the_wall_clock_budget_is_clamped_to_what_the_run_cap_still_allows() {
    let mut long = tool_call("curl", json!({ "url": "https://example.invalid/a1" }));
    long.timeout_ms = Some(600_000);
    let args = json!({ "url": "u" });
    let command = command_for(&long, &args, Some(5_000)).expect("a command is built");
    assert_eq!(command.timeout_ms, Some(5_000));
    let command = command_for(&long, &args, None).expect("a command is built");
    assert_eq!(command.timeout_ms, Some(600_000));
}

#[test]
fn a_long_value_is_clipped_before_it_becomes_argv() {
    let clipped = super::argv_value(&serde_json::Value::String("x".repeat(20_000)));
    assert_eq!(clipped.chars().count(), MAX_ARGV_CHARS + 3);
    assert_eq!(super::argv_value(&json!(true)), "true");
    assert_eq!(super::argv_value(&json!(12)), "12");
}
