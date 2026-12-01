//! Tests for S1 when WSL does not work: install, repair, restart, manual
//! step and the virtualization outcome.

use std::time::{Duration, Instant};

use super::*;
use crate::desktop::agent_runtime::state::{
    LastError, WSL_MSI_SHA256, WSL_MSI_SIZE, WSL_MSI_URL,
};
use crate::desktop::agent_runtime::wsl_gate::MANUAL_DETAIL;

const INSTALL: &str = "wsl --install --no-distribution";
const REPAIR: &str = "repair /stack/agent-runtime/wsl.3.0.5.0.x64.msi";
const HCS_FAILURE: &str = "Error: 0x80370102 The virtual machine could not be started.\r\n\
     Error code: Wsl/Service/RegisterDistro/CreateVm/HCS/HCS_E_HYPERV_NOT_INSTALLED\r\n";

/// The WSL package, faked small but reported with its pinned size and hash.
fn with_msi(host: FakeHost) -> FakeHost {
    host.with_download(WSL_MSI_URL, b"msi".to_vec())
        .with_download_size(WSL_MSI_URL, WSL_MSI_SIZE)
        .with_sha256_override(WSL_MSI_SHA256)
}

/// The owner's machine: rootfs downloaded, import failed, no stamps.
fn machine_state() -> PersistedState {
    let mut ps = downloaded_state();
    ps.last_error = Some(LastError {
        step: "distro_import".into(), code: "import_failed".into(), detail: String::new(),
    });
    ps
}

fn run(host: &FakeHost) -> (Result<(), &'static str>, TestEvents) {
    let events = TestEvents::new();
    let cancel = AtomicBool::new(false);
    let result = provision::run(host, Path::new("/stack"), &events, &cancel);
    (result, events)
}

#[test]
fn this_machine_launches_the_install_at_once_then_repairs_when_it_fails() {
    let host = with_msi(FakeHost::new())
        .with_boot_time(now() - 3_600)
        .with_wsl_reboot_pending(true)
        .with_elevated_exit(1)
        .with_file("/stack/agent-runtime/state.json", machine_state().to_json().expect("json"));
    let (result, events) = run(&host);
    assert_eq!(result, Err("wsl_failed"));
    assert_eq!(host.elevated_calls(), vec![INSTALL.to_string()]);
    assert!(!events.error_codes().contains(&"needs_reboot".to_string()));
    let ps = saved_state(&host);
    assert_eq!(ps.wsl_install_failed, Some(1));
    assert!(ps.wsl_install_launched_at.is_none());

    let (result, events) = run(&host);
    assert_eq!(result, Err("needs_reboot"));
    assert_eq!(host.elevated_calls(), vec![INSTALL.to_string(), REPAIR.to_string()]);
    assert!(events.progress_steps().contains(&"wsl_download".to_string()));
    let ps = saved_state(&host);
    assert!(ps.wsl_repaired_at.is_some() && ps.wsl_install_launched_at.is_some());
    assert!(!ps.wsl_repair_wanted && ps.wsl_install_failed.is_none() && ps.last_error.is_none());
    assert!(!host.file_exists(Path::new("/stack/agent-runtime/wsl.3.0.5.0.x64.msi")));

    // The same boot: a restart is owed, nothing elevated runs again.
    let (result, _) = run(&host);
    assert_eq!(result, Err("needs_reboot"));
    assert_eq!(host.elevated_calls().len(), 2);
}

#[test]
fn the_same_boot_after_a_launch_owes_a_restart_even_when_wsl_answers() {
    let mut ps = downloaded_state();
    ps.wsl_install_launched_at = Some(now() - 60);
    let host = full_host()
        .with_boot_time(now() - 3_600)
        .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"));
    let (result, events) = run(&host);
    assert_eq!(result, Err("needs_reboot"));
    assert!(host.elevated_calls().is_empty());
    assert!(!events.progress_steps().contains(&"distro_import".to_string()));
}

#[test]
fn a_new_boot_with_wsl_working_continues_to_the_import() {
    let mut ps = downloaded_state();
    ps.wsl_install_launched_at = Some(now() - 7_200);
    ps.reboot_requested_at = Some(now() - 7_200);
    let fp = image_sha256();
    let host = full_host()
        .with_boot_time(now() - 600)
        .with_command_result("wsl", 0, &format!("ok\nFingerprint: {fp}"), "")
        .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"));
    let (result, events) = run(&host);
    assert_eq!(result, Ok(()));
    assert!(host.elevated_calls().is_empty());
    assert!(events.progress_steps().contains(&"distro_import".to_string()));
    assert!(saved_state(&host).wsl_install_launched_at.is_none());
}

#[test]
fn a_new_boot_after_an_install_with_wsl_still_broken_runs_the_repair() {
    let mut ps = downloaded_state();
    ps.wsl_install_launched_at = Some(now() - 7_200);
    let host = with_msi(FakeHost::new())
        .with_boot_time(now() - 600)
        .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"));
    assert_eq!(run(&host).0, Err("needs_reboot"));
    assert_eq!(host.elevated_calls(), vec![REPAIR.to_string()]);
}

#[test]
fn a_repair_that_did_not_help_ends_on_the_manual_step_without_prompts() {
    let mut ps = downloaded_state();
    ps.wsl_install_launched_at = Some(now() - 7_200);
    ps.wsl_repaired_at = Some(now() - 7_200);
    let host = with_msi(FakeHost::new())
        .with_boot_time(now() - 600)
        .with_file("/stack/agent-runtime/state.json", ps.to_json().expect("json"));
    for _ in 0..2 {
        assert_eq!(run(&host).0, Err("wsl_failed"));
        let error = saved_state(&host).last_error.expect("error");
        assert_eq!(error.detail, MANUAL_DETAIL);
    }
    assert!(host.elevated_calls().is_empty());
}

#[test]
fn a_failed_repair_script_is_wsl_failed_and_the_repair_stays_next() {
    let host = with_msi(FakeHost::new())
        .with_boot_time(now() - 3_600)
        .with_elevated_exit(1)
        .with_repair_exit(11);
    assert_eq!(run(&host).0, Err("wsl_failed"));
    assert_eq!(run(&host).0, Err("wsl_failed"));
    let ps = saved_state(&host);
    assert!(ps.last_error.expect("error").detail.contains("could not be installed"));
    assert!(ps.wsl_install_launched_at.is_none() && ps.wsl_repaired_at.is_none());
    assert!(ps.wsl_repair_wanted);
    assert_eq!(run(&host).0, Err("wsl_failed"));
    assert_eq!(host.elevated_calls(), vec![INSTALL.to_string(), REPAIR.to_string(), REPAIR.to_string()]);
}

#[test]
fn a_virtual_machine_that_cannot_start_asks_for_the_repair_then_for_the_firmware() {
    let host = with_msi(full_host())
        .with_boot_time(now() - 3_600)
        .with_command_result("wsl", -1, HCS_FAILURE, "")
        .with_file("/stack/agent-runtime/state.json", downloaded_state().to_json().expect("json"));
    assert_eq!(run(&host).0, Err("needs_wsl"));
    assert!(saved_state(&host).wsl_repair_wanted);
    assert_eq!(run(&host).0, Err("needs_reboot"));
    assert_eq!(host.elevated_calls(), vec![REPAIR.to_string()]);

    // Windows restarted after the repair; the import fails the same way.
    let after = saved_state(&host);
    let host = full_host()
        .with_boot_time(now() + 5)
        .with_command_result("wsl", -1, HCS_FAILURE, "")
        .with_file("/stack/agent-runtime/state.json", after.to_json().expect("json"));
    assert_eq!(run(&host).0, Err("needs_virtualization"));
    let error = saved_state(&host).last_error.expect("error");
    assert_eq!(error.code, "needs_virtualization");
    assert!(error.detail.contains("BIOS/UEFI") && error.detail.contains("0x80370102"), "{}", error.detail);
    assert_eq!(run(&host).0, Err("needs_virtualization"));
    assert!(host.elevated_calls().is_empty());
}

#[test]
fn cancel_during_the_elevated_wait_returns_promptly_and_keeps_the_stamp() {
    let host = FakeHost::new().with_boot_time(now() - 3_600).with_elevated_blocking();
    let events = TestEvents::new();
    let cancel = AtomicBool::new(false);
    let (result, took) = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let started = Instant::now();
        let result = provision::run(&host, Path::new("/stack"), &events, &cancel);
        (result, started.elapsed())
    });
    assert_eq!(result, Err("cancelled"));
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert!(saved_state(&host).wsl_install_launched_at.is_some());

    // The install may still be running: the next attempt owes a restart.
    cancel.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(provision::run(&host, Path::new("/stack"), &events, &cancel), Err("needs_reboot"));
    assert_eq!(host.elevated_calls().len(), 1);
}

#[test]
fn the_attempt_writes_its_own_log() {
    let host = FakeHost::new().with_boot_time(now() - 3_600).with_elevated_exit(1);
    assert_eq!(run(&host).0, Err("wsl_failed"));
    let log = host.read_file(Path::new("/stack/logs/agent-runtime.log")).expect("log");
    let text = String::from_utf8(log).expect("utf8");
    assert!(text.contains("wsl gate: Install"), "{text}");
    assert!(text.contains("elevated wsl --install --no-distribution: Ok(1)"), "{text}");
    assert!(text.contains("attempt ended: Err(\"wsl_failed\")"), "{text}");
}
