//! Agent workspace settings and host capabilities (#3246).
//!
//! Two kinds of value used to be read from the environment and are resolved
//! here instead:
//!
//! * the five runtime knobs (CPU, memory, idle timeout, snapshot cap, launch
//!   wait) are **Settings → Agent Mode** values — [`AgentModeSettings`] lives in
//!   `botsettings::agent_mode` and `gbo/agent` is the only source; an absent
//!   setting falls back to the code default;
//! * the Incus binary and the VM bridge are **host capability**, not
//!   configuration: the wrapper the desktop bundle ships is discovered next to
//!   the stack, and a host without it uses the `incus` on `PATH` and the
//!   default bridge.
//!
//! Nothing in this module reads the process environment.

use std::path::PathBuf;

pub use botsettings::agent_mode::AgentModeSettings;

/// Name the Incus CLI answers to on a host that installs it system-wide.
pub const DEFAULT_INCUS_BIN: &str = "incus";
/// Bridge every stock Incus install creates.
pub const DEFAULT_VM_BRIDGE: &str = "incusbr0";
/// Bridge the desktop bundle's wrapper provisions for its isolated distro.
pub const PRODUCT_VM_BRIDGE: &str = "gblbr0";
/// Wrapper the desktop bundle ships instead of a system Incus.
pub const WINDOWS_WRAPPER: &str = "incus.exe";
/// Directory (next to the stack and the executable) that holds bundled tools.
pub const INSTALLERS_DIR: &str = "installers";

/// Every path a bundled wrapper is expected at, most specific first.
fn wrapper_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let stack = botcore::config::stack_path();
    candidates.push(stack.join(INSTALLERS_DIR).join(WINDOWS_WRAPPER));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(INSTALLERS_DIR).join(WINDOWS_WRAPPER));
            candidates.push(dir.join(WINDOWS_WRAPPER));
        }
    }
    candidates
}

/// The bundled wrapper when this host has one, else `None` (a system `incus`).
pub fn installed_wrapper() -> Option<String> {
    wrapper_candidates()
        .into_iter()
        .find(|candidate| candidate.is_file())
        .map(|candidate| candidate.display().to_string())
}

/// The Incus executable this host runs: the bundled wrapper when present,
/// otherwise `incus` from `PATH`.
pub fn incus_binary() -> String {
    installed_wrapper().unwrap_or_else(|| DEFAULT_INCUS_BIN.to_string())
}

/// The bridge a workspace container is attached to. The bundled wrapper owns
/// its own bridge for the isolated distro; a system Incus uses its default.
pub fn vm_bridge() -> String {
    if installed_wrapper().is_some() {
        PRODUCT_VM_BRIDGE.to_string()
    } else {
        DEFAULT_VM_BRIDGE.to_string()
    }
}
