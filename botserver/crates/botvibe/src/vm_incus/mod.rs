//! Split from `vm_incus.rs` per #1443 (AGENTS.md 450-line rule).
//! #744 — Incus CLI driver for the VM lifecycle (host-side container ops).
//! Runs the `incus` CLI via the harness command guard so every invocation
//! is allowlisted and argument-validated; containers are visible through
//! `incus list` (Verifiable per #744 DoD).
//!
//! Dual-platform: on Linux the `incus` binary runs directly; on Windows the
//! same CLI runs inside an explicit WSL2 distro, with automatic first-run
//! provisioning of WSL2 + Debian + the Incus package. Set
//! `GBO_WSL_DISTRO` to select another installed distro.

mod deploy_node;
mod health;
mod isolation;
mod isolation_host;
mod linux;
mod probe_scripts;
mod run_deploy;
mod run_deps;
mod run_health;
mod run_readiness;
mod run_revision;
mod run_revision_deps;
mod run_revision_plan;
mod run_rollback;
mod run_switch;
mod web_entry;
mod windows;

#[cfg(target_os = "windows")]
use crate::harness::cmd::spawn_persistent;
use crate::harness::cmd::{run, GuardError, RunOutput};
use crate::vm_lifecycle::{DevRunSuccess, RunFailure, VmLifecycle};
use sha2::{Digest, Sha256};
#[cfg(target_os = "windows")]
use std::sync::OnceLock;

pub(crate) use health::checked_run;
pub(crate) use probe_scripts::{HEALTH_PROBE_JS, HEALTH_PROBE_PYTHON, HEALTH_PROBE_SH};
pub(crate) use run_revision::{prepare_run_files, ActiveRevision, PreparedRunFiles, RunDependencies};
pub(crate) use web_entry::{
    exec_start_line, exec_start_program_line, is_safe_entry, normalize_rel_dir, resolve_web_entry,
    resolve_web_entry_with_config, resolve_rust_plan, start_command_exec_line,
    validate_manifest_entries, validate_manifest_entries_for, validate_run_config,
    validate_start_command, workspace_file_present, RunConfig, WebEntry,
};

pub(crate) fn incus_source_path(path: &std::path::Path) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    return windows_path_to_wsl(path);

    #[cfg(not(target_os = "windows"))]
    Ok(path.to_string_lossy().into_owned())
}

/// Resolve the run overrides stored on a Vibe project record.
pub(crate) fn run_config_for_project(project: &crate::projects::Project) -> RunConfig {
    RunConfig::from_parts(project.framework.clone(), &project.payload)
}
#[cfg(target_os = "windows")]
pub(crate) use windows::{ensure_wsl_keepalive, windows_path_to_wsl, wsl_distro, wsl_exec_args};
