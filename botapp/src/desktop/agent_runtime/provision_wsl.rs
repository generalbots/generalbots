//! S1 when WSL does not work: the elevated install (phase A), the repair
//! with the pinned WSL package (phase B), the manual step, and what a
//! failed `wsl --import` says about WSL itself.
//!
//! The launch stamp is written before the elevated wait, so an app closed
//! during the wait still owes a restart instead of starting a second
//! install, and is cleared when the elevated step failed.  A failed repair
//! keeps the downloaded package for the next try and is counted; after
//! `wsl_gate::MAX_REPAIR_FAILURES` only the manual step is left.

use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::helpers::{
    cancelled, download_and_verify, emit_progress, fail_step, save_state, verify_sha256,
};
use super::ProvisionEvents;
use crate::desktop::agent_runtime::host::RuntimeHost;
use crate::desktop::agent_runtime::runtime_log;
use crate::desktop::agent_runtime::state::{
    PersistedState, ProvisionStep, WSL_MSI_FILE, WSL_MSI_SHA256, WSL_MSI_SIZE, WSL_MSI_URL,
};
use crate::desktop::agent_runtime::wsl_gate::{self, RepairFailure};

/// Free space the repair needs: the package, its copy under the Windows
/// `Temp` folder and room for the install.
const REPAIR_SPACE: u64 = 2 * WSL_MSI_SIZE + 512 * 1024 * 1024;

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

fn remove_package(h: &dyn RuntimeHost, msi: &Path) {
    if let Err(e) = h.remove_file(msi) {
        log::warn!("agent_runtime: cannot remove the WSL package: {e}");
    }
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

/// A package kept from an earlier repair, checked again by size and hash.
/// A full-size file with the wrong hash is removed.
fn kept_package(h: &dyn RuntimeHost, msi: &Path) -> bool {
    if !h.file_len(msi).is_ok_and(|len| len == WSL_MSI_SIZE) {
        return false;
    }
    if verify_sha256(h, msi, WSL_MSI_SHA256) {
        return true;
    }
    remove_package(h, msi);
    false
}

/// The pinned package at `msi`: the verified kept copy, or a download
/// after the free-space check.
fn fetch_package(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    rt_dir: &Path, msi: &Path, cancel: &AtomicBool,
) -> Result<(), &'static str> {
    if kept_package(h, msi) {
        runtime_log::line(h, sp, "wsl repair: reusing the verified WSL package");
        return Ok(());
    }
    if let Ok(free) = h.available_disk_space(rt_dir) {
        if free < REPAIR_SPACE {
            let detail = format!("need {REPAIR_SPACE} bytes, only {free} available");
            runtime_log::line(h, sp, &format!("wsl repair: {detail}"));
            fail_step(h, events, st, sp, "wsl_download", "disk_full", detail);
            return Err("disk_full");
        }
    }
    runtime_log::line(h, sp, "wsl repair: downloading the WSL package");
    emit_progress(events, "wsl_download", 0, 0, 0);
    let result = download_and_verify(
        h, WSL_MSI_URL, msi, WSL_MSI_SIZE, WSL_MSI_SHA256, "wsl_download", events, cancel,
    );
    if let Err(code) = result {
        runtime_log::line(h, sp, &format!("wsl repair: download ended with {code}"));
    }
    result
}

/// Phase B: the pinned WSL package, then one elevated, hidden step
/// enables Virtual Machine Platform and installs it.
pub(super) fn repair_wsl(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    rt_dir: &Path, cancel: &AtomicBool,
) -> &'static str {
    let msi = rt_dir.join(WSL_MSI_FILE);
    if let Err(code) = fetch_package(h, events, st, sp, rt_dir, &msi, cancel) {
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
            st.wsl_repair_failures = 0;
            st.wsl_repair_last_exit = None;
            remove_package(h, &msi);
            restart_owed(h, events, st, sp)
        }
        Ok(exit) => repair_failed(h, events, st, sp, &msi, exit),
        Err(e) => {
            // Nobody knows whether a stopped or timed out repair finished:
            // only the launch stamp stays, so after the restart the repair
            // runs again instead of ending on the manual step.
            st.wsl_repaired_at = None;
            elevated_error(h, events, st, sp, &e)
        }
    }
}

/// The repair script ended with an error code: count it, keep the package
/// unless its copy failed the checksum, and after the last allowed failure
/// name the manual step.
fn repair_failed(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    msi: &Path, exit: i32,
) -> &'static str {
    st.wsl_install_launched_at = None;
    st.wsl_repaired_at = None;
    st.wsl_repair_failures = st.wsl_repair_failures.saturating_add(1);
    st.wsl_repair_last_exit = Some(exit);
    if wsl_gate::repair_failure(exit) == RepairFailure::Checksum {
        remove_package(h, msi);
    }
    runtime_log::line(h, sp, &format!(
        "wsl repair failed ({} of {}): {}",
        st.wsl_repair_failures, wsl_gate::MAX_REPAIR_FAILURES, wsl_gate::repair_exit_text(exit),
    ));
    let detail = if wsl_gate::repairs_exhausted(st) {
        wsl_gate::manual_detail(Some(exit))
    } else {
        wsl_gate::repair_failure_detail(exit)
    };
    failed(h, events, st, sp, detail)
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

/// The repair ran, or failed too often, and WSL still does not work.
pub(super) fn manual_only(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
) -> &'static str {
    let detail = wsl_gate::manual_detail(st.wsl_repair_last_exit);
    failed(h, events, st, sp, detail)
}

/// The distro imported: WSL works and the repair history is over.
pub(super) fn wsl_proved_working(st: &mut PersistedState) {
    st.wsl_repair_wanted = false;
    st.wsl_repaired_at = None;
    st.wsl_repair_failures = 0;
    st.wsl_repair_last_exit = None;
}

/// Code and detail for a `wsl --import` whose output shows WSL itself does
/// not work: before a repair, ask for one; after it, name the firmware
/// setting or the manual step.
pub(super) fn broken_wsl_import(
    st: &mut PersistedState, stderr: &str, stdout: &str, detail: String,
) -> (&'static str, String) {
    if st.wsl_repaired_at.is_none() && !wsl_gate::repairs_exhausted(st) {
        st.wsl_repair_wanted = true;
        return ("needs_wsl", detail);
    }
    if wsl_gate::virtualization_failure(stderr, stdout) {
        return ("needs_virtualization", format!("{} ({detail})", wsl_gate::VIRTUALIZATION_DETAIL));
    }
    ("wsl_failed", wsl_gate::manual_detail(st.wsl_repair_last_exit))
}
