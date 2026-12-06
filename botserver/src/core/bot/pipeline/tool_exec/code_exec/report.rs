//! The structured report one program hands back (#3097, TS-11).
//!
//! The conversation never reads a process's raw stream. Every call becomes one
//! [`CallReport`] with named fields — status, typed code, exit code, duration,
//! the truncation flag and a *bounded* stdout/stderr window — and the program
//! becomes one [`ProgramReport`]. [`ProgramReport::for_model`] serializes that
//! shape, so what the model reads is JSON it can reason over instead of a wall
//! of command output, and [`ProgramReport::headline`] is the one line the person
//! reads in chat.
//!
//! The full 16 000-character window of every step is already on the run
//! timeline (the sandbox ledger appends it), so clipping here loses nothing an
//! operator cannot find.

use serde_json::{json, Map, Value};

use crate::core::sandbox::{SandboxArtifact, SandboxOutcome, SandboxStatus};

use super::plan::MODEL_OUTPUT_CHARS;

/// Longest JSON document the model reads. The follow-up turn hands the model at
/// most 12 000 characters, so the report is compacted below that ceiling
/// instead of being cut in the middle of a JSON string.
pub const MODEL_REPORT_CHARS: usize = 10_000;

/// What one call of a program did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallStatus {
    /// The command ran and exited 0.
    Ok,
    /// The command ran and exited non-zero.
    Failed,
    /// The call never reached a backend: no association, no arguments, or the
    /// shared guard refused it.
    Refused,
    /// The selected backend could not run the command.
    Unavailable,
    /// The wall-clock budget expired; the process tree was killed.
    TimedOut,
    /// The turn's program budget was already spent, so the call never ran.
    Skipped,
}

impl CallStatus {
    /// The stable machine name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::Refused => "refused",
            Self::Unavailable => "unavailable",
            Self::TimedOut => "timed_out",
            Self::Skipped => "skipped",
        }
    }

    /// The typed code the structured report carries.
    pub fn code(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "exit_non_zero",
            Self::Refused => "sandbox_refused",
            Self::Unavailable => "sandbox_unavailable",
            Self::TimedOut => "sandbox_timeout",
            Self::Skipped => "budget_exhausted",
        }
    }
}

/// One call of a program, as the model reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallReport {
    /// Position in the program's dispatch order.
    pub index: usize,
    /// Position of the loop item this call ran for.
    pub item: usize,
    /// The tool the program named.
    pub tool: String,
    pub status: CallStatus,
    /// The typed code: `ok`, `tool_not_associated`, `sandbox_timeout`, …
    pub code: &'static str,
    pub exit: Option<i32>,
    pub duration_ms: u64,
    /// True when a captured stream was cut at the bound the model reads.
    pub truncated: bool,
    pub stdout: String,
    pub stderr: String,
    pub artifacts: Vec<Value>,
    /// Why a refused or unavailable call did not run.
    pub detail: Option<String>,
}

/// Clips one stream to the window the model reads.
fn window(text: &str, budget: usize) -> (String, bool) {
    if text.chars().count() <= budget {
        return (text.to_string(), false);
    }
    let mut cut: String = text.chars().take(budget).collect();
    cut.push_str("...");
    (cut, true)
}

impl CallReport {
    /// One call the sandbox actually answered.
    pub fn from_outcome(
        index: usize,
        item: usize,
        tool: &str,
        outcome: &SandboxOutcome,
        budget: usize,
    ) -> Self {
        let (stdout, cut_out) = window(&outcome.stdout, budget);
        let (stderr, cut_err) = window(&outcome.stderr, budget);
        let status = match outcome.status {
            SandboxStatus::Completed => CallStatus::Ok,
            SandboxStatus::Failed => CallStatus::Failed,
            SandboxStatus::Refused => CallStatus::Refused,
            SandboxStatus::Unavailable => CallStatus::Unavailable,
            SandboxStatus::TimedOut => CallStatus::TimedOut,
        };
        Self {
            index,
            item,
            tool: tool.to_string(),
            status,
            code: status.code(),
            exit: outcome.exit_code,
            duration_ms: outcome.wall_time_ms,
            truncated: outcome.truncated || cut_out || cut_err,
            stdout,
            stderr,
            artifacts: outcome
                .artifacts
                .iter()
                .map(SandboxArtifact::to_json)
                .collect(),
            detail: outcome.refusal.clone().or_else(|| outcome.message.clone()),
        }
    }

    /// One call refused before any backend was contacted.
    pub fn refused(
        index: usize,
        item: usize,
        tool: &str,
        code: &'static str,
        detail: &str,
    ) -> Self {
        Self {
            index,
            item,
            tool: tool.to_string(),
            status: CallStatus::Refused,
            code,
            exit: None,
            duration_ms: 0,
            truncated: false,
            stdout: String::new(),
            stderr: String::new(),
            artifacts: Vec::new(),
            detail: Some(detail.to_string()),
        }
    }

    /// One call whose arguments the sandbox contract cannot turn into argv.
    pub fn invalid_arguments(index: usize, item: usize, tool: &str) -> Self {
        Self::refused(
            index,
            item,
            tool,
            "invalid_arguments",
            "refused: the call carries no arguments the sandbox could run",
        )
    }

    /// One call the program budget did not allow.
    pub fn skipped(index: usize, item: usize, tool: &str, code: &'static str) -> Self {
        Self {
            index,
            item,
            tool: tool.to_string(),
            status: CallStatus::Skipped,
            code,
            exit: None,
            duration_ms: 0,
            truncated: false,
            stdout: String::new(),
            stderr: String::new(),
            artifacts: Vec::new(),
            detail: Some(format!(
                "not run: the program's {code} cap was already reached"
            )),
        }
    }

    /// The run-detail / model shape.
    pub fn to_json(&self) -> Value {
        let mut payload = Map::new();
        payload.insert("index".to_string(), json!(self.index));
        payload.insert("item".to_string(), json!(self.item));
        payload.insert("tool".to_string(), json!(self.tool));
        payload.insert("status".to_string(), json!(self.status.as_str()));
        payload.insert("code".to_string(), json!(self.code));
        payload.insert("exit".to_string(), json!(self.exit));
        payload.insert("duration_ms".to_string(), json!(self.duration_ms));
        payload.insert("truncated".to_string(), json!(self.truncated));
        payload.insert("stdout".to_string(), json!(self.stdout));
        payload.insert("stderr".to_string(), json!(self.stderr));
        payload.insert("artifacts".to_string(), json!(self.artifacts));
        if let Some(detail) = self.detail.as_deref() {
            payload.insert("detail".to_string(), json!(detail));
        }
        Value::Object(payload)
    }
}

/// What one program did, as the model reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramReport {
    /// `completed`, `partial`, `refused`, `stopped` or `timed_out`.
    pub status: &'static str,
    /// The typed program code: the first outcome that was not `ok`.
    pub code: &'static str,
    pub dispatches: usize,
    pub duration_ms: u64,
    pub sandbox_ms: u64,
    pub calls: Vec<CallReport>,
    pub detail: Option<String>,
}

impl ProgramReport {
    /// A program refused before it ran: malformed, oversized or unreadable.
    pub fn invalid(code: &'static str, detail: &str) -> Self {
        Self {
            status: "refused",
            code,
            dispatches: 0,
            duration_ms: 0,
            sandbox_ms: 0,
            calls: Vec::new(),
            detail: Some(detail.to_string()),
        }
    }

    /// The report for a program the loop walked, in dispatch order.
    pub fn from_calls(
        dispatches: usize,
        calls: Vec<CallReport>,
        duration_ms: u64,
        stopped: Option<&'static str>,
    ) -> Self {
        let sandbox_ms = calls
            .iter()
            .fold(0_u64, |total, call| total.saturating_add(call.duration_ms));
        let (status, code) = if calls.is_empty() {
            ("refused", "invalid_program")
        } else if let Some(code) = stopped {
            ("stopped", code)
        } else if calls.iter().all(|call| call.status == CallStatus::Ok) {
            ("completed", "ok")
        } else if calls.iter().all(|call| call.status == CallStatus::Refused) {
            let code = calls.first().map_or("sandbox_refused", |call| call.code);
            ("refused", code)
        } else if calls.iter().any(|call| call.status == CallStatus::TimedOut) {
            ("timed_out", "sandbox_timeout")
        } else {
            let first = calls
                .iter()
                .find(|call| call.status != CallStatus::Ok)
                .map_or("ok", |call| call.code);
            ("partial", first)
        };
        Self {
            status,
            code,
            dispatches,
            duration_ms,
            sandbox_ms,
            calls,
            detail: None,
        }
    }

    /// The structured JSON the model reads: bounded streams, named fields.
    ///
    /// The follow-up turn caps its instruction at 12 000 characters, so the
    /// document must fit or the model would read half a JSON. The first attempt
    /// keeps [`MODEL_OUTPUT_CHARS`] per stream; when that is too long the
    /// windows shrink (and the affected calls are flagged `truncated`) until the
    /// document fits [`MODEL_REPORT_CHARS`]. A call's full output is never lost:
    /// the sandbox ledger already has it on the run timeline.
    pub fn for_model(&self) -> String {
        for window in [MODEL_OUTPUT_CHARS, 200, 40, 0] {
            let text = self.with_window(window).serialize();
            if text.chars().count() <= MODEL_REPORT_CHARS {
                return text;
            }
        }
        self.with_window(0).serialize()
    }

    /// Serializes the report's JSON, logging instead of panicking on failure.
    fn serialize(&self) -> String {
        match serde_json::to_string(&self.to_json()) {
            Ok(text) => text,
            Err(error) => {
                log::warn!("code_exec: the report could not be serialized: {error}");
                String::from("{\"status\":\"partial\",\"code\":\"report_error\"}")
            }
        }
    }

    /// The same report with every stream clipped to `chars`, the affected calls
    /// flagged as truncated.
    fn with_window(&self, chars: usize) -> Self {
        let mut copy = self.clone();
        for call in &mut copy.calls {
            let (stdout, cut_out) = window(&call.stdout, chars);
            let (stderr, cut_err) = window(&call.stderr, chars);
            call.stdout = stdout;
            call.stderr = stderr;
            call.truncated = call.truncated || cut_out || cut_err;
        }
        copy
    }

    /// The run-detail shape.
    pub fn to_json(&self) -> Value {
        let mut payload = Map::new();
        payload.insert("status".to_string(), json!(self.status));
        payload.insert("code".to_string(), json!(self.code));
        payload.insert("dispatches".to_string(), json!(self.dispatches));
        payload.insert("duration_ms".to_string(), json!(self.duration_ms));
        payload.insert("sandbox_ms".to_string(), json!(self.sandbox_ms));
        payload.insert(
            "calls".to_string(),
            Value::Array(self.calls.iter().map(CallReport::to_json).collect()),
        );
        if let Some(detail) = self.detail.as_deref() {
            payload.insert("detail".to_string(), json!(detail));
        }
        Value::Object(payload)
    }

    /// The one line the person reads in chat.
    pub fn headline(&self) -> String {
        let ok = self
            .calls
            .iter()
            .filter(|call| call.status == CallStatus::Ok)
            .count();
        let refused = self
            .calls
            .iter()
            .filter(|call| call.status == CallStatus::Refused)
            .count();
        let failed = self
            .calls
            .iter()
            .filter(|call| {
                matches!(
                    call.status,
                    CallStatus::Failed | CallStatus::Unavailable | CallStatus::TimedOut
                )
            })
            .count();
        let skipped = self
            .calls
            .iter()
            .filter(|call| call.status == CallStatus::Skipped)
            .count();
        let seconds = self.duration_ms as f64 / 1_000.0;
        format!(
            "code_exec {} ({}): {} call(s), {ok} ok, {refused} refused, {failed} failed, \
             {skipped} not run in {seconds:.1}s",
            self.status,
            self.code,
            self.calls.len()
        )
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
