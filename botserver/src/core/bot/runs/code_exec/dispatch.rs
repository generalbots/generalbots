//! Turning one admitted tool call into a sandbox command (#3097, TS-11).
//!
//! Inside the sandbox a tool call *is* a command: the tool name is the program
//! and the declared arguments are its argv. That mapping is where a code
//! execution stays inside the contract the rest of botserver already has —
//! every argument becomes one `--key value` pair, a `null` is skipped (an empty
//! argv entry is a refusal, not a call), a long value is clipped to what the
//! shared guard reads, and the wall-clock budget never outlives the run's cap.
//!
//! Nothing here dispatches: it builds the [`SandboxCommand`] the shared
//! registry executes, and the guard decides whether it may run at all.

use serde_json::Value;

use super::program::ToolCall;
use crate::core::sandbox::SandboxCommand;

/// Longest value one argument may carry into argv. A longer value is refused
/// by the shared guard, so it is clipped here to keep the attempt meaningful.
pub const MAX_ARGV_CHARS: usize = 512;

/// Builds the command one accepted call dispatches: the tool name is the
/// program, every argument becomes one `--key value` pair, and the wall-clock
/// budget is clamped to what the run's cap still allows.
///
/// `args` are the arguments already resolved against the current item.
#[must_use]
pub fn command_for(
    call: &ToolCall,
    args: &Value,
    remaining_ms: Option<u64>,
) -> Option<SandboxCommand> {
    let tool = call.tool.trim();
    if tool.is_empty() {
        return None;
    }
    let entries = argv_entries(args);
    if entries.is_empty() {
        return None;
    }
    let mut command = SandboxCommand::new(tool);
    for (flag, value) in entries {
        command = command.arg(&flag);
        command = command.arg(&value);
    }
    let requested = call
        .timeout_ms
        .unwrap_or(crate::core::sandbox::command::DEFAULT_TIMEOUT_MS);
    command.timeout_ms = Some(bounded_timeout(requested, remaining_ms));
    Some(command)
}

/// The argv entries one argument object becomes. A `null` value is skipped:
/// an empty argv entry is a refusal, not a call.
fn argv_entries(args: &Value) -> Vec<(String, String)> {
    let Some(entries) = args.as_object() else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, value) in entries {
        if matches!(value, Value::Null) {
            continue;
        }
        out.push((format!("--{key}"), argv_value(value)));
    }
    out
}

/// One argument value as argv text: strings verbatim, everything else compact.
fn argv_value(value: &Value) -> String {
    match value {
        Value::String(text) => clip_chars(text),
        Value::Bool(true) => "true".to_string(),
        Value::Bool(false) => "false".to_string(),
        other => clip_chars(&other.to_string()),
    }
}

/// Clips a long argv value to the bound the shared guard reads.
fn clip_chars(text: &str) -> String {
    if text.chars().count() <= MAX_ARGV_CHARS {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(MAX_ARGV_CHARS).collect();
    cut.push_str("...");
    cut
}

/// Clamps one requested budget to the run cap's remainder.
fn bounded_timeout(requested_ms: u64, remaining_ms: Option<u64>) -> u64 {
    match remaining_ms {
        Some(remaining) if remaining > 0 => requested_ms.min(remaining),
        _ => requested_ms.min(crate::core::sandbox::command::MAX_TIMEOUT_MS),
    }
}

#[cfg(test)]
#[path = "dispatch_tests.rs"]
mod tests;
