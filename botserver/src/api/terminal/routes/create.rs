use std::sync::Arc;

use axum::extract::State;
use axum::response::IntoResponse;
use axum::{Extension, Json};

use crate::security::auth_api::types::AuthenticatedUser;

use super::super::sanitize_container_cwd;
use super::authz;
#[cfg(feature = "vibe")]
use super::handlers::terminal_reconcile_refusal;
use super::{CreateTerminalRequest, TerminalRouterState};

#[cfg(feature = "agent-vm")]
fn runtime_refusal() -> Option<(String, &'static str)> {
    let runtime = botagent::runtime_state::agent_runtime();
    let state = runtime.state.code();
    runtime.reason.map(|reason| (reason, state))
}

#[cfg(not(feature = "agent-vm"))]
fn runtime_refusal() -> Option<(String, &'static str)> {
    None
}

pub(super) async fn create_terminal(
    State(state): State<Arc<TerminalRouterState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateTerminalRequest>,
) -> impl IntoResponse {
    if let Some((reason, runtime_state)) = runtime_refusal() {
        return (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "agent_runtime_unavailable",
                "runtime_state": runtime_state,
                "message": reason,
            })),
        );
    }
    // The chat workspace IS the user's VM: when the caller does not name a
    // Vibe project VM, attach to their agent container so the terminal opens
    // where the conversation files live.
    #[cfg(feature = "agent-vm")]
    let agent_vm = crate::core::bot::agent_vm_hook::user_vm_name(user.user_id).await;
    #[cfg(not(feature = "agent-vm"))]
    let agent_vm: Option<String> = None;

    let explicit_container = req.container.clone().filter(|c| !c.trim().is_empty());
    let container = explicit_container.or_else(|| agent_vm.clone());
    // SECURITY: a container-less session spawns a PTY on the botserver host
    // itself — any caller could read the whole server filesystem ("terminal
    // exposes server contents" report). Web terminals must run inside a VM
    // container; refuse anything else outright.
    //
    // #1841 — name the actual missing capability instead of letting this end
    // as a generic, sanitized failure: a build without agent-vm has no
    // workspace to attach to, and a build with it still needs the user to
    // start the workspace before the shell exists.
    let container = match container {
        Some(c) => c,
        None => {
            let (error, message) = if cfg!(feature = "agent-vm") {
                (
                    "no_workspace_vm",
                    "No workspace VM is running. Send a message in chat to start your workspace, then reopen the terminal.",
                )
            } else {
                (
                    "agent_vm_unavailable",
                    "Terminal requires the agent VM, which is not available in this build. The desktop edition includes it; otherwise open a project VM terminal instead.",
                )
            };
            return (
                axum::http::StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": error, "message": message })),
            );
        }
    };
    // SECURITY: the caller may attach only to their OWN agent VM or to a
    // `vm_instances` container of a project they can access (viewer+).
    // Arbitrary names (e.g. the server's own `tables`, `vault`, `drive`,
    // `system` containers) would otherwise grant an `incus exec` shell on
    // production infrastructure.
    let is_own_agent_vm = agent_vm.as_deref() == Some(container.as_str());
    if !is_own_agent_vm {
        if let Err(e) = authz::authorize_project_container(&state.pool, user.user_id, &container) {
            botlog::safe_warn!("terminal create forbidden (user {}): {e}", user.user_id);
            return (
                axum::http::StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": e })),
            );
        }
    }
    #[cfg(feature = "vibe")]
    if !is_own_agent_vm {
        match reconcile_terminal_vm(&state.pool, &container) {
            Ok(Some(vm)) => {
                if let Some((status, error, message)) =
                    authz::vm_status_refusal(&vm.status, vm.error.as_deref(), false)
                {
                    return (
                        status,
                        Json(serde_json::json!({ "error": error, "message": message })),
                    );
                }
            }
            Ok(None) => {
                if let Some((status, error, message)) =
                    authz::vm_status_refusal("missing", None, false)
                {
                    return (
                        status,
                        Json(serde_json::json!({ "error": error, "message": message })),
                    );
                }
            }
            Err(error) => return terminal_reconcile_refusal(&error, false),
        }
    }
    let shell = req
        .shell
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "/bin/bash".to_string());
    // A download/preview of conversation files is only useful if the shell
    // starts where they are. When the caller does not name a directory, open
    // the newest conversation folder of the user's own workspace VM.
    let cwd = match req.cwd.as_deref().filter(|c| !c.trim().is_empty()) {
        Some(raw) => sanitize_container_cwd(raw).unwrap_or_else(|| "/opt/vibe/app".to_string()),
        None if is_own_agent_vm => agent_conversation_cwd(&container).await,
        None => "/opt/vibe/app".to_string(),
    };
    // #2729 — bind the PTY to the authenticated user + tenant from the moment
    // it is created. Every later operation is checked against this scope.
    let scope = authz::SessionScope::of(&user);
    let result = state
        .manager
        .create_scoped_session(shell, cwd, Some(container.clone()), scope);
    let (code, body) = match result {
        Ok(session) => (
            axum::http::StatusCode::OK,
            Json(serde_json::json!({
                "id": session.id,
                "shell": session.shell,
                "cwd": session.cwd,
                "container": session.container,
                "transport": if session.container.is_some() && cfg!(target_os = "windows") { "wsl-incus" } else if session.container.is_some() { "incus" } else { "local" },
                "created_at": session.created_at,
                // #2729 — the capability is an unguessable per-session token
                // the client must echo on the WS handshake. Returning it only
                // in this authenticated response keeps it out of other users'
                // hands (the scoped list endpoint returns it to the owner too).
                "capability": session.capability,
                "ws_url": format!(
                    "/api/terminal/ws?id={}&capability={}",
                    session.id, session.capability
                ),
            })),
        ),
        Err(e) => {
            // Keep the raw cause in the operator log (the sanitizer used to
            // collapse it into "internal_error" before the user saw it), and
            // return a fixed, safe category the terminal can explain (#1841).
            log::error!("terminal create failed: {e}");
            #[cfg(feature = "vibe")]
            if !is_own_agent_vm {
                match reconcile_terminal_vm(&state.pool, &container) {
                    Ok(Some(vm)) => {
                        if let Some((status, error, message)) =
                            authz::vm_status_refusal(&vm.status, vm.error.as_deref(), false)
                        {
                            return (
                                status,
                                Json(serde_json::json!({ "error": error, "message": message })),
                            );
                        }
                    }
                    Ok(None) => {
                        if let Some((status, error, message)) =
                            authz::vm_status_refusal("missing", None, false)
                        {
                            return (
                                status,
                                Json(serde_json::json!({ "error": error, "message": message })),
                            );
                        }
                    }
                    Err(error) => return terminal_reconcile_refusal(&error, false),
                }
            }
            let lower = e.to_ascii_lowercase();
            let recover = if is_own_agent_vm {
                "Send a message in Chat to start your workspace, then reopen Terminal."
            } else {
                "Use Run in the Vibe project to start its VM, then reopen Terminal."
            };
            let (status, error, message) = if lower.contains("instance")
                && (lower.contains("not found")
                    || lower.contains("does not exist")
                    || lower.contains("no such"))
            {
                (
                    axum::http::StatusCode::CONFLICT,
                    "vm_not_found",
                    format!("The VM instance was not found. {recover}"),
                )
            } else if lower.contains("incus")
                && (lower.contains("not found")
                    || lower.contains("no such file")
                    || lower.contains("cannot find"))
            {
                (
                    axum::http::StatusCode::SERVICE_UNAVAILABLE,
                    "incus_unavailable",
                    "Terminal needs Incus, but the incus command was not found on this machine.".to_string(),
                )
            } else if lower.contains("stopped") || lower.contains("not running") {
                (
                    axum::http::StatusCode::CONFLICT,
                    "vm_stopped",
                    format!("The VM is stopped. {recover}"),
                )
            } else if lower.contains("permission denied") {
                (
                    axum::http::StatusCode::FORBIDDEN,
                    "terminal_forbidden",
                    "The terminal cannot access the workspace VM. Check the Incus permissions and try again.".to_string(),
                )
            } else {
                (
                    axum::http::StatusCode::SERVICE_UNAVAILABLE,
                    "terminal_unavailable",
                    "The terminal could not start. Check that the workspace VM is running and try again.".to_string(),
                )
            };
            (
                status,
                Json(serde_json::json!({ "error": error, "message": message })),
            )
        }
    };
    (code, body)
}

/// Syncs a project VM row with the provider for terminal create/reconnect.
/// Busy or failed reconciliation is propagated instead of being mistaken for
/// "no project VM" and allowed to attach to a VM that is still changing.
#[cfg(feature = "vibe")]
pub(super) fn reconcile_terminal_vm(
    pool: &botcore::shared::utils::DbPool,
    container: &str,
) -> Result<Option<botvibe::vm_lifecycle::VmInstance>, String> {
    let lifecycle = botvibe::vm_lifecycle::VmLifecycle::new(pool.clone());
    let Some(vm) = lifecycle.find_by_container(container)? else {
        return Ok(None);
    };
    lifecycle.sync_status(vm.id).map(Some)
}

/// Newest conversation folder inside the user's agent container, or the
/// conversations root when the container has none yet.
async fn agent_conversation_cwd(container: &str) -> String {
    const ROOT: &str = "/opt/vibe/conversations";
    let container = container.to_string();
    let found = tokio::task::spawn_blocking(move || -> Option<String> {
        let mut cmd = botlib::security::command_guard::SafeCommand::new("incus").ok()?;
        cmd = cmd.arg("exec").ok()?;
        cmd = cmd.arg(&container).ok()?;
        cmd = cmd.arg("--").ok()?;
        cmd = cmd.arg("sh").ok()?;
        cmd = cmd.arg("-c").ok()?;
        cmd = cmd
            .trusted_shell_script_arg(&format!("ls -dt {ROOT}/*/ 2>/dev/null | head -1"))
            .ok()?;
        let output = cmd.execute().ok()?;
        let path = String::from_utf8_lossy(&output.stdout)
            .trim()
            .trim_end_matches('/')
            .to_string();
        (path.starts_with(ROOT) && path.len() > ROOT.len()).then_some(path)
    })
    .await
    .ok()
    .flatten();
    found.unwrap_or_else(|| ROOT.to_string())
}
