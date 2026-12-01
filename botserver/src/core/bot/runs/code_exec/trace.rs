//! The auditable trace of one code execution (#3097, TS-11).
//!
//! Only the final result of a program reaches the conversation. Everything the
//! loop did — the code, every tool call, its arguments redacted, a summary of
//! what came back, how long it took and on which backend — is recorded here
//! and appended to the run timeline, one frame per call plus one summary
//! frame. The shape follows the sandbox ledger of #3093: a `TOOL_CALL_RESULT`
//! event on the existing `run_events` log, sequenced by the same `botevents`
//! pipeline the chat turns use, so the thread counter stays single-owner and a
//! run card, the timeline and the grants ledger can never disagree.
//!
//! Arguments are redacted *before* the frame is built: a value whose key names
//! a credential is replaced, long values are clipped and the shared pipeline
//! redactor runs again over the whole payload on append. Redaction is
//! defense in depth — the model can still ask for a value it should not see,
//! so the trace never carries one.

use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use botevents::{Envelope, EventPipeline, EventSource, EventType, PendingEvent};

use crate::core::sandbox::clip;

/// Identity of the summary frame of one code execution.
pub const CODE_EXEC_EVENT: &str = "gb.code_exec";
/// Identity of the per-tool-call frames inside one code execution.
pub const CODE_EXEC_CALL_EVENT: &str = "gb.code_exec.call";

/// Longest value kept for one redacted argument.
const MAX_ARG_CHARS: usize = 512;

/// Deepest nesting level redaction walks into.
const MAX_ARG_DEPTH: usize = 6;

/// What one tool call inside the sandbox did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallOutcome {
    /// The call ran and exited 0.
    Ok,
    /// The call ran and failed, or the backend could not run it.
    Failed,
    /// The call never reached a backend: no consent grant, or the guard.
    Refused,
}

impl CallOutcome {
    /// The stable machine name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::Refused => "refused",
        }
    }

    /// The run-event vocabulary: `ok`, `error` or `denied`.
    pub fn ledger_status(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "error",
            Self::Refused => "denied",
        }
    }
}

/// What one whole code execution did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeStatus {
    /// Every call ran and exited 0.
    Completed,
    /// At least one call failed.
    Failed,
    /// No call ran: the session had no grant for it.
    Refused,
    /// The sandbox backend could not run the program.
    Unavailable,
    /// The wall-clock budget of a call expired.
    TimedOut,
    /// The run's cost cap stopped the program mid-way.
    Stopped,
}

impl CodeStatus {
    /// The stable machine name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Refused => "refused",
            Self::Unavailable => "unavailable",
            Self::TimedOut => "timed_out",
            Self::Stopped => "stopped",
        }
    }

    /// The run-event vocabulary.
    pub fn ledger_status(self) -> &'static str {
        match self {
            Self::Completed => "ok",
            Self::Failed | Self::Unavailable => "error",
            Self::Refused => "denied",
            Self::TimedOut | Self::Stopped => "timeout",
        }
    }
}

/// One tool call of one execution, as the trace records it.
#[derive(Debug, Clone, PartialEq)]
pub struct CallRecord {
    /// `{step_id}/call{index}`, so a step that ran twice keeps both frames.
    pub call_id: String,
    pub tool: String,
    /// Arguments already redacted.
    pub args: Value,
    pub status: CallOutcome,
    /// One-line summary of what came back, clipped.
    pub summary: String,
    /// The refusal text, identical to the guard's and to the consent gate's.
    pub refusal: Option<String>,
    /// Sanitized detail for a call that could not run.
    pub message: Option<String>,
    pub duration_ms: u64,
}

/// The whole trace of one execution: the code, every call, the totals.
#[derive(Debug, Clone, PartialEq)]
pub struct CodeTrace {
    pub step_id: String,
    pub language: String,
    /// The program as the model emitted it, or the rendered listing.
    pub code: String,
    pub status: CodeStatus,
    pub calls: Vec<CallRecord>,
    pub duration_ms: u64,
    /// Sandbox wall time of every call, the VM-seconds the run is charged.
    pub vm_seconds: u64,
    pub refusal: Option<String>,
    pub message: Option<String>,
}

/// Counts the calls by outcome: `(ok, failed, refused)`.
#[must_use]
pub fn code_trace_counts(calls: &[CallRecord]) -> (usize, usize, usize) {
    let mut ok = 0_usize;
    let mut failed = 0_usize;
    let mut refused = 0_usize;
    for call in calls {
        match call.status {
            CallOutcome::Ok => ok += 1,
            CallOutcome::Failed => failed += 1,
            CallOutcome::Refused => refused += 1,
        }
    }
    (ok, failed, refused)
}

impl CodeTrace {
    /// Counts of the calls by outcome, for the summary and the run detail.
    #[must_use]
    pub fn counts(&self) -> (usize, usize, usize) {
        code_trace_counts(&self.calls)
    }

    /// The run-detail and ledger payload: every captured field.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let (ok, failed, refused) = self.counts();
        json!({
            "step_id": self.step_id,
            "event": CODE_EXEC_EVENT,
            "language": self.language,
            "code": self.code,
            "status": self.status.as_str(),
            "calls": self.calls.iter().map(call_detail).collect::<Vec<_>>(),
            "calls_ok": ok,
            "calls_failed": failed,
            "calls_refused": refused,
            "duration_ms": self.duration_ms,
            "vm_seconds": self.vm_seconds,
            "refusal": self.refusal,
            "message": self.message,
        })
    }
}

/// True when a key names a credential: its value is replaced, never traced.
fn is_sensitive(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    const MARKERS: [&str; 8] = [
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "signature",
        "cookie",
        "authorization",
    ];
    MARKERS.iter().any(|marker| lower.contains(marker))
        || lower == "key"
        || lower.ends_with("_key")
        || lower.ends_with("-key")
        || lower.ends_with("apikey")
}

/// The replacement a sensitive value is traced as.
fn redacted() -> Value {
    Value::String("[redacted]".to_string())
}

/// Clips one string value to the bound the trace keeps.
fn clip_arg(text: &str) -> Value {
    Value::String(clip(text).chars().take(MAX_ARG_CHARS).collect::<String>())
}

/// Redacts one value: sensitive keys are replaced, strings are clipped.
fn redact_at(value: &Value, depth: usize) -> Value {
    if depth > MAX_ARG_DEPTH {
        return Value::String("[...]".to_string());
    }
    match value {
        Value::String(text) => clip_arg(text),
        Value::Array(entries) => Value::Array(
            entries
                .iter()
                .map(|entry| redact_at(entry, depth + 1))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, entry)| {
                    let redacted = if is_sensitive(key) {
                        redacted()
                    } else {
                        redact_at(entry, depth + 1)
                    };
                    (key.clone(), redacted)
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Redacts every argument of one tool call before it is traced or returned.
#[must_use]
pub fn redact_args(args: &Value) -> Value {
    redact_at(args, 0)
}

/// The run-detail and ledger payload of one call.
#[must_use]
pub fn call_detail(record: &CallRecord) -> Value {
    json!({
        "call_id": record.call_id,
        "tool": record.tool,
        "args": record.args,
        "status": record.status.as_str(),
        "summary": record.summary,
        "refusal": record.refusal,
        "message": record.message,
        "duration_ms": record.duration_ms,
    })
}

/// Builds the frame of one tool call inside a code execution.
#[must_use]
pub fn pending_call(thread_id: &str, run_id: &str, record: &CallRecord) -> PendingEvent {
    let data = json!({
        "call_id": record.call_id,
        "status": record.status.ledger_status(),
        "event": CODE_EXEC_CALL_EVENT,
        "result": call_detail(record),
    });
    PendingEvent::new(
        thread_id,
        run_id,
        EventSource::Tool,
        EventType::ToolCallResult,
        data,
    )
    .with_parent(None)
}

/// Builds the summary frame of one code execution.
#[must_use]
pub fn pending_trace(thread_id: &str, run_id: &str, trace: &CodeTrace) -> PendingEvent {
    let data = json!({
        "call_id": trace.step_id,
        "status": trace.status.ledger_status(),
        "event": CODE_EXEC_EVENT,
        "result": trace.to_json(),
    });
    PendingEvent::new(
        thread_id,
        run_id,
        EventSource::Tool,
        EventType::ToolCallResult,
        data,
    )
    .with_parent(None)
}

/// Appends one refused or failed code execution that produced no call frame.
///
/// A program that never reaches the sandbox still owes the timeline a frame:
/// the refusal, the sanitized cause and the code that was refused.
pub fn pending_empty(
    thread_id: &str,
    run_id: &str,
    step_id: &str,
    code: &str,
    status: CodeStatus,
    detail: Option<&str>,
) -> PendingEvent {
    let data = json!({
        "call_id": step_id,
        "status": status.ledger_status(),
        "event": CODE_EXEC_EVENT,
        "result": {
            "step_id": step_id,
            "code": code,
            "status": status.as_str(),
            "calls": [],
            "duration_ms": 0,
            "vm_seconds": 0,
            "refusal": detail,
            "message": detail,
        },
    });
    PendingEvent::new(
        thread_id,
        run_id,
        EventSource::Tool,
        EventType::ToolCallResult,
        data,
    )
    .with_parent(None)
}

/// Appends one frame through the caller's pipeline and the shared run store.
///
/// Returns the pipeline's reason when the frame is rejected, so the caller can
/// report it instead of losing a step silently.
fn append(
    conn: &mut PgConnection,
    pipeline: &EventPipeline,
    event: PendingEvent,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    org_id: Option<Uuid>,
) -> Result<Envelope, String> {
    let envelope = pipeline
        .prepare(event)
        .map_err(|error| format!("{CODE_EXEC_EVENT} rejected: {error}"))?;
    crate::core::bot::runs::store::append(conn, &envelope, bot_id, user_id, org_id)?;
    Ok(envelope)
}

/// Appends the frame of one tool call inside a code execution.
pub fn append_call(
    conn: &mut PgConnection,
    pipeline: &EventPipeline,
    thread_id: &str,
    run_id: &str,
    record: &CallRecord,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    org_id: Option<Uuid>,
) -> Result<Envelope, String> {
    append(
        conn,
        pipeline,
        pending_call(thread_id, run_id, record),
        bot_id,
        user_id,
        org_id,
    )
}

/// Appends the summary frame of one code execution.
pub fn append_trace(
    conn: &mut PgConnection,
    pipeline: &EventPipeline,
    thread_id: &str,
    run_id: &str,
    trace: &CodeTrace,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    org_id: Option<Uuid>,
) -> Result<Envelope, String> {
    append(
        conn,
        pipeline,
        pending_trace(thread_id, run_id, trace),
        bot_id,
        user_id,
        org_id,
    )
}

/// Appends the frame of a code execution that produced no call at all.
pub fn append_empty(
    conn: &mut PgConnection,
    pipeline: &EventPipeline,
    thread_id: &str,
    run_id: &str,
    step_id: &str,
    code: &str,
    status: CodeStatus,
    detail: Option<&str>,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    org_id: Option<Uuid>,
) -> Result<Envelope, String> {
    append(
        conn,
        pipeline,
        pending_empty(thread_id, run_id, step_id, code, status, detail),
        bot_id,
        user_id,
        org_id,
    )
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
