//! Detection of the agent runtime state without admin rights.
//!
//! Checks, in order: architecture, Windows build, WSL policy, WSL installed,
//! virtualization, reboot pending, distro registered, ready.json valid, and
//! whether a manual `AGENT_INCUS_BIN` is set (which makes everything a
//! no-op report of `managed=false`).

use std::path::Path;

use super::host::RuntimeHost;
use super::wsl_gate::{wsl_gate, WslGate};
use super::state::{
    other_runtime_version, DetectionState, ReadyMarker, RuntimeStatus, DISTRO_NAME, MIN_BUILD,
    PINNED_RUNTIME_VERSION,
};

/// Full detection result.
pub(crate) struct Detection {
    pub state: DetectionState,
    pub detail: Option<String>,
    pub managed: bool,
    pub runtime_version: Option<String>,
    pub needs_admin: bool,
    pub needs_reboot: bool,
}

/// Run detection against the given host.
pub(crate) fn detect(host: &dyn RuntimeHost, stack: &std::path::Path) -> Detection {
    // A person's own AGENT_INCUS_BIN means a manual setup: report it, offer
    // nothing.  The wave-1 agent_env module only sets it when the bundled
    // wrapper exists; a user override always wins.
    if host.env("AGENT_INCUS_BIN").is_some() {
        // Check if it was set by the product (GBO_AGENT_RUNTIME_MARKER also set)
        // or by the person (marker not set = manual).
        if host.env("GBO_AGENT_RUNTIME_MARKER").is_none() {
            return Detection {
                state: DetectionState::Ready,
                detail: Some("manual AGENT_INCUS_BIN".into()),
                managed: false,
                runtime_version: None,
                needs_admin: false,
                needs_reboot: false,
            };
        }
    }

    if host.arch() != "x86_64" {
        return Detection {
            state: DetectionState::Unsupported,
            detail: Some(format!("architecture {} not supported", host.arch())),
            managed: true,
            runtime_version: None,
            needs_admin: false,
            needs_reboot: false,
        };
    }

    let build = host.os_build();
    if build < MIN_BUILD {
        return Detection {
            state: DetectionState::Unsupported,
            detail: Some(format!("Windows build {build} < {MIN_BUILD}")),
            managed: true,
            runtime_version: None,
            needs_admin: false,
            needs_reboot: false,
        };
    }

    if host.wsl_policy_blocked() {
        return Detection {
            state: DetectionState::PolicyBlocked,
            detail: Some("machine policy forbids WSL".into()),
            managed: true,
            runtime_version: None,
            needs_admin: false,
            needs_reboot: false,
        };
    }

    if !host.virtualization_available() {
        return Detection {
            state: DetectionState::NeedsVirtualization,
            detail: Some("hardware virtualization not available".into()),
            managed: true,
            runtime_version: None,
            needs_admin: false,
            needs_reboot: false,
        };
    }

    // The persisted state of an install attempt, when there is one.
    let state_path = stack
        .join("agent-runtime")
        .join("state.json");
    let persisted = host
        .read_file(&state_path)
        .ok()
        .and_then(|data| super::state::PersistedState::load(&data).ok());

    // WSL decides before any step of a partial install: a partial install
    // whose WSL does not work needs a restart or WSL, never "installing".
    match wsl_gate(host, persisted.as_ref()) {
        WslGate::Ready => {}
        WslGate::RebootOwed => {
            return Detection {
                state: DetectionState::NeedsReboot,
                detail: Some("WSL install pending reboot".into()),
                managed: true,
                runtime_version: None,
                needs_admin: false,
                needs_reboot: true,
            };
        }
        gate @ (WslGate::Repair | WslGate::Manual) => {
            return Detection {
                state: DetectionState::NeedsWsl,
                detail: Some("WSL2 is not installed".into()),
                managed: true,
                runtime_version: None,
                needs_admin: gate != WslGate::Manual,
                needs_reboot: false,
            };
        }
    }

    // A restart Windows Update has pending is not ours to ask for: the
    // stamps in state.json decided above.

    // An install (complete or partial) of another runtime version is not
    // offered as ready: the next install starts over for the pinned one.
    let marker_path = stack
        .join("agent-runtime")
        .join("ready.json");
    let marker = read_marker(host, &marker_path);
    let state_version = persisted.as_ref().map(|p| p.runtime_version.as_str());
    if let Some(old) = other_runtime_version(state_version, marker.as_ref()) {
        return Detection {
            state: DetectionState::NotInstalled,
            detail: Some(format!(
                "agent runtime {old} is on disk; version {PINNED_RUNTIME_VERSION} must be installed"
            )),
            managed: true,
            runtime_version: Some(old),
            needs_admin: false,
            needs_reboot: false,
        };
    }

    // A persisted state.json short of Done: an installation in progress.
    if let Some(persisted) = persisted {
        if persisted.completed_step != Some(super::state::ProvisionStep::Done) {
            return Detection {
                state: DetectionState::Installing,
                detail: Some("provisioning in progress".into()),
                managed: true,
                runtime_version: None,
                needs_admin: false,
                needs_reboot: false,
            };
        }
    }

    if !host.distro_registered(DISTRO_NAME) {
        return Detection {
            state: DetectionState::NotInstalled,
            detail: Some(format!("distro {DISTRO_NAME} not registered")),
            managed: true,
            runtime_version: None,
            needs_admin: false,
            needs_reboot: false,
        };
    }

    // Check the ready.json marker.
    match marker {
        Some(marker) if marker.is_valid() => Detection {
            state: DetectionState::Ready,
            detail: None,
            managed: true,
            runtime_version: Some(marker.runtime_version),
            needs_admin: false,
            needs_reboot: false,
        },
        Some(_) => Detection {
            state: DetectionState::Broken,
            detail: Some("ready.json has invalid content".into()),
            managed: true,
            runtime_version: None,
            needs_admin: false,
            needs_reboot: false,
        },
        None => Detection {
            state: DetectionState::NotInstalled,
            detail: Some("ready.json not found".into()),
            managed: true,
            runtime_version: None,
            needs_admin: false,
            needs_reboot: false,
        },
    }
}

/// Build the status response from a detection result.
pub(crate) fn status_from_detection(d: &Detection) -> RuntimeStatus {
    RuntimeStatus {
        state: d.state.as_str(),
        detail: d.detail.clone(),
        runtime_version: d.runtime_version.clone(),
        available_version: Some(PINNED_RUNTIME_VERSION.to_string()),
        download_bytes: 0,
        disk_bytes: 0,
        needs_admin: d.needs_admin,
        needs_reboot: d.needs_reboot,
        managed: d.managed,
        last_error: None,
        step: None,
        percent: None,
        done_bytes: 0,
        total_bytes: 0,
        paused: false,
        resume_after_restart: false,
    }
}

pub(crate) fn read_marker(host: &dyn RuntimeHost, path: &Path) -> Option<ReadyMarker> {
    if !host.file_exists(path) {
        return None;
    }
    let data = host.read_file(path).ok()?;
    serde_json::from_slice(&data).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::agent_runtime::tests::FakeHost;

    #[test]
    fn manual_incus_bin_reports_unmanaged() {
        let host = FakeHost::new()
            .with_env("AGENT_INCUS_BIN", "/usr/bin/incus");
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::Ready);
        assert!(!d.managed);
    }

    #[test]
    fn product_incus_bin_still_checks_marker() {
        let host = FakeHost::new()
            .with_env("AGENT_INCUS_BIN", "/app/incus.exe")
            .with_env("GBO_AGENT_RUNTIME_MARKER", "/stack/agent-runtime/ready.json")
            .with_arch("x86_64")
            .with_os_build(22000)
            .with_wsl_installed(true);
        let d = detect(&host, std::path::Path::new("/stack"));
        // No distro, no marker -> NotInstalled
        assert_eq!(d.state, DetectionState::NotInstalled);
        assert!(d.managed);
    }

    #[test]
    fn wrong_arch_is_unsupported() {
        let host = FakeHost::new().with_arch("aarch64");
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::Unsupported);
    }

    #[test]
    fn old_build_is_unsupported() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(18362);
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::Unsupported);
    }

    #[test]
    fn policy_blocked() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(22000)
            .with_wsl_policy_blocked(true);
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::PolicyBlocked);
    }

    #[test]
    fn needs_virtualization() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(22000)
            .with_virtualization(false);
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::NeedsVirtualization);
    }

    #[test]
    fn needs_wsl() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(22000);
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::NeedsWsl);
        assert!(d.needs_admin);
    }

    #[test]
    fn a_windows_update_restart_alone_never_asks_for_a_restart() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(22000)
            .with_boot_time(1_000)
            .with_wsl_reboot_pending(true);
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::NeedsWsl);
        assert!(!d.needs_reboot);

        let mut ps = crate::desktop::agent_runtime::state::PersistedState::new();
        ps.completed_step = Some(crate::desktop::agent_runtime::state::ProvisionStep::RootfsDownload);
        let host = FakeHost::new()
            .with_wsl_installed(true)
            .with_wsl_reboot_pending(true)
            .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"));
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::Installing);
    }

    #[test]
    fn partial_install_without_working_wsl_is_never_installing() {
        let mut ps = crate::desktop::agent_runtime::state::PersistedState::new();
        ps.completed_step = Some(crate::desktop::agent_runtime::state::ProvisionStep::RootfsDownload);
        let host = FakeHost::new()
            .with_boot_time(1_000)
            .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"));
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::NeedsWsl);

        ps.wsl_install_launched_at = Some(2_000);
        let host = FakeHost::new()
            .with_boot_time(1_000)
            .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"));
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::NeedsReboot);
        assert!(d.needs_reboot);
    }

    #[test]
    fn not_installed_when_distro_missing() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(22000)
            .with_wsl_installed(true);
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::NotInstalled);
    }

    fn marker_of(version: &str) -> Vec<u8> {
        serde_json::to_vec(&ReadyMarker {
            schema_version: 1,
            runtime_version: version.into(),
            distro: "GeneralBotsLite".into(),
            installed_at: "2026-01-01T00:00:00Z".into(),
            release_tag: format!("gbgov-agent-runtime-v{version}"),
            image_fingerprint: "abc".into(),
        })
        .expect("json")
    }

    #[test]
    fn ready_when_distro_and_marker_ok() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(22000)
            .with_wsl_installed(true)
            .with_distro("GeneralBotsLite", "/stack/agent-runtime/distro")
            .with_file("/stack/agent-runtime/ready.json", marker_of(PINNED_RUNTIME_VERSION));
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::Ready);
        assert!(d.managed);
        assert_eq!(d.runtime_version.as_deref(), Some(PINNED_RUNTIME_VERSION));
    }

    #[test]
    fn an_install_of_another_runtime_version_is_not_installed() {
        use crate::desktop::agent_runtime::state::{PersistedState, ProvisionStep};
        let mut ps = PersistedState::new();
        ps.completed_step = Some(ProvisionStep::Done);
        ps.runtime_version = "0.9.0".into();
        let host = FakeHost::new()
            .with_wsl_installed(true)
            .with_distro("GeneralBotsLite", "/stack/agent-runtime/distro")
            .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"))
            .with_file("/stack/agent-runtime/ready.json", marker_of("0.9.0"));
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::NotInstalled);
        assert_eq!(d.runtime_version.as_deref(), Some("0.9.0"));
        assert!(d.detail.as_deref().is_some_and(|t| t.contains(PINNED_RUNTIME_VERSION)));

        // A marker of another version without a state file says the same.
        let host = FakeHost::new()
            .with_wsl_installed(true)
            .with_distro("GeneralBotsLite", "/stack/agent-runtime/distro")
            .with_file("/stack/agent-runtime/ready.json", marker_of("0.9.0"));
        assert_eq!(detect(&host, std::path::Path::new("/stack")).state, DetectionState::NotInstalled);
    }

    #[test]
    fn broken_when_marker_invalid() {
        let host = FakeHost::new()
            .with_arch("x86_64")
            .with_os_build(22000)
            .with_wsl_installed(true)
            .with_distro("GeneralBotsLite", "/stack/agent-runtime/distro")
            .with_file("/stack/agent-runtime/ready.json", b"{}".to_vec());
        let d = detect(&host, std::path::Path::new("/stack"));
        assert_eq!(d.state, DetectionState::Broken);
    }
}
