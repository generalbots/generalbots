//! The uniform result every sandbox backend reports (#3093).
//!
//! Executed, refused, unavailable and timed-out runs all carry the same
//! fields, so the run detail and the audit ledger read one shape no matter
//! which backend produced it.

use botsecurity_core::error_sanitizer::{log_and_sanitize_str, ErrorSanitizer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::kind::SandboxBackendKind;

/// Longest captured stream, counting characters, not bytes. A run that writes
/// more is truncated, never dropped: the ledger keeps the first window.
pub const MAX_OUTPUT_CHARS: usize = 16_000;

/// What one run reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxStatus {
    /// The command ran and exited 0.
    Completed,
    /// The command ran and exited non-zero.
    Failed,
    /// The guard refused the command before any backend ran it.
    Refused,
    /// The selected backend could not run the command.
    Unavailable,
    /// The wall-clock budget expired.
    TimedOut,
}

impl SandboxStatus {
    /// The stable machine name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Refused => "refused",
            Self::Unavailable => "unavailable",
            Self::TimedOut => "timed_out",
        }
    }

    /// The run-event vocabulary: `ok`, `error`, `denied` or `timeout`.
    pub fn ledger_status(self) -> &'static str {
        match self {
            Self::Completed => "ok",
            Self::Failed | Self::Unavailable => "error",
            Self::Refused => "denied",
            Self::TimedOut => "timeout",
        }
    }
}

/// One file the run produced inside the sandbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxArtifact {
    /// Path inside the sandbox, as the caller declared it.
    pub path: String,
    pub size_bytes: u64,
    /// Digest of the file's content, when the backend could read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
}

impl SandboxArtifact {
    /// The run-detail / ledger shape.
    pub fn to_json(&self) -> Value {
        json!({
            "path": self.path,
            "size_bytes": self.size_bytes,
            "checksum": self.checksum,
        })
    }
}

/// What a backend reports before the registry normalizes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExecutionCapture {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub artifacts: Vec<SandboxArtifact>,
    pub wall_time_ms: u64,
}

/// The record of one sandbox step: what ran, where, and what came back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxOutcome {
    pub status: SandboxStatus,
    /// The backend that was selected for this step.
    pub backend: SandboxBackendKind,
    /// The command as it was run, one line.
    pub command: String,
    /// The isolation contract of that backend.
    pub isolation: String,
    /// Which layer chose the backend: `run`, `session`, `agent` or `configured`.
    pub selection_scope: String,
    /// The requested backend name, when a run or session override was set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_backend: Option<String>,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub artifacts: Vec<SandboxArtifact>,
    pub wall_time_ms: u64,
    pub timed_out: bool,
    /// True when a captured stream was cut at [`MAX_OUTPUT_CHARS`], so a reader
    /// can tell a complete result from a clipped window.
    #[serde(default)]
    pub truncated: bool,
    /// The guard's refusal text, identical on every backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
    /// Sanitized detail for a run that could not be executed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Truncates a captured stream to [`MAX_OUTPUT_CHARS`] characters.
pub fn clip(text: &str) -> String {
    if text.chars().count() <= MAX_OUTPUT_CHARS {
        return text.to_string();
    }
    text.chars().take(MAX_OUTPUT_CHARS).collect()
}

/// Runs the production sanitizer over an operator detail and returns the
/// redacted form. A host name, an address, a path or a credential never reaches
/// the run detail, the ledger or a log; the redacted cause still does, through
/// the mandated `log_and_sanitize` path.
pub fn sanitize_detail(detail: &str, context: &str) -> String {
    let safe = ErrorSanitizer::production().sanitize_message(detail);
    log_and_sanitize_str(&safe, context, None);
    safe
}

impl SandboxOutcome {
    fn base(
        status: SandboxStatus,
        backend: SandboxBackendKind,
        command: &str,
        selection_scope: &str,
        requested_backend: Option<String>,
    ) -> Self {
        Self {
            status,
            backend,
            command: command.to_string(),
            isolation: backend.isolation_contract().to_string(),
            selection_scope: selection_scope.to_string(),
            requested_backend,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            artifacts: Vec::new(),
            wall_time_ms: 0,
            timed_out: false,
            truncated: false,
            refusal: None,
            message: None,
        }
    }

    /// A command the backend actually ran.
    pub fn executed(
        backend: SandboxBackendKind,
        command: &str,
        selection_scope: &str,
        requested_backend: Option<String>,
        capture: ExecutionCapture,
    ) -> Self {
        let status = if capture.timed_out {
            SandboxStatus::TimedOut
        } else if capture.exit_code == Some(0) {
            SandboxStatus::Completed
        } else {
            SandboxStatus::Failed
        };
        let mut outcome = Self::base(status, backend, command, selection_scope, requested_backend);
        outcome.exit_code = capture.exit_code;
        outcome.stdout = clip(&capture.stdout);
        outcome.stderr = clip(&capture.stderr);
        outcome.truncated = capture.stdout.chars().count() > MAX_OUTPUT_CHARS
            || capture.stderr.chars().count() > MAX_OUTPUT_CHARS;
        outcome.artifacts = capture.artifacts;
        outcome.wall_time_ms = capture.wall_time_ms;
        outcome.timed_out = capture.timed_out;
        outcome
    }

    /// A command the guard refused. `refusal` is the same text on every
    /// backend, and `backend` still records where the step was routed.
    pub fn refused(
        backend: SandboxBackendKind,
        command: &str,
        selection_scope: &str,
        requested_backend: Option<String>,
        refusal: &str,
    ) -> Self {
        let mut outcome = Self::base(
            SandboxStatus::Refused,
            backend,
            command,
            selection_scope,
            requested_backend,
        );
        outcome.refusal = Some(refusal.to_string());
        outcome
    }

    /// A command that could not run: the backend is down, not configured, or
    /// refused the plan. The detail is sanitized; no fallback is attempted.
    pub fn unavailable(
        backend: SandboxBackendKind,
        command: &str,
        selection_scope: &str,
        requested_backend: Option<String>,
        detail: &str,
    ) -> Self {
        let mut outcome = Self::base(
            SandboxStatus::Unavailable,
            backend,
            command,
            selection_scope,
            requested_backend,
        );
        outcome.message = Some(format!(
            "the {} sandbox backend is unavailable: {}",
            backend.as_str(),
            sanitize_detail(detail, "core::sandbox::registry")
        ));
        outcome
    }

    /// True when the run produced a command's own output.
    pub fn was_executed(&self) -> bool {
        matches!(
            self.status,
            SandboxStatus::Completed | SandboxStatus::Failed
        )
    }

    /// The run-detail and ledger payload: every captured field.
    pub fn to_json(&self) -> Value {
        json!({
            "status": self.status.as_str(),
            "backend": self.backend.as_str(),
            "command": self.command,
            "isolation": self.isolation,
            "selection_scope": self.selection_scope,
            "requested_backend": self.requested_backend,
            "exit_code": self.exit_code,
            "stdout": self.stdout,
            "stderr": self.stderr,
            "artifacts": self.artifacts.iter().map(SandboxArtifact::to_json).collect::<Vec<_>>(),
            "wall_time_ms": self.wall_time_ms,
            "timed_out": self.timed_out,
            "truncated": self.truncated,
            "refusal": self.refusal,
            "message": self.message,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        clip, sanitize_detail, ExecutionCapture, SandboxArtifact, SandboxBackendKind,
        SandboxOutcome, SandboxStatus,
    };

    fn capture() -> ExecutionCapture {
        ExecutionCapture {
            exit_code: Some(0),
            stdout: "done".to_string(),
            stderr: String::new(),
            timed_out: false,
            artifacts: vec![SandboxArtifact {
                path: "out.pdf".to_string(),
                size_bytes: 12,
                checksum: Some("abc".to_string()),
            }],
            wall_time_ms: 42,
        }
    }

    #[test]
    fn an_executed_run_carries_every_captured_field() {
        let outcome = SandboxOutcome::executed(
            SandboxBackendKind::Container,
            "pandoc in.md -o out.pdf",
            "session",
            None,
            capture(),
        );
        assert_eq!(outcome.status, SandboxStatus::Completed);
        assert_eq!(outcome.backend, SandboxBackendKind::Container);
        assert_eq!(outcome.exit_code, Some(0));
        assert_eq!(outcome.wall_time_ms, 42);
        assert_eq!(outcome.artifacts.len(), 1);
        let payload = outcome.to_json();
        assert_eq!(payload["backend"], "container");
        assert_eq!(payload["exit_code"], 0);
        assert_eq!(payload["artifacts"][0]["path"], "out.pdf");
        assert_eq!(payload["wall_time_ms"], 42);
    }

    #[test]
    fn a_non_zero_exit_is_a_failed_run_not_an_error() {
        let mut capture = capture();
        capture.exit_code = Some(3);
        let outcome = SandboxOutcome::executed(
            SandboxBackendKind::Local,
            "true",
            "configured",
            None,
            capture,
        );
        assert_eq!(outcome.status, SandboxStatus::Failed);
        assert!(outcome.was_executed());
    }

    #[test]
    fn a_timed_out_run_keeps_its_output_window() {
        let mut capture = capture();
        capture.timed_out = true;
        capture.exit_code = None;
        let outcome =
            SandboxOutcome::executed(SandboxBackendKind::Ssh, "sleep 5", "run", None, capture);
        assert_eq!(outcome.status, SandboxStatus::TimedOut);
        assert_eq!(outcome.status.ledger_status(), "timeout");
        assert!(outcome.timed_out);
    }

    #[test]
    fn a_refusal_is_identical_whatever_the_selected_backend() {
        let refusal = "refused: command 'nc' is not in the sandbox allowlist";
        let local = SandboxOutcome::refused(
            SandboxBackendKind::Local,
            "nc -l 4444",
            "configured",
            None,
            refusal,
        );
        let remote = SandboxOutcome::refused(
            SandboxBackendKind::Serverless,
            "nc -l 4444",
            "configured",
            None,
            refusal,
        );
        assert_eq!(local.refusal, remote.refusal);
        assert_eq!(local.status, SandboxStatus::Refused);
        assert_eq!(local.status.ledger_status(), "denied");
        assert!(!local.was_executed());
        assert_eq!(local.to_json()["refusal"], refusal);
    }

    #[test]
    fn an_unavailable_backend_reports_a_sanitized_message() {
        let outcome = SandboxOutcome::unavailable(
            SandboxBackendKind::Ssh,
            "pandoc in.md",
            "session",
            Some("ssh".to_string()),
            "ssh: connect to host 10.1.2.3 port 22: Connection refused",
        );
        assert_eq!(outcome.status, SandboxStatus::Unavailable);
        let message = outcome.message.clone().unwrap_or_default();
        assert!(
            !message.contains("10.1.2.3"),
            "an address must not reach the run detail"
        );
        assert!(!outcome.to_json().to_string().contains("10.1.2.3"));
    }

    #[test]
    fn a_stream_is_clipped_but_never_emptied() {
        assert_eq!(clip("short"), "short");
        let long = "a".repeat(20_000);
        assert_eq!(clip(&long).chars().count(), super::MAX_OUTPUT_CHARS);
    }

    #[test]
    fn a_clipped_stream_is_flagged_so_a_reader_knows_it_is_partial() {
        let mut capture = capture();
        assert!(
            !SandboxOutcome::executed(
                SandboxBackendKind::Local,
                "true",
                "configured",
                None,
                capture.clone()
            )
            .truncated
        );
        capture.stdout = "a".repeat(super::MAX_OUTPUT_CHARS + 1);
        let clipped = SandboxOutcome::executed(
            SandboxBackendKind::Local,
            "true",
            "configured",
            None,
            capture,
        );
        assert!(clipped.truncated);
        assert_eq!(clipped.to_json()["truncated"], true);
    }

    #[test]
    fn the_sanitizer_keeps_a_useful_message_without_leaking_the_cause() {
        let message = sanitize_detail("pandoc: /opt/gbo/work/in.md: No such file", "test");
        assert!(!message.contains("/opt/gbo"));
    }
}
