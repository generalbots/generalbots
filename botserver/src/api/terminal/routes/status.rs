//! Honest runtime/VM status for the terminal UI.
//!
//! Uses the authenticated middleware principal, so cookie and Bearer callers
//! both reach it without depending on the agent-only Bearer handler.

use std::sync::Arc;

use axum::extract::State;
use axum::{Extension, Json};

use crate::security::auth_api::types::AuthenticatedUser;

use super::authz;
use super::TerminalRouterState;

pub(super) async fn terminal_status(
    State(state): State<Arc<TerminalRouterState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Json<serde_json::Value> {
    #[cfg(feature = "agent-vm")]
    let (runtime_state, runtime_reason) = {
        let runtime = botagent::runtime_state::agent_runtime();
        let state = runtime.state.code().to_string();
        (state, runtime.reason)
    };
    #[cfg(not(feature = "agent-vm"))]
    let (runtime_state, runtime_reason) = (
        "unsupported".to_string(),
        Some("Terminal requires the agent VM, which is not available in this build.".to_string()),
    );

    let runtime_available = runtime_reason.is_none();
    #[cfg(feature = "agent-vm")]
    let vm_name = if runtime_available {
        crate::core::bot::agent_vm_hook::user_vm_name(user.user_id).await
    } else {
        None
    };
    #[cfg(not(feature = "agent-vm"))]
    let vm_name: Option<String> = None;

    let scope = authz::SessionScope::of(&user);
    let active_sessions = state.manager.list_sessions_for(&scope).len();
    let status = if !runtime_available {
        "unavailable"
    } else if vm_name.is_some() {
        "running"
    } else {
        "none"
    };
    Json(serde_json::json!({
        "success": true,
        "terminal_available": cfg!(feature = "terminal") && cfg!(feature = "agent-vm"),
        "runtime_state": runtime_state,
        "runtime_available": runtime_available,
        "agent_backend_unavailable": runtime_reason,
        "has_vm": vm_name.is_some(),
        "vm_name": vm_name,
        "status": status,
        "active_sessions": active_sessions,
    }))
}
