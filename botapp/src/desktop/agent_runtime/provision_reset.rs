//! Starting over when the install on disk belongs to another runtime
//! version.  A distro imported from an older root filesystem must never be
//! taken as "import done" for the pinned one, so the attempt forgets the
//! old steps and files at once, and unregisters our old distro as soon as
//! WSL works (the WSL gate may first owe a repair or a restart).

use std::path::{Path, PathBuf};

use super::helpers::{fail_step, save_state, wsl_exe};
use super::ProvisionEvents;
use crate::desktop::agent_runtime::detect::read_marker;
use crate::desktop::agent_runtime::host::{self, RuntimeHost};
use crate::desktop::agent_runtime::runtime_log;
use crate::desktop::agent_runtime::state::{
    other_runtime_version, PersistedState, DISTRO_NAME, PINNED_RUNTIME_VERSION,
};
use crate::desktop::agent_runtime::wsl_gate;

/// Our distro's base path, when it is registered inside our folder `dd`.
/// A distro with our name registered anywhere else is never touched.
fn our_distro(h: &dyn RuntimeHost, dd: &Path) -> Option<PathBuf> {
    if !h.distro_registered(DISTRO_NAME) {
        return None;
    }
    h.distro_base_path(DISTRO_NAME).filter(|base| host::path_is_inside(base, dd))
}

/// Why the install on disk must start over, if it must: a state file or a
/// ready marker of another runtime version, or our distro registered with
/// neither a state file nor a ready marker of the pinned version.
fn start_over_reason(
    h: &dyn RuntimeHost, rt_dir: &Path, dd: &Path, had_state: bool, st: &PersistedState,
) -> Option<String> {
    let marker = read_marker(h, &rt_dir.join("ready.json"));
    let state_version = had_state.then_some(st.runtime_version.as_str());
    if let Some(old) = other_runtime_version(state_version, marker.as_ref()) {
        return Some(format!("runtime {old} is on disk, {PINNED_RUNTIME_VERSION} is pinned"));
    }
    let pinned_marker = marker.is_some_and(|m| m.is_valid());
    if !had_state && !pinned_marker && our_distro(h, dd).is_some() {
        return Some("our distro is registered without a state file or a ready marker".into());
    }
    None
}

/// Forget the steps, files and marker of another runtime version.  The
/// WSL history stays: it is about Windows, not about the runtime.
pub(super) fn forget_other_runtime(
    h: &dyn RuntimeHost, sp: &Path, rt_dir: &Path, dd: &Path, had_state: bool,
    st: &mut PersistedState,
) {
    let Some(reason) = start_over_reason(h, rt_dir, dd, had_state, st) else { return };
    runtime_log::line(h, sp, &format!("starting over for runtime {PINNED_RUNTIME_VERSION}: {reason}"));
    if let Err(e) = h.remove_file(&rt_dir.join("ready.json")) {
        log::info!("agent_runtime: no old ready marker removed: {e}");
    }
    for file in [st.rootfs_file.take(), st.image_file.take()].into_iter().flatten() {
        if let Err(e) = h.remove_file(&rt_dir.join(&file)) {
            log::info!("agent_runtime: old asset {file} not removed: {e}");
        }
    }
    st.rootfs_sha256 = None;
    st.image_sha256 = None;
    st.completed_step = None;
    st.runtime_version = PINNED_RUNTIME_VERSION.to_string();
    st.release_tag = format!("gbgov-agent-runtime-v{PINNED_RUNTIME_VERSION}");
    st.old_distro_pending = true;
    save_state(h, sp, st);
}

/// With WSL working: unregister our distro of the forgotten runtime.
pub(super) fn unregister_old_distro(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    dd: &Path,
) -> Result<(), &'static str> {
    if !st.old_distro_pending {
        return Ok(());
    }
    match our_distro(h, dd) {
        Some(base) => {
            runtime_log::line(h, sp, &format!("unregistering the old distro at {}", base.display()));
            let wsl = wsl_exe();
            let result = h.run_command(&wsl.to_string_lossy(), &["--unregister", DISTRO_NAME]);
            runtime_log::command(h, sp, "wsl --unregister (other runtime version)", &result);
            let detail = match result {
                Ok((0, _, _)) => None,
                Ok((exit, stdout, stderr)) => Some(wsl_gate::failure_detail(
                    "wsl --unregister of the old agent runtime", exit, &stderr, &stdout,
                )),
                Err(e) => {
                    log::warn!("agent_runtime: wsl --unregister error: {e}");
                    Some("could not run wsl --unregister for the old agent runtime".to_string())
                }
            };
            if let Some(detail) = detail {
                fail_step(h, events, st, sp, "distro_import", "import_failed", detail);
                return Err("import_failed");
            }
        }
        None => runtime_log::line(h, sp, "no old distro of ours is registered"),
    }
    st.old_distro_pending = false;
    save_state(h, sp, st);
    Ok(())
}
