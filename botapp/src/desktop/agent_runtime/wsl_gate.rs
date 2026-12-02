//! Whether WSL works before any step that needs it, and how to read what
//! `wsl.exe` prints when it does not.
//!
//! The stamps in `state.json` decide, never the Windows "restart pending"
//! key (Windows Update sets it too):
//! - an install or repair launched in the current boot owes a restart, even
//!   when `wsl --status` already answers;
//! - WSL broken, or seen broken by an import: download the pinned WSL
//!   package and repair.  `wsl --install` is never used: it depends on the
//!   Store stub, which is what is broken on the machines that need it, and
//!   it cost a prompt and minutes before the package path ran anyway;
//! - WSL broken after a repair and a restart, or after
//!   `MAX_REPAIR_FAILURES` failed repairs: stop and name the manual step, so
//!   an attempt never loops on prompts or restarts.
//!
//! `wsl_install_failed` in a state written by an older version only adds
//! to the log: such a state goes to the repair like any broken WSL.

use std::io;

use super::host::RuntimeHost;
use super::state::PersistedState;

/// Text of the `needs_reboot` error (the UI shows its own sentence).
pub(crate) const REBOOT_DETAIL: &str =
    "restart Windows to finish installing WSL, then try again";

/// WSL still does not work after the automatic repair and a restart.
pub(crate) const MANUAL_DETAIL: &str =
    "the automatic WSL repair did not work; install WSL from the Microsoft Store, \
     or run wsl --install in an administrator terminal, then try again";

/// WSL works but cannot start a virtual machine after the repair.
pub(crate) const VIRTUALIZATION_DETAIL: &str =
    "virtualization is off: enable it in the computer's firmware settings (BIOS/UEFI), then try again";

/// Longest wsl output line carried in an error detail.
pub(crate) const DETAIL_MAX_CHARS: usize = 200;

/// Exit codes of the elevated repair script: 10 checksum; a failed tool
/// adds its own code (1..=`REPAIR_CODE_MAX`) to its base, or
/// `REPAIR_CODE_UNEXPECTED` when its code is outside that range.
pub(crate) const REPAIR_EXIT_CHECKSUM: i32 = 10;
pub(crate) const REPAIR_EXIT_MSI_BASE: i32 = 10_000;
pub(crate) const REPAIR_EXIT_FEATURE_BASE: i32 = 20_000;
pub(crate) const REPAIR_CODE_MAX: i32 = 9_998;
pub(crate) const REPAIR_CODE_UNEXPECTED: i32 = 9_999;

/// Failed repairs after which only the manual step is left.
pub(crate) const MAX_REPAIR_FAILURES: u32 = 2;

/// `ERROR_CANCELLED`: the administrator prompt was refused or closed.
const ERROR_CANCELLED: i32 = 1223;

/// Words in wsl's output that mean WSL itself does not work (not installed,
/// class not registered, optional feature off, virtualization off).  Error
/// tags are the same in every Windows language.
const WSL_BROKEN_MARKERS: [&str; 10] = [
    "regdb_e_classnotreg",
    "wsl/callmsi",
    "wsl_e_wsl_optional_component_required",
    "hcs_e_hyperv_not_installed",
    "0x80370102",
    "0x8007019e",
    "0x800701bc",
    "class not registered",
    "classe n\u{e3}o registrada",
    "--install",
];

/// Markers of a virtual machine that cannot start (firmware virtualization).
const VIRTUALIZATION_MARKERS: [&str; 2] = ["hcs_e_hyperv_not_installed", "0x80370102"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WslGate {
    /// WSL works.
    Ready,
    /// An install or repair ran in this boot: Windows must restart first.
    RebootOwed,
    /// WSL does not work: install the pinned WSL package.
    Repair,
    /// The repair ran and WSL still does not work: only a manual step is left.
    Manual,
}

pub(crate) fn wsl_gate(h: &dyn RuntimeHost, st: Option<&PersistedState>) -> WslGate {
    let launched = st.and_then(|s| s.wsl_install_launched_at);
    if launched_this_boot(h, launched) {
        return WslGate::RebootOwed;
    }
    let repaired = st.is_some_and(|s| s.wsl_repaired_at.is_some());
    let gave_up = st.is_some_and(repairs_exhausted);
    if st.is_some_and(|s| s.wsl_repair_wanted) && !repaired && !gave_up {
        return WslGate::Repair;
    }
    if h.wsl_installed() {
        return WslGate::Ready;
    }
    if repaired || gave_up {
        return WslGate::Manual;
    }
    WslGate::Repair
}

/// The inputs `wsl_gate` used, for the runtime log.
pub(crate) fn gate_inputs(h: &dyn RuntimeHost, st: &PersistedState) -> String {
    format!(
        "boot={:?} launched={:?} install_failed={:?} repair_wanted={} repaired={:?} repair_failures={} last_repair_exit={:?} wsl_installed={} restart_pending_key={}",
        h.boot_time_unix(), st.wsl_install_launched_at, st.wsl_install_failed,
        st.wsl_repair_wanted, st.wsl_repaired_at, st.wsl_repair_failures,
        st.wsl_repair_last_exit, h.wsl_installed(), h.wsl_reboot_pending(),
    )
}

/// The repair failed `MAX_REPAIR_FAILURES` times: it is not tried again.
pub(crate) fn repairs_exhausted(st: &PersistedState) -> bool {
    st.wsl_repair_failures >= MAX_REPAIR_FAILURES
}

/// Whether the stamp is from the current boot.  Without a boot time the
/// Windows "restart pending" key is the only hint left.
fn launched_this_boot(h: &dyn RuntimeHost, launched: Option<i64>) -> bool {
    match (launched, h.boot_time_unix()) {
        (Some(at), Some(booted)) => at >= booted,
        (Some(_), None) => h.wsl_reboot_pending(),
        (None, _) => false,
    }
}

/// Plain detail for an elevated step that could not run to the end.
pub(crate) fn elevation_error_detail(e: &io::Error) -> String {
    if e.raw_os_error() == Some(ERROR_CANCELLED) {
        return "the administrator permission prompt was refused or closed".to_string();
    }
    if e.kind() == io::ErrorKind::TimedOut {
        return "the WSL install did not finish in time".to_string();
    }
    format!("the WSL install could not be started: {e}")
}

/// Which part of the repair failed, with the tool's own code when the
/// script could carry it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepairFailure {
    Checksum,
    Msi(Option<i32>),
    Feature(Option<i32>),
    Other(i32),
}

/// The tool code behind `exit` when it lies in `base`'s range.
fn tool_code(exit: i32, base: i32) -> Option<Option<i32>> {
    match exit.checked_sub(base)? {
        code @ 1..=REPAIR_CODE_MAX => Some(Some(code)),
        REPAIR_CODE_UNEXPECTED => Some(None),
        _ => None,
    }
}

pub(crate) fn repair_failure(exit_code: i32) -> RepairFailure {
    if exit_code == REPAIR_EXIT_CHECKSUM {
        return RepairFailure::Checksum;
    }
    if let Some(code) = tool_code(exit_code, REPAIR_EXIT_MSI_BASE) {
        return RepairFailure::Msi(code);
    }
    if let Some(code) = tool_code(exit_code, REPAIR_EXIT_FEATURE_BASE) {
        return RepairFailure::Feature(code);
    }
    RepairFailure::Other(exit_code)
}

/// The failed tool and its code, e.g. "Windows Installer code 1603".
pub(crate) fn repair_exit_text(exit_code: i32) -> String {
    match repair_failure(exit_code) {
        RepairFailure::Checksum => "the copied package did not match its checksum".to_string(),
        RepairFailure::Msi(Some(code)) => format!("Windows Installer code {code}"),
        RepairFailure::Msi(None) => "Windows Installer returned an unexpected code".to_string(),
        RepairFailure::Feature(Some(code)) => format!("DISM code {code}"),
        RepairFailure::Feature(None) => "DISM returned an unexpected code".to_string(),
        RepairFailure::Other(code) => format!("exit code {code}"),
    }
}

/// Plain detail naming the part of the repair that failed.  The first
/// words are the phrases the UI matches.
pub(crate) fn repair_failure_detail(exit_code: i32) -> String {
    let text = repair_exit_text(exit_code);
    match repair_failure(exit_code) {
        RepairFailure::Checksum => "WSL repair: the WSL package did not match its checksum".to_string(),
        RepairFailure::Msi(_) => format!("WSL repair: the WSL package could not be installed ({text})"),
        RepairFailure::Feature(_) => {
            format!("WSL repair: the Virtual Machine Platform feature could not be enabled ({text})")
        }
        RepairFailure::Other(code) => format!("WSL repair: the repair stopped with exit code {code}"),
    }
}

/// The manual step, with the last failed repair's code when there was one.
pub(crate) fn manual_detail(last_repair_exit: Option<i32>) -> String {
    match last_repair_exit {
        Some(exit) => format!("{MANUAL_DETAIL} (the last repair failed: {})", repair_exit_text(exit)),
        None => MANUAL_DETAIL.to_string(),
    }
}

/// Decode what a Windows console program printed: UTF-8, or UTF-16LE when
/// the bytes hold NULs (wsl.exe ignores `WSL_UTF8` in some failures).
pub(crate) fn decode_output(bytes: &[u8]) -> String {
    if !bytes.contains(&0) {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    const BOM: [u8; 2] = [0xFF, 0xFE];
    let body = bytes.strip_prefix(&BOM[..]).unwrap_or(bytes);
    let units: Vec<u16> = body
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units).replace('\0', "")
}

pub(crate) fn clean_line(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

fn meaningful_lines<'a>(stderr: &'a str, stdout: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    stderr.lines().chain(stdout.lines()).map(clean_line).filter(|l| !l.is_empty())
}

fn is_error_tag(word: &str) -> bool {
    word.starts_with("Wsl/")
        || word.starts_with("WSL_E_")
        || word.starts_with("HCS_E_")
        || (word.starts_with("0x8") && word.len() == 10)
}

/// The first non-empty line wsl printed, with its error tag when the tag
/// is on another line, at most `DETAIL_MAX_CHARS` characters.
pub(crate) fn first_meaningful_line(stderr: &str, stdout: &str) -> String {
    let Some(first) = meaningful_lines(stderr, stdout).next() else {
        return String::new();
    };
    let mut text = first.to_string();
    let tag = meaningful_lines(stderr, stdout)
        .flat_map(str::split_whitespace)
        .find(|w| is_error_tag(w));
    if let Some(tag) = tag {
        if !text.contains(tag) {
            text.push_str(" [");
            text.push_str(tag);
            text.push(']');
        }
    }
    text.chars().take(DETAIL_MAX_CHARS).collect()
}

/// Error detail for a failed wsl command: wsl's own first line when it
/// printed one, else the exit code.
pub(crate) fn failure_detail(what: &str, exit: i32, stderr: &str, stdout: &str) -> String {
    let line = first_meaningful_line(stderr, stdout);
    if line.is_empty() {
        format!("{what} failed (exit code {exit})")
    } else {
        format!("{what} failed: {line}")
    }
}

fn output_has(stderr: &str, stdout: &str, markers: &[&str]) -> bool {
    let text = format!("{stderr}\n{stdout}").to_lowercase();
    markers.iter().any(|m| text.contains(m))
}

/// Whether the output shows that WSL itself does not work.
pub(crate) fn wsl_broken(stderr: &str, stdout: &str) -> bool {
    output_has(stderr, stdout, &WSL_BROKEN_MARKERS)
}

/// Whether the output shows that no virtual machine can start.
pub(crate) fn virtualization_failure(stderr: &str, stdout: &str) -> bool {
    output_has(stderr, stdout, &VIRTUALIZATION_MARKERS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::agent_runtime::tests::FakeHost;

    const CLASS_NOT_REG: &str =
        "Classe n\u{e3}o registrada\r\nC\u{f3}digo de erro: Wsl/CallMsi/Install/REGDB_E_CLASSNOTREG\r\n";

    #[test]
    fn working_wsl_is_ready_whatever_the_restart_key_says() {
        let host = FakeHost::new().with_wsl_installed(true).with_wsl_reboot_pending(true);
        assert_eq!(wsl_gate(&host, None), WslGate::Ready);
    }

    #[test]
    fn missing_wsl_without_history_repairs_even_with_a_pending_restart() {
        let host = FakeHost::new().with_boot_time(1_000).with_wsl_reboot_pending(true);
        assert_eq!(wsl_gate(&host, None), WslGate::Repair);
        assert_eq!(wsl_gate(&host, Some(&PersistedState::new())), WslGate::Repair);
    }

    #[test]
    fn an_old_state_from_a_failed_wsl_install_goes_to_the_repair() {
        let state: PersistedState = serde_json::from_str(
            r#"{"completed_step":null,"rootfs_file":null,"rootfs_sha256":null,
                "image_file":null,"image_sha256":null,
                "release_tag":"gbgov-agent-runtime-v1.0.1","runtime_version":"1.0.1",
                "wsl_install_failed":-1}"#,
        )
        .expect("old state loads");
        assert_eq!(state.wsl_install_failed, Some(-1));
        let host = FakeHost::new().with_boot_time(5_000);
        assert_eq!(wsl_gate(&host, Some(&state)), WslGate::Repair);
        let host = FakeHost::new().with_boot_time(5_000).with_wsl_installed(true);
        assert_eq!(wsl_gate(&host, Some(&state)), WslGate::Ready);
    }

    #[test]
    fn launch_in_this_boot_owes_a_restart_even_when_wsl_answers() {
        let mut st = PersistedState::new();
        st.wsl_install_launched_at = Some(2_000);
        let host = FakeHost::new().with_boot_time(1_000);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::RebootOwed);
        let host = FakeHost::new().with_boot_time(1_000).with_wsl_installed(true);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::RebootOwed);
    }

    #[test]
    fn failed_or_ineffective_install_leads_to_the_repair_then_to_the_manual_step() {
        let host = FakeHost::new().with_boot_time(5_000);
        let mut st = PersistedState::new();
        st.wsl_install_failed = Some(1);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Repair);
        let mut st = PersistedState::new();
        st.wsl_install_launched_at = Some(1_000);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Repair);
        st.wsl_repaired_at = Some(1_000);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Manual);
    }

    #[test]
    fn repair_wanted_by_an_import_runs_even_when_wsl_answers() {
        let host = FakeHost::new().with_boot_time(5_000).with_wsl_installed(true);
        let mut st = PersistedState::new();
        st.wsl_repair_wanted = true;
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Repair);
        st.wsl_repaired_at = Some(1_000);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Ready);
    }

    #[test]
    fn refused_prompt_and_repair_codes_have_plain_details() {
        let detail = elevation_error_detail(&io::Error::from_raw_os_error(ERROR_CANCELLED));
        assert!(detail.contains("refused"));
        assert_eq!(
            repair_failure_detail(REPAIR_EXIT_CHECKSUM),
            "WSL repair: the WSL package did not match its checksum"
        );
        assert_eq!(
            repair_failure_detail(11_603),
            "WSL repair: the WSL package could not be installed (Windows Installer code 1603)"
        );
        assert_eq!(
            repair_failure_detail(19_999),
            "WSL repair: the WSL package could not be installed (Windows Installer returned an unexpected code)"
        );
        assert_eq!(
            repair_failure_detail(20_050),
            "WSL repair: the Virtual Machine Platform feature could not be enabled (DISM code 50)"
        );
        assert_eq!(repair_failure_detail(13), "WSL repair: the repair stopped with exit code 13");
        assert_eq!(repair_failure(10_000), RepairFailure::Other(10_000));
        assert_eq!(repair_failure(30_000), RepairFailure::Other(30_000));
        assert_eq!(repair_failure(-5), RepairFailure::Other(-5));
    }

    #[test]
    fn the_manual_detail_keeps_its_phrase_and_names_the_last_code() {
        assert_eq!(manual_detail(None), MANUAL_DETAIL);
        let detail = manual_detail(Some(11_618));
        assert!(detail.starts_with(MANUAL_DETAIL), "{detail}");
        assert!(detail.ends_with("(the last repair failed: Windows Installer code 1618)"), "{detail}");
        assert!(!detail.contains("WSL package could not be installed"));
    }

    #[test]
    fn two_failed_repairs_leave_only_the_manual_step() {
        let host = FakeHost::new().with_boot_time(5_000);
        let mut st = PersistedState::new();
        st.wsl_repair_wanted = true;
        st.wsl_repair_failures = 1;
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Repair);
        st.wsl_repair_failures = MAX_REPAIR_FAILURES;
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Manual);
        let host = FakeHost::new().with_boot_time(5_000).with_wsl_installed(true);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Ready);
    }

    #[test]
    fn utf16_output_is_decoded() {
        let bytes: Vec<u8> = "Erro\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode_output(&bytes), "Erro\r\n");
        assert_eq!(decode_output(b"plain"), "plain");
    }

    #[test]
    fn first_line_carries_the_error_tag() {
        let line = first_meaningful_line("", CLASS_NOT_REG);
        assert_eq!(
            line,
            "Classe n\u{e3}o registrada [Wsl/CallMsi/Install/REGDB_E_CLASSNOTREG]"
        );
        assert_eq!(first_meaningful_line(&"x".repeat(500), "").chars().count(), DETAIL_MAX_CHARS);
        assert_eq!(first_meaningful_line("\r\n  \n", ""), "");
    }

    #[test]
    fn broken_wsl_output_is_classified() {
        assert!(wsl_broken("", CLASS_NOT_REG));
        assert!(!wsl_broken("The file is not a valid archive.", ""));
        assert!(virtualization_failure("Error code: Wsl/Service/CreateInstance/HCS_E_HYPERV_NOT_INSTALLED", ""));
        assert!(!virtualization_failure("", CLASS_NOT_REG));
    }
}
