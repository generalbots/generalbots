//! #1167 / #1172 / #1580 — Always-On Agent Mode backend.
//!
//! Per-user Incus VMs (`agent_sessions`), per-conversation folders
//! (`agent_conversation_folders`), org API keys (`org_api_keys`) and the
//! sandboxed code-execution service (`sandbox_runs`). All Incus invocations
//! go through `botlib::security::command_guard::SafeCommand`.
//!
//! #2062 — the workspace image is described by profiles (`vm::profile`):
//! `base`, `office` (default: document libraries + embedded headless
//! Chromium), `media` and `data` (opt-in). The prefabricated Incus image is
//! built with `scripts/build_vm_image.sh --profile office`, which bakes every
//! artifact into the image so a cold container needs no package download.

pub mod api;
pub mod antigravity;
mod bridge_tools;
#[cfg(test)]
mod test_peer;
pub mod claude;
pub mod cli_models;
mod cli_turn;
pub mod codex;
pub mod deliverables;
pub mod duplex;
pub mod keys;
pub mod models;
pub mod plan_limit;
pub mod plan_usage;
pub mod preview_fixture;
pub mod roster;
mod runtime_host;
pub mod runtime_state;
pub mod sandbox;
pub mod schema;
pub mod settings;
pub mod snapshots;
pub mod state;
pub mod stream;
pub mod transfer;
pub mod vm;
pub mod warm;

use std::sync::Arc;

/// Shared service handle wired into axum routers by the integrator.
pub struct AgentService {
    pool: state::DbPool,
    incus_bin: String,
    max_snapshots_per_session: i64,
    idle_timeout_secs: i64,
}

/// Why agent mode cannot run on this host, or `None` when it can.
///
/// `/api/product` exposes this as `agent_backend_unavailable` next to the
/// stable code `agent_runtime_state` (`runtime_state::AgentRuntimeState`).
/// The agent error path calls it before spawning Incus so the caller gets
/// this reason instead of the generic sanitized agent-workspace failure.
pub fn agent_backend_unavailable() -> Option<String> {
    agent_backend_unavailable_for(
        std::env::consts::OS,
        settings::installed_wrapper().as_deref(),
        binary_on_path,
    )
}

fn agent_backend_unavailable_for(
    platform: &str,
    configured: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    let configured = configured.map(str::trim).filter(|value| !value.is_empty());
    let binary = configured.unwrap_or(settings::DEFAULT_INCUS_BIN);
    match platform {
        "windows" => {
            // The bundled wrapper may not need WSL at all, so it is trusted.
            // `botagent` executes a single binary name, so the bare `incus`
            // cannot reach the CLI inside the WSL2 distro.
            if configured.is_some_and(|value| value != settings::DEFAULT_INCUS_BIN) {
                return None;
            }
            if !exists("wsl") {
                return Some(
                    "agent workspace unavailable on Windows: WSL2 is not installed (wsl.exe not found); run `PROD-DEPENDENCIES.ps1 -Check` for the exact remediation"
                        .to_string(),
                );
            }
            Some(
                "agent workspace unavailable on Windows: the bundled incus.exe wrapper was not found; reinstall Agent Mode from Settings \u{203A} Agent Mode and run `PROD-DEPENDENCIES.ps1 -Check` to verify WSL2 + Incus"
                    .to_string(),
            )
        }
        "macos" => {
            if exists(binary) {
                None
            } else {
                Some(
                    "agent workspace unavailable on macOS: `incus` was not found on PATH and there is no WSL2 backend; the desktop bundle is not built for macOS"
                        .to_string(),
                )
            }
        }
        _ => {
            if exists(binary) {
                None
            } else {
                Some(format!(
                    "agent workspace unavailable: `{binary}` was not found on PATH; install Incus (`DEPENDENCIES.sh`)"
                ))
            }
        }
    }
}

/// Checks for an executable on `PATH` without spawning a process.
fn binary_on_path(binary: &str) -> bool {
    if binary.contains('/') || binary.contains('\\') {
        return std::path::Path::new(binary).is_file();
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| executable_in(&dir, binary))
}

fn executable_in(dir: &std::path::Path, binary: &str) -> bool {
    if dir.join(binary).is_file() {
        return true;
    }
    #[cfg(windows)]
    {
        ["exe", "cmd", "bat", "com"]
            .iter()
            .any(|extension| dir.join(format!("{binary}.{extension}")).is_file())
    }
    #[cfg(not(windows))]
    {
        false
    }
}

impl AgentService {
    pub fn new(pool: state::DbPool) -> Self {
        // Settings → Agent Mode owns the runtime values; the code defaults
        // inside it are what an absent setting means (#3246). The Incus binary
        // and the bridge are host capability, resolved in `settings`.
        let agent_mode = settings::AgentModeSettings::load();
        Self {
            pool,
            incus_bin: settings::incus_binary(),
            max_snapshots_per_session: agent_mode.max_snapshots_per_session,
            idle_timeout_secs: agent_mode.idle_timeout_secs,
        }
    }

    pub fn pool(&self) -> &state::DbPool {
        &self.pool
    }

    pub fn incus_bin(&self) -> &str {
        &self.incus_bin
    }

    pub fn max_snapshots_per_session(&self) -> i64 {
        self.max_snapshots_per_session
    }

    pub fn idle_timeout_secs(&self) -> i64 {
        self.idle_timeout_secs
    }
}

pub fn configure_routes() -> axum::Router<Arc<AgentService>> {
    use axum::routing::{delete, get, post};
    axum::Router::new()
        // Legacy per-session toggle (kept for backward compat).
        .route("/api/agent/sessions/mode", post(api::set_agent_mode))
        .route("/api/agent/sessions/current", get(api::current_session))
        // Per-user VM (#1580).
        .route("/api/agent/vm/resources", get(api::user_vm_resources))
        .route("/api/agent/vm/status", get(api::user_vm_status))
        .route("/api/agent/vm/exec", post(api::vm_exec))
        .route("/api/agent/vm/file", get(api::vm_file))
        .route("/api/agent/vm/files", get(api::vm_files))
        .route(
            "/api/agent/conversations/switch",
            post(api::switch_conversation),
        )
        // Snapshots.
        .route(
            "/api/agent/sessions/:id/snapshots",
            get(snapshots::list_snapshots).post(snapshots::create_snapshot),
        )
        .route(
            "/api/agent/snapshots/:id/restore",
            post(snapshots::restore_snapshot),
        )
        .route(
            "/api/agent/snapshots/:id",
            delete(snapshots::delete_snapshot),
        )
        // Sandbox.
        .route("/api/v1/sandbox/exec", post(api::sandbox_exec))
        // Org keys.
        .route(
            "/api/cloud/orgkeys",
            get(keys::list_org_keys).post(keys::create_org_key),
        )
        .route("/api/cloud/orgkeys/:id", delete(keys::revoke_org_key))
        // Named-agent roster (#3089): owner-scoped CRUD, one roster per person.
        .route(
            "/api/agents",
            get(api::list_agents).post(api::create_agent),
        )
        .route(
            "/api/agents/:id",
            get(api::get_agent)
                .patch(api::update_agent)
                .delete(api::delete_agent),
        )
}
