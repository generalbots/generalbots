//! One sandbox outcome, as the trace records it (#3097, TS-11).
//!
//! The registry reports the uniform [`SandboxOutcome`]; the trace needs a
//! [`CallRecord`]. This module is that translation, and it is where a status is
//! mapped onto the run-event vocabulary:
//!
//! - a command that ran and exited 0 is `ok`;
//! - a command that ran and failed, or a backend that could not run it, is
//!   `failed` and keeps the sanitized cause;
//! - a command the guard refused never reached a backend: it is a `refusal`
//!   and keeps the guard's own text, so two backends refuse identically.
//!
//! The one-line summary is what a reader sees first: status, backend, exit code
//! and the head of stdout. A captured stream is clipped, never dropped.

use serde_json::Value;

use super::dispatch::MAX_ARGV_CHARS;
use super::trace::{self, CallOutcome, CallRecord};
use crate::core::sandbox::{SandboxOutcome, SandboxStatus};

/// Turns one sandbox outcome into the trace record of its call.
#[must_use]
pub fn record_for(call_id: &str, tool: &str, args: &Value, outcome: &SandboxOutcome) -> CallRecord {
    let (status, refusal, message) = match outcome.status {
        SandboxStatus::Completed => (CallOutcome::Ok, None, None),
        SandboxStatus::Refused => (CallOutcome::Refused, outcome.refusal.clone(), None),
        SandboxStatus::Failed | SandboxStatus::Unavailable | SandboxStatus::TimedOut => {
            (CallOutcome::Failed, None, outcome.message.clone())
        }
    };
    CallRecord {
        call_id: call_id.to_string(),
        tool: tool.to_string(),
        args: trace::redact_args(args),
        status,
        summary: outcome_summary(outcome),
        refusal,
        message,
        duration_ms: outcome.wall_time_ms,
    }
}

/// One line describing what came back: status, backend and the head of stdout.
fn outcome_summary(outcome: &SandboxOutcome) -> String {
    let mut line = format!(
        "sandbox {} on {} ({})",
        outcome.status.as_str(),
        outcome.backend.as_str(),
        outcome.selection_scope
    );
    if let Some(exit_code) = outcome.exit_code {
        line.push_str(&format!(" · exit {exit_code}"));
    }
    if let Some(refusal) = &outcome.refusal {
        line.push_str(&format!(" · {refusal}"));
    }
    if let Some(message) = &outcome.message {
        line.push_str(&format!(" · {message}"));
    }
    let head = first_line(&outcome.stdout);
    if !head.is_empty() {
        line.push_str(&format!(" · {head}"));
    }
    for artifact in &outcome.artifacts {
        line.push_str(&format!(
            " · artifact {} ({} bytes)",
            artifact.path, artifact.size_bytes
        ));
    }
    line
}

/// The first line of a captured stream, clipped.
fn first_line(text: &str) -> String {
    let head = text.lines().next().unwrap_or("").trim();
    if head.chars().count() <= MAX_ARGV_CHARS {
        return head.to_string();
    }
    let mut cut: String = head.chars().take(MAX_ARGV_CHARS).collect();
    cut.push_str("...");
    cut
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
