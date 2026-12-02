//! Tests for an install of another runtime version, kept downloads and the
//! workspace image import against a cold-started distro.

use super::*;
use crate::desktop::agent_runtime::state::{ReadyMarker, PINNED_RUNTIME_VERSION};

const STATE: &str = "/stack/agent-runtime/state.json";
const MARKER: &str = "/stack/agent-runtime/ready.json";
const VHDX: &str = "/stack/agent-runtime/distro/ext4.vhdx";
const LOG: &str = "/stack/logs/agent-runtime.log";

fn run(host: &FakeHost) -> Result<(), &'static str> {
    let events = TestEvents::new();
    let cancel = AtomicBool::new(false);
    provision::run(host, Path::new("/stack"), &events, &cancel)
}

fn old_marker() -> Vec<u8> {
    serde_json::to_vec(&ReadyMarker {
        schema_version: 1,
        runtime_version: "0.9.0".into(),
        distro: "GeneralBotsLite".into(),
        ..ReadyMarker::default()
    })
    .expect("json")
}

/// A finished install of runtime 0.9.0.
fn old_state() -> PersistedState {
    let mut ps = PersistedState::new();
    ps.completed_step = Some(ProvisionStep::Done);
    ps.runtime_version = "0.9.0".into();
    ps.release_tag = "gbgov-agent-runtime-v0.9.0".into();
    ps.rootfs_file = Some("old-rootfs.tar.gz".into());
    ps.image_file = Some("old-image.tar.xz".into());
    ps
}

/// Our distro registered inside our folder with its disk.
fn with_our_distro(host: FakeHost) -> FakeHost {
    host.with_distro("GeneralBotsLite", "/stack/agent-runtime/distro")
        .with_file(VHDX, b"disk".to_vec())
}

fn answers_ok(host: FakeHost) -> FakeHost {
    let fp = image_sha256();
    host.with_command_result("wsl", 0, &format!("ok\nFingerprint: {fp}"), "")
}

/// The old distro is unregistered before a fresh import.
fn assert_fresh_import(host: &FakeHost) {
    let commands = host.commands();
    let unregister = commands.iter().position(|c| c == "--unregister GeneralBotsLite");
    let import = commands.iter().position(|c| c.starts_with("--import GeneralBotsLite"));
    assert!(unregister.is_some() && import.is_some() && unregister < import, "{commands:?}");
    let ps = saved_state(host);
    assert_eq!(ps.runtime_version, PINNED_RUNTIME_VERSION);
    assert_eq!(ps.completed_step, Some(ProvisionStep::Done));
    assert!(!ps.old_distro_pending);
    let marker: ReadyMarker =
        serde_json::from_slice(&host.read_file(Path::new(MARKER)).expect("marker")).expect("json");
    assert_eq!(marker.runtime_version, PINNED_RUNTIME_VERSION);
}

#[test]
fn an_old_runtime_state_with_its_distro_starts_over_with_a_fresh_import() {
    let host = answers_ok(with_our_distro(full_host()))
        .with_file(STATE, old_state().to_json().expect("json"))
        .with_file(MARKER, old_marker())
        .with_file("/stack/agent-runtime/old-rootfs.tar.gz", b"old".to_vec());
    assert_eq!(run(&host), Ok(()));
    assert_fresh_import(&host);
    assert!(!host.file_exists(Path::new("/stack/agent-runtime/old-rootfs.tar.gz")));
}

#[test]
fn our_distro_without_a_state_file_starts_over_with_a_fresh_import() {
    let host = answers_ok(with_our_distro(full_host()));
    assert_eq!(run(&host), Ok(()));
    assert_fresh_import(&host);
}

#[test]
fn a_distro_with_our_name_elsewhere_is_never_unregistered_on_a_version_change() {
    let host = answers_ok(full_host())
        .with_distro("GeneralBotsLite", "/other/location")
        .with_file(STATE, old_state().to_json().expect("json"));
    assert_eq!(run(&host), Err("import_failed"));
    assert!(!host.commands().iter().any(|c| c.starts_with("--unregister")));
}

#[test]
fn an_old_runtime_with_broken_wsl_unregisters_once_wsl_works() {
    let host = with_msi(with_our_distro(FakeHost::new()))
        .with_boot_time(now() - 3_600)
        .with_file(STATE, old_state().to_json().expect("json"))
        .with_file(MARKER, old_marker());
    assert_eq!(run(&host), Err("needs_reboot"));
    assert!(host.commands().is_empty());
    let ps = saved_state(&host);
    assert!(ps.old_distro_pending && ps.completed_step < Some(ProvisionStep::RootfsDownload));
    assert_eq!(ps.runtime_version, PINNED_RUNTIME_VERSION);
    assert!(!host.file_exists(Path::new(MARKER)));

    // Windows restarted and WSL works: the old distro goes, then the import.
    let host = answers_ok(with_our_distro(full_host()))
        .with_boot_time(now() + 5)
        .with_file(STATE, ps.to_json().expect("json"));
    assert_eq!(run(&host), Ok(()));
    assert_fresh_import(&host);
}

#[test]
fn a_rootfs_already_on_disk_and_verified_is_not_downloaded_again() {
    let host = answers_ok(full_host())
        .with_download(&rootfs_url(), b"wrong_data".to_vec())
        .with_file("/stack/agent-runtime/rootfs.tar.gz", rootfs_data());
    assert_eq!(run(&host), Ok(()));
}

/// Download done, distro imported and booted: only the image is left.
fn booted_host() -> FakeHost {
    let mut ps = downloaded_state();
    ps.completed_step = Some(ProvisionStep::FirstBoot);
    full_host()
        .with_file(STATE, ps.to_json().expect("json"))
        .with_command_result("wslpath", 0, "/mnt/c/stack/agent-runtime/image.tar.xz
", "")
}

fn image_imports(host: &FakeHost) -> usize {
    host.commands().iter().filter(|c| c.contains("incus image import")).count()
}

#[test]
fn an_image_already_imported_with_the_pinned_fingerprint_is_kept() {
    let fp = image_sha256();
    let host = booted_host()
        .with_download(&image_url(), b"a download would fail its checksum".to_vec())
        .with_command_result("image info", 0, &format!("Fingerprint: {fp}"), "");
    assert_eq!(run(&host), Ok(()));
    assert_eq!(image_imports(&host), 0);
    assert!(host.commands().iter().any(|c| c.contains("incus admin waitready --timeout=120")));
}

#[test]
fn another_image_under_our_alias_is_deleted_before_the_import() {
    let pinned = format!("Fingerprint: {}", image_sha256());
    let host = booted_host()
        .with_command_results("image info", &[
            (0, "Fingerprint: 0123other", ""),
            (0, pinned.as_str(), ""),
        ]);
    assert_eq!(run(&host), Ok(()));
    let commands = host.commands();
    let delete = commands.iter().position(|c| c.ends_with("incus image delete gb-workspace-office"));
    let import = commands.iter().position(|c| c.contains("incus image import"));
    assert!(delete.is_some() && import.is_some() && delete < import, "{commands:?}");
}

#[test]
fn an_import_that_lost_the_daemon_waits_and_retries_once() {
    let pinned = format!("Fingerprint: {}", image_sha256());
    let host = booted_host()
        .with_command_results("image info", &[
            (1, "", "Error: Image not found"),
            (1, "", "Error: Image not found"),
            (0, pinned.as_str(), ""),
        ])
        .with_command_results("image import", &[
            (1, "", "Error: Get \"http://unix.socket/1.0\": EOF"),
            (0, "", ""),
        ]);
    assert_eq!(run(&host), Ok(()));
    assert_eq!(image_imports(&host), 2);
    let waits = host.commands().iter().filter(|c| c.contains("admin waitready")).count();
    assert_eq!(waits, 3);
    let log = String::from_utf8(host.read_file(Path::new(LOG)).expect("log")).expect("utf8");
    assert!(log.contains("incus image import (retry)"), "{log}");
}

#[test]
fn an_import_that_fails_twice_on_the_daemon_is_import_failed() {
    let host = booted_host()
        .with_command_result("image info", 1, "", "Error: Image not found")
        .with_command_result("image import", 1, "", "Error: Get \"http://unix.socket/1.0\": EOF");
    assert_eq!(run(&host), Err("import_failed"));
    assert_eq!(image_imports(&host), 2);
    let error = saved_state(&host).last_error.expect("error");
    assert_eq!((error.step.as_str(), error.code.as_str()), ("image_import", "import_failed"));
}

#[test]
fn an_incus_service_that_never_starts_is_import_failed_with_its_line() {
    let host = booted_host()
        .with_command_result("admin waitready", 1, "", "Error: Daemon still not running after 120s timeout");
    assert_eq!(run(&host), Err("import_failed"));
    assert_eq!(image_imports(&host), 0);
    let error = saved_state(&host).last_error.expect("error");
    assert_eq!(
        error.detail,
        "the Incus service did not start: Error: Daemon still not running after 120s timeout"
    );
}

#[test]
fn the_imported_distro_is_stopped_before_it_is_made_sparse() {
    let host = answers_ok(full_host()).with_file(STATE, downloaded_state().to_json().expect("json"));
    assert_eq!(run(&host), Ok(()));
    let commands = host.commands();
    let terminate = commands.iter().position(|c| c == "--terminate GeneralBotsLite");
    let sparse = commands.iter().position(|c| c.starts_with("--manage GeneralBotsLite --set-sparse"));
    assert!(terminate.is_some() && sparse.is_some() && terminate < sparse, "{commands:?}");
}
