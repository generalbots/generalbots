//! The sandbox execution path of the run pipeline (#3101).
//!
//! One entry point, [`run_and_record`]: it resolves nothing — the caller hands
//! it the selection [`sandbox_settings::selection_for`] built — executes the
//! command on the selected backend and appends the sandbox frame to the run
//! log through the SAME `botevents` pipeline the chat turns use. A second
//! pipeline would mint duplicate sequence numbers and silently drop timeline
//! frames, so this module never builds one.
//!
//! Two invariants from #3093 hold here unchanged:
//!
//! * the shared guard runs before any dispatch, so a non-allowlisted command is
//!   refused identically whatever backend was selected — including backends
//!   that are not reachable;
//! * a selected backend that is not configured or not reachable fails the run
//!   with a sanitized message. Nothing is retried on the local backend.
//!
//! The registry lives in the process ([`registry`]), built once at boot from
//! the environment and shared through `AppState`; this file never constructs a
//! second one.

use std::sync::Arc;

use botcore::shared::state::AppState;
use serde_json::Value;
use uuid::Uuid;

use super::super::types::SessionIdentity;
use super::sandbox_settings;
use crate::core::sandbox::selection::SCOPE_CONFIGURED;
use crate::core::sandbox::{
    self, SandboxBackendKind, SandboxCommand, SandboxOutcome, SandboxRegistry, SandboxSelection,
};

/// Which run a sandbox step belongs to. `step_id` becomes the tool-call id, so
/// a step that switched backend mid-run keeps its own frame and the timeline
/// stays complete.
#[derive(Debug, Clone)]
pub struct StepRef {
    pub thread_id: String,
    pub run_id: String,
    pub step_id: String,
    pub bot_id: Uuid,
    pub user_id: Option<Uuid>,
    pub org_id: Option<Uuid>,
}

/// The tool name a model calls to run a command on the sandbox.
pub const TOOL: &str = "sandbox_exec";

/// True when the model's tool call names the sandbox.
pub fn is_sandbox_tool(name: &str) -> bool {
    name == TOOL
}

/// The registry this node built at boot, shared through `AppState`.
///
/// `None` means the node never built one, which is a wiring failure: every
/// sandbox run then fails instead of quietly running somewhere else.
pub async fn registry(state: &Arc<AppState>) -> Option<Arc<SandboxRegistry>> {
    state.extensions.get::<SandboxRegistry>().await
}

/// Runs one command on the selected backend and appends its frame to the run
/// log. The returned outcome is the uniform one: executed, refused, unavailable
/// or timed out all carry the same fields.
pub async fn run_and_record(
    state: &Arc<AppState>,
    selection: &SandboxSelection,
    command: &SandboxCommand,
    step: &StepRef,
) -> SandboxOutcome {
    let Some(registry) = registry(state).await else {
        log::error!("the sandbox registry is missing from AppState; every sandbox run fails");
        let outcome = SandboxOutcome::unavailable(
            SandboxBackendKind::Local,
            &command.argv(),
            SCOPE_CONFIGURED,
            selection.requested(),
            "this node did not build a sandbox registry",
        );
        record(state, &outcome, step).await;
        return outcome;
    };
    let outcome = registry.execute(selection, command).await;
    record(state, &outcome, step).await;
    outcome
}

/// Appends one sandbox frame to the run log.
///
/// A rejected frame or an unavailable pool is logged and the run continues:
/// losing a ledger row must not lose the command's result, and the sanitizer
/// has already kept secrets out of the payload.
async fn record(state: &Arc<AppState>, outcome: &SandboxOutcome, step: &StepRef) {
    let Ok(mut conn) = state.conn.get() else {
        log::warn!("sandbox frame not appended: database pool unavailable");
        return;
    };
    if let Err(error) = sandbox::append_to_run_log(
        &mut conn,
        crate::core::bot::pipeline::event_sink::pipeline(),
        &step.thread_id,
        &step.run_id,
        &step.step_id,
        outcome,
        step.bot_id,
        step.user_id,
        step.org_id,
    ) {
        log::warn!("sandbox frame not appended: {error}");
    }
}

/// Reads the command a tool call asked for out of its arguments.
///
/// The program travels as the argv head, never as one shell string: an argument
/// carrying a shell metacharacter is what the guard refuses, so a command that
/// needs a shell is a refusal, not a hole.
pub fn command_from_args(args: &Value) -> Option<SandboxCommand> {
    let program = args
        .get("program")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if program.is_empty() {
        return None;
    }
    let mut command = SandboxCommand::new(&program);
    let arg_items = args
        .get("args")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
        .unwrap_or_else(Vec::new);
    for arg in arg_items {
        command = command.arg(arg);
    }
    if let Some(cwd) = args.get("cwd").and_then(Value::as_str) {
        command = command.cwd(cwd);
    }
    if let Some(timeout_ms) = args.get("timeout_ms").and_then(Value::as_u64) {
        command.timeout_ms = Some(timeout_ms);
    }
    let artifact_items = args
        .get("artifacts")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
        .unwrap_or_else(Vec::new);
    for artifact in artifact_items {
        command = command.artifact(artifact);
    }
    Some(command)
}

/// The per-run override a tool call carries, winning over every stored setting.
pub fn run_override_from_args(args: &Value) -> Option<&str> {
    args.get("sandbox_backend").and_then(Value::as_str)
}

/// The step identity of one sandbox run: the session is the thread, the run
/// comes from the run bus and the step is a fresh tool-call id.
fn step_for(identity: &SessionIdentity<'_>) -> StepRef {
    let thread_id = identity.session_id.to_string();
    let run_id = crate::core::bot::runs::bus::bus()
        .current_run_id(&thread_id)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    StepRef {
        thread_id,
        run_id,
        step_id: format!("sandbox-{}", Uuid::new_v4()),
        bot_id: identity.bot_uuid,
        user_id: Some(identity.user_id),
        org_id: botcoresession::org_id_for_bot(&identity.state.conn, identity.bot_uuid),
    }
}

/// `sandbox_exec`: runs one command on the selected sandbox backend and reports
/// the uniform outcome to both the model and the person.
pub async fn run_tool(identity: &SessionIdentity<'_>, args: &str) -> String {
    let parsed: Value = match crate::core::bot::pipeline::native_args::parse_args(args) {
        Ok(value) => value,
        Err(error) => {
            crate::core::bot::pipeline::native_tools::tell_model(
                identity.session_id,
                &format!("Could not read the sandbox request: {error}"),
            );
            return String::new();
        }
    };
    let Some(command) = command_from_args(&parsed) else {
        crate::core::bot::pipeline::native_tools::tell_model(
            identity.session_id,
            "sandbox_exec requires a `program`.",
        );
        return String::new();
    };
    let SessionIdentity {
        state,
        bot_uuid,
        session_id,
        user_id,
        ..
    } = *identity;
    let selection = sandbox_settings::selection_for(
        state,
        bot_uuid,
        Some(user_id),
        Some(&session_id.to_string()),
        run_override_from_args(&parsed),
    )
    .await;
    let step = step_for(identity);
    let outcome = run_and_record(state, &selection, &command, &step).await;
    let summary = summary(&outcome);
    crate::core::bot::pipeline::native_tools::send(identity, &summary).await;
    summary
}

/// What both the model and the person read: the backend that ran, what came
/// back, and — when it did not run — the refusal or the sanitized cause.
fn summary(outcome: &SandboxOutcome) -> String {
    let head = format!(
        "sandbox {} on {} ({})",
        outcome.status.as_str(),
        outcome.backend.as_str(),
        outcome.selection_scope
    );
    let body = match outcome.status {
        crate::core::sandbox::SandboxStatus::Refused => {
            outcome.refusal.clone().unwrap_or_else(String::new)
        }
        crate::core::sandbox::SandboxStatus::Unavailable => {
            outcome.message.clone().unwrap_or_else(String::new)
        }
        _ => {
            let mut body = String::new();
            if let Some(exit_code) = outcome.exit_code {
                body.push_str(&format!("exit {exit_code}"));
            }
            if !outcome.stdout.is_empty() {
                body.push_str(&format!(
                    "{}{}",
                    if body.is_empty() { "" } else { " · " },
                    outcome.stdout.trim()
                ));
            }
            if !outcome.stderr.is_empty() {
                body.push_str(&format!(
                    "{}stderr: {}",
                    if body.is_empty() { "" } else { " · " },
                    outcome.stderr.trim()
                ));
            }
            for artifact in &outcome.artifacts {
                body.push_str(&format!(
                    "{}artifact {} ({} bytes)",
                    if body.is_empty() { "" } else { " · " },
                    artifact.path,
                    artifact.size_bytes
                ));
            }
            body
        }
    };
    if body.is_empty() {
        head
    } else {
        format!("{head}: {body}")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{TOOL, command_from_args, is_sandbox_tool, run_override_from_args};

    #[test]
    fn a_program_and_argv_become_one_command() {
        let command = command_from_args(&json!({
            "program": "pandoc",
            "args": ["in.md", "-o", "out.pdf"],
            "timeout_ms": 5_000,
            "artifacts": ["out.pdf"],
        }))
        .expect("a program and argv must build a command");
        assert_eq!(command.argv(), "pandoc in.md -o out.pdf");
        assert_eq!(command.timeout_ms, Some(5_000));
        assert_eq!(command.artifacts, vec!["out.pdf".to_string()]);
    }

    #[test]
    fn a_call_without_a_program_is_refused_before_any_backend() {
        assert!(command_from_args(&json!({ "args": ["x"] })).is_none());
        assert!(command_from_args(&json!({ "program": "   " })).is_none());
    }

    #[test]
    fn the_run_override_travels_in_the_arguments() {
        assert_eq!(
            run_override_from_args(&json!({ "program": "true", "sandbox_backend": "container" })),
            Some("container")
        );
        assert_eq!(run_override_from_args(&json!({ "program": "true" })), None);
    }

    #[test]
    fn only_the_sandbox_tool_name_is_dispatched_here() {
        assert!(is_sandbox_tool(TOOL));
        assert!(!is_sandbox_tool("terminal_run"));
    }

    /// #3101 / acceptance 6 — the offline desktop edition must never reach out:
    /// `SandboxConfig` ignores an inherited `GB_SANDBOX_BACKEND` there, so the
    /// registry this node builds always defaults to the local backend.
    #[test]
    fn the_offline_desktop_edition_pins_the_default_to_local() {
        if !cfg!(feature = "desktop-local") {
            return;
        }
        let registry = match crate::core::sandbox::SandboxRegistry::from_env() {
            Ok(registry) => registry,
            Err(error) => panic!("a desktop-local node must always build a registry: {error}"),
        };
        assert_eq!(
            registry.default_backend(),
            crate::core::sandbox::SandboxBackendKind::Local
        );
    }
}
