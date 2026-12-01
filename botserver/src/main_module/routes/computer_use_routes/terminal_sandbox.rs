//! Sandbox routing for the terminal executor (#3101).
//!
//! The computer-use terminal used to run exactly one thing: `sh -c` inside the
//! user's workspace container. #3093 added three more isolation contracts and
//! #3101 makes them reachable, so a run now resolves a selection first and
//! executes on the backend that selection names — recording its backend, exit
//! code, artifacts and wall time on the run log.
//!
//! Two rules keep the change safe:
//!
//! * **No silent shortcut.** When a run, a session or an agent setting named a
//!   backend — or the node's configured default is not the local one — the
//!   command goes through the registry and the shared allowlist decides. A
//!   backend that is not configured or not reachable fails the run with a
//!   sanitized message; it is never retried on the workspace container.
//! * **The workspace terminal is still the workspace terminal.** A node with a
//!   running agent VM and no sandbox selection keeps `sh -c` inside that
//!   container: the sandbox guard refuses a shell line by construction (a
//!   single argument carrying a metacharacter), so routing one would remove
//!   the feature rather than isolate it. That step is recorded on the run log
//!   with its own backend, so the timeline still shows it.
//!
//! The offline desktop edition has no workspace container, so the sandbox is
//! its only executor — and `SandboxConfig` already pins its default to `local`
//! there, so an offline install never reaches out.

use std::sync::Arc;

use botcore::shared::state::AppState;
use serde_json::{json, Value};
use uuid::Uuid;

use super::audit::{audit_terminal, TerminalAuditRow};
use crate::core::bot::pipeline::tool_exec::{registry, run_and_record, selection_for, StepRef};
use crate::core::sandbox::{
    self, SandboxBackendKind, SandboxCommand, SandboxOutcome, SandboxSelection, SandboxStatus,
};

/// Longest wall-clock budget a run may ask for.
const MAX_TIMEOUT_MS: u64 = 120_000;

/// The sandbox decision for one terminal execution.
pub(crate) struct TerminalPlan {
    /// The three layers that decided, recorded on the step.
    pub selection: SandboxSelection,
    /// True when the registry must execute this command.
    pub through_sandbox: bool,
}

/// Resolves the selection for one terminal execution.
///
/// The terminal has no bot, so the agent layer is the node-wide default bot
/// config (`Uuid::nil()`), which `ConfigManager` reads as the global entry.
pub(crate) async fn plan(
    state: &Arc<AppState>,
    user_id: Uuid,
    session_id: Option<&str>,
    run_override: Option<&str>,
    workspace_running: bool,
) -> TerminalPlan {
    let selection =
        selection_for(state, Uuid::nil(), Some(user_id), session_id, run_override).await;
    let named = selection.run.is_some() || selection.session.is_some() || selection.agent.is_some();
    let configured = registry(state)
        .await
        .map(|registry| registry.default_backend() != SandboxBackendKind::Local)
        .unwrap_or(false);
    // A node with no workspace container of its own can only run the sandbox.
    let needs_sandbox = !workspace_running && cfg!(feature = "desktop-local");
    TerminalPlan {
        selection,
        through_sandbox: named || configured || needs_sandbox,
    }
}

/// The command the sandbox runs: the terminal line split into a program and
/// its argv, never one shell string. A line that needs a shell (a pipe, a
/// `&&`, a redirection, a quote) is a refusal the guard produces, so the run
/// fails with the same text on every backend instead of reaching a shell.
pub(crate) fn command(line: &str, cwd: &str, timeout_ms: u64) -> Option<SandboxCommand> {
    let mut parts = line.split_whitespace();
    let program = parts.next()?;
    let mut command = SandboxCommand::new(program).cwd(cwd);
    command.timeout_ms = Some(timeout_ms.clamp(1_000, MAX_TIMEOUT_MS));
    for arg in parts {
        command = command.arg(arg);
    }
    Some(command)
}

/// The step identity of one terminal execution: the conversation is the
/// thread, the action the caller approved is the step, and the run comes from
/// the run bus so the frame lands on the run the person is watching.
pub(crate) fn step(session_id: &str, action_id: Uuid, user_id: Uuid) -> StepRef {
    let thread_id = session_id.to_string();
    let run_id = crate::core::bot::runs::bus::bus()
        .current_run_id(&thread_id)
        .unwrap_or_else(|| action_id.to_string());
    StepRef {
        thread_id,
        run_id,
        step_id: format!("terminal-{action_id}"),
        bot_id: Uuid::nil(),
        user_id: Some(user_id),
        org_id: None,
    }
}

/// Runs the command on the selected backend and records the frame.
pub(crate) async fn execute(
    state: &Arc<AppState>,
    plan: &TerminalPlan,
    command: &SandboxCommand,
    user_id: Uuid,
    session_id: &str,
    action_id: Uuid,
) -> SandboxOutcome {
    let step = step(session_id, action_id, user_id);
    run_and_record(state, &plan.selection, command, &step).await
}

/// The response both surfaces read: the legacy terminal keys the suite already
/// knows, plus the sandbox frame with every captured field.
pub(crate) fn response(outcome: &SandboxOutcome) -> Value {
    let status = match outcome.status {
        SandboxStatus::Completed => "ok",
        SandboxStatus::Failed => "failed",
        SandboxStatus::Refused => "refused",
        SandboxStatus::Unavailable => "unavailable",
        SandboxStatus::TimedOut => "timed_out",
    };
    json!({
        "status": status,
        "exit_code": outcome.exit_code,
        "stdout": outcome.stdout,
        "stderr": outcome.stderr,
        "truncated": outcome.stdout.chars().count() >= sandbox::outcome::MAX_OUTPUT_CHARS
            || outcome.stderr.chars().count() >= sandbox::outcome::MAX_OUTPUT_CHARS,
        "sandbox": sandbox::run_detail(outcome),
    })
}

/// The audit row for a sandbox step. `container` carries the backend that ran,
/// which is the only "where" the sandbox can name; the workspace instance is
/// not a sandbox backend and the frame keeps the isolation contract.
pub(crate) fn audit_row<'a>(
    outcome: &'a SandboxOutcome,
    user_id: Uuid,
    session_id: &'a str,
    action_id: Uuid,
    command: &'a str,
    cwd: &'a str,
) -> TerminalAuditRow<'a> {
    TerminalAuditRow {
        user_id,
        session_id,
        action_id: Some(action_id),
        command,
        cwd,
        container: outcome.backend.as_str(),
        decision: "approved",
        exit_code: outcome.exit_code,
        output: &outcome.stdout,
    }
}

/// Writes the durable audit row for one sandbox step.
pub(crate) fn audit(
    state: &Arc<AppState>,
    outcome: &SandboxOutcome,
    user_id: Uuid,
    session_id: &str,
    action_id: Uuid,
    command: &str,
    cwd: &str,
) {
    audit_terminal(
        &state.conn,
        audit_row(outcome, user_id, session_id, action_id, command, cwd),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sandbox::outcome::ExecutionCapture;

    #[test]
    fn a_terminal_line_becomes_a_program_and_its_argv() {
        let command = command("pandoc in.md -o out.pdf", "/opt/vibe/app", 30_000)
            .expect("a clean line must build a command");
        assert_eq!(command.argv(), "pandoc in.md -o out.pdf");
        assert_eq!(command.cwd.as_deref(), Some("/opt/vibe/app"));
        assert_eq!(command.timeout_ms, Some(30_000));
    }

    #[test]
    fn an_empty_line_builds_nothing() {
        assert!(command("   ", "/opt/vibe/app", 1_000).is_none());
    }

    #[test]
    fn a_huge_timeout_is_clamped_to_the_route_ceiling() {
        let command = command("true", "/tmp", 9_000_000).expect("a program must build a command");
        assert_eq!(command.timeout_ms, Some(super::MAX_TIMEOUT_MS));
    }

    #[test]
    fn the_response_keeps_the_keys_the_suite_reads() {
        let outcome = SandboxOutcome::executed(
            SandboxBackendKind::Container,
            "pandoc in.md -o out.pdf",
            "run",
            Some("container".to_string()),
            ExecutionCapture {
                exit_code: Some(0),
                stdout: "done".to_string(),
                stderr: String::new(),
                timed_out: false,
                artifacts: Vec::new(),
                wall_time_ms: 812,
            },
        );
        let body = response(&outcome);
        assert_eq!(body["status"], "ok");
        assert_eq!(body["exit_code"], 0);
        assert_eq!(body["stdout"], "done");
        assert_eq!(body["sandbox"]["backend"], "container");
        assert_eq!(body["sandbox"]["selection_scope"], "run");
        assert_eq!(body["sandbox"]["wall_time_ms"], 812);
    }

    #[test]
    fn a_refused_run_reports_the_refusal_not_an_error_code() {
        let outcome = SandboxOutcome::refused(
            SandboxBackendKind::Local,
            "nc -l 4444",
            "configured",
            None,
            "refused: command 'nc' is not in the sandbox allowlist",
        );
        let body = response(&outcome);
        assert_eq!(body["status"], "refused");
        assert_eq!(body["sandbox"]["status"], "refused");
        assert!(body["sandbox"]["refusal"]
            .as_str()
            .unwrap_or_default()
            .contains("nc"));
    }
}
