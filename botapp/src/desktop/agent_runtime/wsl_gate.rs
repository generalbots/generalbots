//! Whether WSL works before any step that needs it, and how to read what
//! `wsl.exe` prints when it does not.
//!
//! A restart is asked for at most once per launched install or pending
//! restart: `state.json` keeps when the install was launched and when a
//! restart was asked for, and the host reports when Windows last booted.
//! Once Windows booted after those times and WSL still does not work, the
//! next attempt launches the install again instead of asking for another
//! restart, so the attempt can never loop on `needs_reboot`.

use std::io;

use super::host::RuntimeHost;
use super::state::PersistedState;

/// Text of the `needs_reboot` error (the UI shows its own sentence).
pub(crate) const REBOOT_DETAIL: &str =
    "restart Windows to finish installing WSL, then try again";

/// Longest wsl output line carried in an error detail.
pub(crate) const DETAIL_MAX_CHARS: usize = 200;

/// `ERROR_CANCELLED`: the administrator prompt was refused or closed.
const ERROR_CANCELLED: i32 = 1223;

/// Exit codes of `wsl --install` that mean "installed, restart Windows".
const INSTALL_OK_CODES: [i32; 3] = [0, 3010, 1641];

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WslGate {
    /// WSL works.
    Ready,
    /// WSL does not work and Windows must restart first.
    RebootOwed,
    /// WSL does not work and no restart is owed: launch the install.
    Install,
}

pub(crate) fn wsl_gate(h: &dyn RuntimeHost, st: Option<&PersistedState>) -> WslGate {
    if h.wsl_installed() {
        return WslGate::Ready;
    }
    let boot = h.boot_time_unix();
    let pending = h.wsl_reboot_pending();
    let launched = st.and_then(|s| s.wsl_install_launched_at);
    let asked = st.and_then(|s| s.reboot_requested_at);
    if launched_this_boot(launched, boot, pending) {
        return WslGate::RebootOwed;
    }
    if pending && !booted_since(asked, boot) {
        return WslGate::RebootOwed;
    }
    WslGate::Install
}

fn launched_this_boot(launched: Option<i64>, boot: Option<i64>, pending: bool) -> bool {
    match (launched, boot) {
        (Some(at), Some(booted)) => at >= booted,
        (Some(_), None) => pending,
        (None, _) => false,
    }
}

fn booted_since(at: Option<i64>, boot: Option<i64>) -> bool {
    matches!((at, boot), (Some(at), Some(booted)) if at < booted)
}

pub(crate) fn install_succeeded(exit_code: i32) -> bool {
    INSTALL_OK_CODES.contains(&exit_code)
}

/// Plain detail for an elevated install that could not run to the end.
pub(crate) fn elevation_error_detail(e: &io::Error) -> String {
    if e.raw_os_error() == Some(ERROR_CANCELLED) {
        return "the administrator permission prompt was refused or closed".to_string();
    }
    if e.kind() == io::ErrorKind::TimedOut {
        return "the WSL install did not finish in time".to_string();
    }
    format!("the WSL install could not be started: {e}")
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

fn clean_line(line: &str) -> &str {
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

/// `needs_wsl` or `needs_reboot` when the output shows WSL itself does not
/// work; `None` for any other failure.
pub(crate) fn classify_wsl_failure(stderr: &str, stdout: &str, reboot_pending: bool) -> Option<&'static str> {
    let text = format!("{stderr}\n{stdout}").to_lowercase();
    if !WSL_BROKEN_MARKERS.iter().any(|m| text.contains(m)) {
        return None;
    }
    Some(if reboot_pending { "needs_reboot" } else { "needs_wsl" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::agent_runtime::tests::FakeHost;

    const CLASS_NOT_REG: &str =
        "Classe n\u{e3}o registrada\r\nC\u{f3}digo de erro: Wsl/CallMsi/Install/REGDB_E_CLASSNOTREG\r\n";

    #[test]
    fn working_wsl_is_ready() {
        let host = FakeHost::new().with_wsl_installed(true).with_wsl_reboot_pending(true);
        assert_eq!(wsl_gate(&host, None), WslGate::Ready);
    }

    #[test]
    fn missing_wsl_without_history_installs() {
        let host = FakeHost::new().with_boot_time(1_000);
        assert_eq!(wsl_gate(&host, None), WslGate::Install);
    }

    #[test]
    fn install_launched_in_this_boot_owes_a_restart() {
        let host = FakeHost::new().with_boot_time(1_000);
        let mut st = PersistedState::new();
        st.wsl_install_launched_at = Some(2_000);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::RebootOwed);
    }

    #[test]
    fn pending_restart_is_asked_once_then_install_runs_again() {
        let host = FakeHost::new().with_boot_time(5_000).with_wsl_reboot_pending(true);
        assert_eq!(wsl_gate(&host, None), WslGate::RebootOwed);
        let mut st = PersistedState::new();
        st.wsl_install_launched_at = Some(1_000);
        st.reboot_requested_at = Some(1_000);
        assert_eq!(wsl_gate(&host, Some(&st)), WslGate::Install);
    }

    #[test]
    fn exit_codes_that_mean_restart_are_success() {
        assert!(install_succeeded(0));
        assert!(install_succeeded(3010));
        assert!(!install_succeeded(1));
    }

    #[test]
    fn refused_prompt_has_a_plain_detail() {
        let detail = elevation_error_detail(&io::Error::from_raw_os_error(ERROR_CANCELLED));
        assert!(detail.contains("refused"));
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
        assert_eq!(classify_wsl_failure("", CLASS_NOT_REG, false), Some("needs_wsl"));
        assert_eq!(classify_wsl_failure(CLASS_NOT_REG, "", true), Some("needs_reboot"));
        assert_eq!(classify_wsl_failure("The file is not a valid archive.", "", false), None);
    }
}
