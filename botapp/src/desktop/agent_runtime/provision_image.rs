//! S5: the workspace image.
//!
//! The distro stops when no wsl.exe call has kept it busy for a short
//! while, and the image download alone is longer than that, so the import
//! usually meets a cold-started distro whose Incus daemon is not up yet.
//! The step waits for the daemon before the import, retries once when the
//! connection to it was lost, and keeps an image an earlier attempt already
//! imported under our alias.

use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::helpers::{
    self, cancelled, download_and_verify, emit_progress, fail_step, fetch_manifest, save_state,
    wsl_exe,
};
use super::ProvisionEvents;
use crate::desktop::agent_runtime::host::RuntimeHost;
use crate::desktop::agent_runtime::runtime_log;
use crate::desktop::agent_runtime::state::{asset_url, PersistedState, ProvisionStep, DISTRO_NAME};
use crate::desktop::agent_runtime::wsl_gate;

const IMAGE_ALIAS: &str = "gb-workspace-office";

/// Words of an `incus` error that mean the daemon was not there to answer.
const DAEMON_GONE_MARKERS: [&str; 3] = ["unix.socket", "eof", "connection refused"];

type CommandResult = io::Result<(i32, String, String)>;

/// What our alias holds before the import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Existing {
    Missing,
    Pinned,
    Other,
}

/// `incus` inside our distro, every argument a separate argv element.
fn incus(h: &dyn RuntimeHost, args: &[&str]) -> CommandResult {
    let wsl = wsl_exe();
    let mut argv = vec!["-d", DISTRO_NAME, "--exec", "incus"];
    argv.extend_from_slice(args);
    h.run_command(&wsl.to_string_lossy(), &argv)
}

pub(super) fn step_image_import(
    h: &dyn RuntimeHost,
    events: &dyn ProvisionEvents,
    cancel: &AtomicBool,
    st: &mut PersistedState,
    rt_dir: &Path,
    sp: &Path,
) -> Result<(), &'static str> {
    if cancelled(cancel) { return Err("cancelled"); }
    emit_progress(events, "image_download", 0, 0, 0);
    runtime_log::line(h, sp, "step image_download and image_import");
    let image_file = st.image_file.clone().ok_or("unknown")?;
    let image_sha = st.image_sha256.clone().ok_or("unknown")?;
    let image_path = rt_dir.join(&image_file);
    let manifest = fetch_manifest(h, events)?;
    let fingerprint = manifest.workspace_image.incus_fingerprint.clone();

    wait_ready(h, events, st, sp)?;
    match existing_image(h, sp, fingerprint.as_deref()) {
        Existing::Pinned => {
            runtime_log::line(h, sp, "image import: the alias already holds the pinned image; skipped");
            emit_progress(events, "image_download", 0, 0, 100);
            return image_done(h, events, st, sp);
        }
        Existing::Other => {
            let deleted = incus(h, &["image", "delete", IMAGE_ALIAS]);
            runtime_log::command(h, sp, "incus image delete (another image under our alias)", &deleted);
        }
        Existing::Missing => {}
    }

    download_and_verify(
        h, &asset_url(&image_file), &image_path, manifest.workspace_image.size, &image_sha,
        "image_download", events, cancel,
    )?;
    if cancelled(cancel) { return Err("cancelled"); }
    emit_progress(events, "image_import", 0, 0, 0);
    let wsl_path = wsl_image_path(h, events, st, sp, &image_path)?;
    import_image(h, events, st, sp, &wsl_path, fingerprint.as_deref())?;
    verify_fingerprint(h, events, st, sp, fingerprint.as_deref())?;
    image_done(h, events, st, sp)
}

fn image_done(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
) -> Result<(), &'static str> {
    emit_progress(events, "image_import", 0, 0, 100);
    st.completed_step = Some(ProvisionStep::ImageImport);
    save_state(h, sp, st);
    Ok(())
}

/// Wait until the Incus daemon answers; a cold-started distro needs a while.
fn wait_ready(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
) -> Result<(), &'static str> {
    let result = incus(h, &["admin", "waitready", "--timeout=120"]);
    runtime_log::command(h, sp, "incus admin waitready", &result);
    let detail = match result {
        Ok((0, _, _)) => return Ok(()),
        Ok((exit, stdout, stderr)) => {
            let line = wsl_gate::first_meaningful_line(&stderr, &stdout);
            if line.is_empty() {
                format!("the Incus service did not start (exit code {exit})")
            } else {
                format!("the Incus service did not start: {line}")
            }
        }
        Err(e) => format!("the Incus service did not start: wsl.exe could not run ({e})"),
    };
    fail_step(h, events, st, sp, "image_import", "import_failed", detail);
    Err("import_failed")
}

fn existing_image(h: &dyn RuntimeHost, sp: &Path, fingerprint: Option<&str>) -> Existing {
    let result = incus(h, &["image", "info", IMAGE_ALIAS]);
    runtime_log::command(h, sp, "incus image info (what our alias holds)", &result);
    let existing = match result {
        Ok((0, stdout, _)) if fingerprint.is_some_and(|fp| stdout.contains(fp)) => Existing::Pinned,
        // Without a pinned fingerprint nothing proves the image is ours.
        Ok((0, _, _)) => Existing::Other,
        _ => Existing::Missing,
    };
    runtime_log::line(h, sp, &format!("image import: alias {IMAGE_ALIAS} is {existing:?}"));
    existing
}

/// Whether a failed `incus` call lost its daemon (stopped or restarting).
fn daemon_gone(result: &CommandResult) -> bool {
    match result {
        Ok((0, _, _)) | Err(_) => false,
        Ok((_, stdout, stderr)) => {
            let text = format!("{stderr}\n{stdout}").to_lowercase();
            DAEMON_GONE_MARKERS.iter().any(|m| text.contains(m))
        }
    }
}

/// The image path as the distro sees it: `wslpath -u` when the distro
/// answers, else the drive-letter conversion.
fn wsl_image_path(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    image_path: &Path,
) -> Result<String, &'static str> {
    let win_path = image_path.to_string_lossy();
    let wsl = wsl_exe();
    let result = h.run_command(
        &wsl.to_string_lossy(), &["-d", DISTRO_NAME, "--exec", "wslpath", "-u", &win_path],
    );
    match result {
        Ok((0, stdout, _)) if !stdout.trim().is_empty() => Ok(stdout.trim().to_string()),
        _ => helpers::windows_to_wsl_path(&win_path).map_err(|detail| {
            fail_step(h, events, st, sp, "image_import", "import_failed", detail);
            "import_failed"
        }),
    }
}

/// `incus image import` right after the daemon answers; one retry when the
/// daemon went away during the call.
fn import_image(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    wsl_path: &str, fingerprint: Option<&str>,
) -> Result<(), &'static str> {
    let args = ["image", "import", wsl_path, "--alias", IMAGE_ALIAS];
    wait_ready(h, events, st, sp)?;
    let mut result = incus(h, &args);
    runtime_log::command(h, sp, "incus image import", &result);
    if daemon_gone(&result) {
        runtime_log::line(h, sp, "incus image import: the daemon went away; waiting for it to retry once");
        wait_ready(h, events, st, sp)?;
        // The daemon may have stored the image before it went away.
        if existing_image(h, sp, fingerprint) == Existing::Pinned {
            return Ok(());
        }
        result = incus(h, &args);
        runtime_log::command(h, sp, "incus image import (retry)", &result);
    }
    let detail = match result {
        Ok((0, _, _)) => return Ok(()),
        Ok((exit, stdout, stderr)) => {
            wsl_gate::failure_detail("incus image import", exit, &stderr, &stdout)
        }
        Err(e) => {
            log::warn!("agent_runtime: incus image import failed: {e}");
            "could not run incus image import".to_string()
        }
    };
    fail_step(h, events, st, sp, "image_import", "import_failed", detail);
    Err("import_failed")
}

fn verify_fingerprint(
    h: &dyn RuntimeHost, events: &dyn ProvisionEvents, st: &mut PersistedState, sp: &Path,
    fingerprint: Option<&str>,
) -> Result<(), &'static str> {
    let Some(fp) = fingerprint else { return Ok(()) };
    let result = incus(h, &["image", "info", IMAGE_ALIAS]);
    runtime_log::command(h, sp, "incus image info", &result);
    match result {
        Ok((0, stdout, _)) if stdout.contains(fp) => Ok(()),
        _ => {
            fail_step(h, events, st, sp, "image_import", "checksum", "Incus fingerprint mismatch".into());
            Err("checksum")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_daemon_is_told_from_other_import_errors() {
        let eof: CommandResult =
            Ok((1, String::new(), "Error: Get \"http://unix.socket/1.0\": EOF".into()));
        assert!(daemon_gone(&eof));
        let refused: CommandResult = Ok((1, String::new(), "dial unix: connection refused".into()));
        assert!(daemon_gone(&refused));
        let other: CommandResult = Ok((1, String::new(), "Error: Image with same fingerprint already exists".into()));
        assert!(!daemon_gone(&other));
        assert!(!daemon_gone(&Ok((0, String::new(), String::new()))));
    }
}
