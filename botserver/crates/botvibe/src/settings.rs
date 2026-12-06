//! Vibe policy that used to be read from the environment (#3246).
//!
//! Every value here was a `VIBE_*` variable. None of them is a setting: a
//! workspace path, a port, a probe template, a cap or a timeout is derived from
//! the stack layout or is a code constant. Keeping them in one module means a
//! caller asks "what is the run timeout?" instead of "did the unit file set
//! `VIBE_RUN_TIMEOUT_SECS`?".
//!
//! The workspace root is the only value with a supported override, and it is
//! **in-process** ([`set_workspace_root`], test-only): the environment cannot
//! redirect a project's files.

use std::path::PathBuf;

/// Image every Vibe container boots (packaged artifact constant).
pub const VM_IMAGE: &str = "images:debian/13";
/// Probe URL for a container resolved by name (the Caddy dial).
pub const PROBE_TEMPLATE: &str = "http://{container}.incus";
/// Probe URL for a container resolved by IP.
pub const IP_PROBE_TEMPLATE: &str = "http://{container}:{port}";
/// Port the app inside a container listens on.
pub const APP_PORT: u16 = 80;
/// First host port handed to a dev VM (31000-31999).
pub const RUN_PORT_BASE: u16 = 31000;
/// Prod apps are reached through the Caddy domain route, not a host port.
pub const PROD_APP_HOST_PORT: u16 = 0;
/// Windows/WSL publishes on the container's port 80.
pub const WSL_APP_HOST_PORT: u16 = 80;
/// Projects of one kind a branch may keep. A cap is a limit on growth: an
/// attempt beyond it is refused with an explicit error (never an eviction).
pub const MAX_PROJECTS_PER_KIND: usize = 2;
/// Hard cap on one agent-loop run (fast providers fit easily; a congested
/// gateway needs the minutes).
pub const RUN_TIMEOUT_SECS: u64 = 600;
/// Cost per million tokens for a model absent from the price table. Zero
/// rather than a guessed price, so a budget is never under-charged.
pub const LLM_COST_PER_1M_TOKENS: f64 = 0.0;
/// CodeGraph is installed in every project container on create.
pub const INSTALL_CODEGRAPH: bool = true;
/// Directory under `<stack>/data` that hosts every project workspace.
pub const WORKSPACES_DIR: &str = "vibe-workspaces";
/// Directory under the stack that holds backup exports.
pub const BACKUPS_DIR: &str = "backups";
/// Internal Vibe API endpoint when the tenant secret names none.
pub const API_URL_FALLBACK: &str = "http://localhost:8080";

/// Test-only in-process override. A thread-local rather than an environment
/// variable: it cannot leak into a production process, it cannot cross-test
/// interfere, and a test restores the previous value when it finishes.
#[cfg(test)]
thread_local! {
    static WORKSPACE_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        std::cell::RefCell::new(None);
}

/// Root that hosts every project workspace subdirectory.
pub fn workspace_root() -> PathBuf {
    #[cfg(test)]
    if let Some(root) = test_workspace_root() {
        return root;
    }
    default_workspace_root()
}

/// Default root: `<stack>/data/vibe-workspaces`. [`botlib::security::get_stack_path`]
/// is the one stack resolver the crate already used: the installer path when it
/// is set, `/opt/gbo` on a production layout and `./botserver-stack` in a dev
/// checkout, so no Vibe variable and no pre-created `/opt/gbo` is needed.
pub(crate) fn default_workspace_root() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        // Preserve projects created before the stack-relative default.
        let legacy = PathBuf::from(r"C:\opt\gbo\data\vibe-workspaces");
        if legacy.exists() {
            return legacy;
        }
    }
    PathBuf::from(botlib::security::get_stack_path())
        .join("data")
        .join(WORKSPACES_DIR)
}

/// Directory backup exports are written to (`<stack>/backups`).
pub fn backup_dir() -> String {
    PathBuf::from(botlib::security::get_stack_path())
        .join(BACKUPS_DIR)
        .display()
        .to_string()
}

/// Probe URL for a container dialed by name.
pub fn probe_url(container: &str) -> String {
    PROBE_TEMPLATE.replace("{container}", container)
}

/// Probe URL for a container dialed by its IPv4 address.
pub fn probe_url_for_ip(ip: &str) -> String {
    IP_PROBE_TEMPLATE
        .replace("{container}", ip)
        .replace("{port}", &APP_PORT.to_string())
}

/// Base URL the publish flow calls back into this server. The tenant secret
/// (`gbo/system/app.vibe_api_url`) wins; otherwise the loopback default.
pub fn api_base_url() -> String {
    let (_, vibe) = botcoresecrets::app_runtime();
    if vibe.is_empty() {
        API_URL_FALLBACK.to_string()
    } else {
        vibe
    }
}

/// Replace the workspace root for the current test thread, returning the
/// previous value to restore. Test-only: production resolves [`workspace_root`].
#[cfg(test)]
pub fn set_workspace_root(root: &std::path::Path) -> Option<PathBuf> {
    WORKSPACE_OVERRIDE.with(|slot| slot.replace(Some(root.to_path_buf())))
}

/// Restore the value [`set_workspace_root`] returned.
#[cfg(test)]
pub fn clear_workspace_root(previous: Option<PathBuf>) {
    WORKSPACE_OVERRIDE.with(|slot| {
        slot.replace(previous);
    });
}

#[cfg(test)]
fn test_workspace_root() -> Option<PathBuf> {
    WORKSPACE_OVERRIDE.with(|slot| slot.borrow().clone())
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
