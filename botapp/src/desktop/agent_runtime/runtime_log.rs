//! The agent runtime's own plain-text log, `<stack>/logs/agent-runtime.log`.
//!
//! The desktop app's logger writes to stdout and stderr, which an installed
//! app does not keep, so an install attempt writes what it did here: steps,
//! each wsl/incus command with its exit code and first output lines, the
//! elevated steps and the WSL gate's decision.  Command output only; no
//! tokens or secrets pass through these commands.

use std::io;
use std::path::{Path, PathBuf};

use super::host::RuntimeHost;

/// Above this size the log restarts at the next attempt.
const MAX_BYTES: u64 = 512 * 1024;
/// Output lines kept per command.
const OUTPUT_LINES: usize = 3;
/// Characters kept per output line.
const LINE_MAX_CHARS: usize = 300;

/// `<stack>/logs/agent-runtime.log` from `<stack>/agent-runtime/state.json`.
pub(crate) fn log_path(state_path: &Path) -> PathBuf {
    match state_path.parent().and_then(Path::parent) {
        Some(stack) => stack.join("logs").join("agent-runtime.log"),
        None => state_path.with_file_name("agent-runtime.log"),
    }
}

/// Start an attempt: make the folder, restart an oversized log.
pub(crate) fn begin_attempt(h: &dyn RuntimeHost, state_path: &Path) {
    let path = log_path(state_path);
    if let Some(dir) = path.parent() {
        if let Err(e) = h.create_dir_all(dir) {
            log::warn!("agent_runtime: cannot create the log folder: {e}");
        }
    }
    if h.file_len(&path).is_ok_and(|len| len > MAX_BYTES) {
        if let Err(e) = h.write_file(&path, b"") {
            log::warn!("agent_runtime: cannot restart the runtime log: {e}");
        }
    }
    line(h, state_path, "attempt started");
}

/// Append one timestamped line.
pub(crate) fn line(h: &dyn RuntimeHost, state_path: &Path, message: &str) {
    log::info!("agent_runtime: {message}");
    let stamp = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let text = format!("{stamp} {message}\n");
    if let Err(e) = h.append_file(&log_path(state_path), text.as_bytes()) {
        log::warn!("agent_runtime: cannot write the runtime log: {e}");
    }
}

/// Log a command's result: its exit code and first output lines.
pub(crate) fn command(
    h: &dyn RuntimeHost,
    state_path: &Path,
    what: &str,
    result: &io::Result<(i32, String, String)>,
) {
    match result {
        Ok((code, stdout, stderr)) => {
            line(h, state_path, &format!("{what}: exit {code}{}", excerpt(stderr, stdout)));
        }
        Err(e) => line(h, state_path, &format!("{what}: could not run: {e}")),
    }
}

fn excerpt(stderr: &str, stdout: &str) -> String {
    let lines: Vec<String> = stderr
        .lines()
        .chain(stdout.lines())
        .map(super::wsl_gate::clean_line)
        .filter(|l| !l.is_empty())
        .take(OUTPUT_LINES)
        .map(|l| l.chars().take(LINE_MAX_CHARS).collect())
        .collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!(" | {}", lines.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::agent_runtime::tests::FakeHost;

    #[test]
    fn lines_land_next_to_the_stack_logs() {
        let sp = Path::new("/stack/agent-runtime/state.json");
        assert_eq!(log_path(sp), Path::new("/stack/logs/agent-runtime.log"));
        let host = FakeHost::new();
        begin_attempt(&host, sp);
        command(&host, sp, "wsl --import", &Ok((1, String::new(), "\r\nbad\r\nx\r\ny\r\nz\r\n".into())));
        let text = String::from_utf8(host.read_file(&log_path(sp)).expect("log")).expect("utf8");
        assert!(text.contains("attempt started"));
        assert!(text.contains("wsl --import: exit 1 | bad | x | y\n"), "{text}");
    }

    #[test]
    fn an_oversized_log_restarts() {
        let sp = Path::new("/stack/agent-runtime/state.json");
        let host = FakeHost::new()
            .with_file("/stack/logs/agent-runtime.log", vec![b'x'; (MAX_BYTES + 1) as usize]);
        begin_attempt(&host, sp);
        assert!(host.file_len(&log_path(sp)).expect("len") < 100);
    }
}
