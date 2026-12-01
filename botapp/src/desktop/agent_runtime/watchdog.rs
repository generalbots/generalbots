//! An install attempt never leaves the Agent Mode card on "Installing".
//!
//! A partial `state.json` used to read as "installing" whether or not an
//! attempt was running, and a step that failed without writing `last_error`
//! (the runtime manifest download, for one) left nothing to show. The
//! status now tells a running attempt from a stopped one, a stopped attempt
//! always carries its error, and a step that stops reporting progress is
//! surfaced as `stalled` with Retry.

use std::path::Path;
use std::time::Duration;

use super::host::RuntimeHost;
use super::state::{LastError, PersistedState};

/// Code of a step that stopped reporting progress.
pub(crate) const CODE_STALLED: &str = "stalled";

/// How long a step may run without an event: downloads report progress all
/// the time; importing the distro and the workspace image runs silently.
/// The elevated WSL step is silent too and the host waits for it up to 40
/// minutes (`host_windows::ELEVATED_WAIT`), so its limit is longer: the
/// host gives up first, with its own error.
pub(crate) fn stall_limit(step: Option<&str>) -> Duration {
    match step {
        Some("rootfs_download") | Some("image_download") | Some("wsl_download") => {
            Duration::from_secs(3 * 60)
        }
        Some("wsl") => Duration::from_secs(45 * 60),
        _ => Duration::from_secs(30 * 60),
    }
}

/// A stopped partial install whose WSL was installed by the app before the
/// last Windows restart and now works: ready to continue, not "paused".
pub(crate) fn resume_after_restart(has_error: bool, launched_before_this_boot: bool) -> bool {
    !has_error && launched_before_this_boot
}

pub(crate) fn is_stalled(step: Option<&str>, since_last_event: Duration) -> bool {
    since_last_event > stall_limit(step)
}

pub(crate) fn stalled_error(step: Option<&str>) -> LastError {
    LastError {
        step: step.unwrap_or("unknown").to_string(),
        code: CODE_STALLED.to_string(),
        detail: "the step stopped responding; try again (restart the app if it stays stuck)".to_string(),
    }
}

/// State and `paused` flag for a partial install with no attempt running:
/// failed with Retry when the attempt left an error, paused otherwise.
pub(crate) fn idle_partial(has_error: bool) -> (&'static str, bool) {
    if has_error {
        ("broken", false)
    } else {
        ("not_installed", true)
    }
}

/// State shown while WSL does not work: when the last attempt failed on WSL
/// itself, its error is shown with Retry instead of a bare "not installed".
pub(crate) fn wsl_failure_state(detected: &'static str, last_error: Option<&LastError>) -> &'static str {
    let wsl_error = last_error.is_some_and(|e| matches!(e.code.as_str(), "wsl_failed" | "needs_wsl"));
    if detected == "needs_wsl" && wsl_error {
        "broken"
    } else {
        detected
    }
}

/// After an attempt ended with `code`, write the error to `state.json`
/// when the step that failed did not.
pub(crate) fn record_unreported(host: &dyn RuntimeHost, state_path: &Path, step: Option<&str>, code: &str) {
    if matches!(code, "cancelled" | "needs_reboot") {
        return;
    }
    let Ok(data) = host.read_file(state_path) else {
        return;
    };
    let Ok(mut state) = PersistedState::load(&data) else {
        return;
    };
    if state.last_error.is_some() {
        return;
    }
    let detail = match code {
        "offline" => "the agent runtime could not be downloaded; check the connection and try again",
        CODE_STALLED => "the step stopped responding; try again (restart the app if it stays stuck)",
        _ => "the agent runtime install stopped with an error; try again",
    };
    state.last_error = Some(LastError {
        step: step.unwrap_or("unknown").to_string(),
        code: code.to_string(),
        detail: detail.to_string(),
    });
    match state.to_json() {
        Ok(json) => {
            if let Err(e) = host.write_file(state_path, &json) {
                log::warn!("agent_runtime: cannot save the attempt's error: {e}");
            }
        }
        Err(e) => log::warn!("agent_runtime: cannot encode the attempt's error: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_download_is_stalled_sooner_than_an_import() {
        let five_minutes = Duration::from_secs(5 * 60);
        assert!(is_stalled(Some("rootfs_download"), five_minutes));
        assert!(!is_stalled(Some("distro_import"), five_minutes));
        assert!(!is_stalled(Some("rootfs_download"), Duration::from_secs(10)));
        assert!(is_stalled(None, Duration::from_secs(31 * 60)));
        assert!(is_stalled(Some("wsl_download"), five_minutes));
        assert!(!is_stalled(Some("wsl"), Duration::from_secs(41 * 60)));
        assert!(is_stalled(Some("wsl"), Duration::from_secs(46 * 60)));
    }

    #[test]
    fn a_restart_after_the_wsl_install_reads_as_ready_to_continue() {
        assert!(resume_after_restart(false, true));
        assert!(!resume_after_restart(true, true));
        assert!(!resume_after_restart(false, false));
    }

    #[test]
    fn a_stopped_partial_install_is_failed_or_paused_never_installing() {
        assert_eq!(idle_partial(true), ("broken", false));
        assert_eq!(idle_partial(false), ("not_installed", true));
    }

    #[test]
    fn an_attempt_that_failed_silently_leaves_its_error_in_the_state_file() {
        let host = crate::desktop::agent_runtime::tests::FakeHost::new();
        let path = Path::new("C:/stack/agent-runtime/state.json");
        let partial = PersistedState::new().to_json().expect("encode");
        host.write_file(path, &partial).expect("write");
        record_unreported(&host, path, Some("rootfs_download"), "offline");
        let state = PersistedState::load(&host.read_file(path).expect("read")).expect("decode");
        let error = state.last_error.expect("error recorded");
        assert_eq!((error.step.as_str(), error.code.as_str()), ("rootfs_download", "offline"));

        host.write_file(path, &partial).expect("write");
        record_unreported(&host, path, Some("wsl"), "cancelled");
        let state = PersistedState::load(&host.read_file(path).expect("read")).expect("decode");
        assert!(state.last_error.is_none());
    }

    #[test]
    fn a_failed_wsl_install_is_shown_as_failed_not_as_not_installed() {
        let error = LastError { step: "wsl".into(), code: "wsl_failed".into(), detail: "exit code 1".into() };
        assert_eq!(wsl_failure_state("needs_wsl", Some(&error)), "broken");
        assert_eq!(wsl_failure_state("needs_wsl", None), "needs_wsl");
        assert_eq!(wsl_failure_state("needs_reboot", Some(&error)), "needs_reboot");
    }

    #[test]
    fn the_stalled_error_names_its_step() {
        let error = stalled_error(Some("image_import"));
        assert_eq!((error.step.as_str(), error.code.as_str()), ("image_import", CODE_STALLED));
    }
}
