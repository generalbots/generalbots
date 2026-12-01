//! S1 when WSL does not work: the elevated install (phase A), the repair
//! with the pinned WSL package (phase B), the manual step, and what a
//! failed `wsl --import` says about WSL itself.
//!
//! The launch stamp is written before the elevated wait, so an app closed
//! during the wait still owes a restart instead of starting a second
//! install, and is cleared when the elevated step failed.

use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::helpers::{cancelled, download_and_verify, emit_progress, fail_step, save_state};
use super::ProvisionEvents;
use crate::desktop::agent_runtime::host::RuntimeHost;
use crate::desktop::agent_runtime::runtime_log;
use crate::desktop::agent_runtime::state::{
    PersistedState, ProvisionStep, WSL_MSI_FILE, WSL_MSI_SHA256, WSL_MSI_SIZE, WSL_MSI_URL,
};
use crate::desktop::agent_runtime::wsl_gate;

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Write the launch stamp before the elevated step starts waiting.
fn mark_launched(h: &dyn RuntimeHost, st: &mut PersistedState, sp: &Path) {
    st.wsl_install_launched_at = Some(now());
    save_state(h, sp, st);
}

/// The elevated step ended well: a restart is owed.
fn restart_owed(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
) -> &'static str {
    emit_progress(events, "wsl", 0, 0, 100);
    st.reboot_requested_at = Some(now());
    if st.completed_step.is_none() {
        st.completed_step = Some(ProvisionStep::WslInstall);
    }
    fail_step(h, events, st, sp, "wsl", "needs_reboot", wsl_gate::REBOOT_DETAIL.into());
    "needs_reboot"
}

fn failed(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    detail: String,
) -> &'static str {
    runtime_log::line(h, sp, &format!("wsl step failed: {detail}"));
    fail_step(h, events, st, sp, "wsl", "wsl_failed", detail);
    "wsl_failed"
}

/// Phase A: elevated `wsl --install --no-distribution`.
pub(super) fn install_wsl(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    cancel: &AtomicBool,
) -> &'static str {
    emit_progress(events, "wsl", 0, 0, 0);
    mark_launched(h, st, sp);
    let result = h.run_wsl_install_elevated(&|| cancelled(cancel));
    runtime_log::line(h, sp, &format!("elevated wsl --install --no-distribution: {result:?}"));
    match result {
        Ok(exit) if wsl_gate::install_succeeded(exit) => {
            st.wsl_install_failed = None;
            restart_owed(h, events, st, sp)
        }
        Ok(exit) => {
            st.wsl_install_launched_at = None;
            st.wsl_install_failed = Some(exit);
            failed(h, events, st, sp, format!("the WSL install ended with exit code {exit}"))
        }
        Err(e) => elevated_error(h, events, st, sp, &e),
    }
}

/// Phase B: download the pinned WSL package, then one elevated, hidden
/// step enables Virtual Machine Platform and installs it.
pub(super) fn repair_wsl(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    rt_dir: &Path, cancel: &AtomicBool,
) -> &'static str {
    let msi = rt_dir.join(WSL_MSI_FILE);
    runtime_log::line(h, sp, "wsl repair: downloading the WSL package");
    emit_progress(events, "wsl_download", 0, 0, 0);
    if let Err(code) = download_and_verify(
        h, WSL_MSI_URL, &msi, WSL_MSI_SIZE, WSL_MSI_SHA256, "wsl_download", events, cancel,
    ) {
        runtime_log::line(h, sp, &format!("wsl repair: download ended with {code}"));
        return code;
    }
    if cancelled(cancel) {
        return "cancelled";
    }
    emit_progress(events, "wsl", 0, 0, 0);
    st.wsl_repair_wanted = true;
    st.wsl_repaired_at = Some(now());
    mark_launched(h, st, sp);
    let result = h.run_wsl_repair_elevated(&msi, &|| cancelled(cancel));
    runtime_log::line(h, sp, &format!("elevated wsl repair: {result:?}"));
    match result {
        Ok(0) => {
            st.wsl_repair_wanted = false;
            st.wsl_install_failed = None;
            if let Err(e) = h.remove_file(&msi) {
                log::warn!("agent_runtime: cannot remove the WSL package: {e}");
            }
            restart_owed(h, events, st, sp)
        }
        Ok(exit) => {
            st.wsl_install_launched_at = None;
            st.wsl_repaired_at = None;
            if exit == wsl_gate::REPAIR_EXIT_CHECKSUM {
                if let Err(e) = h.remove_file(&msi) {
                    log::warn!("agent_runtime: cannot remove the WSL package: {e}");
                }
            }
            failed(h, events, st, sp, wsl_gate::repair_failure_detail(exit))
        }
        Err(e) => {
            if !matches!(e.kind(), io::ErrorKind::Interrupted | io::ErrorKind::TimedOut) {
                st.wsl_repaired_at = None;
            }
            elevated_error(h, events, st, sp, &e)
        }
    }
}

/// An elevated step that did not return an exit code.  A stopped or timed
/// out wait keeps the launch stamp: the elevated step may still be running.
fn elevated_error(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    e: &io::Error,
) -> &'static str {
    match e.kind() {
        io::ErrorKind::Interrupted => {
            save_state(h, sp, st);
            "cancelled"
        }
        io::ErrorKind::TimedOut => failed(h, events, st, sp, wsl_gate::elevation_error_detail(e)),
        _ => {
            st.wsl_install_launched_at = None;
            failed(h, events, st, sp, wsl_gate::elevation_error_detail(e))
        }
    }
}

/// The repair ran, Windows restarted and WSL still does not work.
pub(super) fn manual_only(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
) -> &'static str {
    failed(h, events, st, sp, wsl_gate::MANUAL_DETAIL.into())
}

/// Code and detail for a `wsl --import` whose output shows WSL itself does
/// not work: before a repair, ask for one; after it, name the firmware
/// setting or the manual step.
pub(super) fn broken_wsl_import(
    st: &mut PersistedState, stderr: &str, stdout: &str, detail: String,
) -> (&'static str, String) {
    if st.wsl_repaired_at.is_none() {
        st.wsl_repair_wanted = true;
        return ("needs_wsl", detail);
    }
    if wsl_gate::virtualization_failure(stderr, stdout) {
        return ("needs_virtualization", format!("{} ({detail})", wsl_gate::VIRTUALIZATION_DETAIL));
    }
    ("wsl_failed", wsl_gate::MANUAL_DETAIL.to_string())
}
