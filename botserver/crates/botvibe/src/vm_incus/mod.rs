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
mod run_deploy;
mod run_health;
mod web_entry;
mod windows;

#[cfg(target_os = "windows")]
use crate::harness::cmd::spawn_persistent;
use crate::harness::cmd::{run, GuardError, RunOutput};
use crate::vm_lifecycle::{RunFailure, VmLifecycle};
use sha2::{Digest, Sha256};
#[cfg(target_os = "windows")]
use std::sync::OnceLock;

pub(crate) use health::{checked_run, HEALTH_PROBE_JS};
pub(crate) use web_entry::{
    exec_start_line, resolve_web_entry, validate_manifest_entries, workspace_file_present,
    HEALTH_PROBE_PYTHON,
};
#[cfg(target_os = "windows")]
pub(crate) use windows::{ensure_wsl_keepalive, windows_path_to_wsl, wsl_distro, wsl_exec_args};
