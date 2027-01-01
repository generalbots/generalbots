//! Incus client socket selection shared by `SafeCommand` and PTY launchers.
//!
//! The stock client reads `INCUS_SOCKET` before falling back to the host
//! default `/var/lib/incus/unix.socket`. A container deployment reaches the
//! host daemon through the `incus-sock` proxy device mounted at
//! `/tmp/incus.sock`; the systemd drop-in sets `INCUS_SOCKET` for botserver and
//! every child process must pass it through. `SafeCommand` clears the child
//! environment, so it re-applies this one non-secret host capability for
//! `incus` only.

/// Standard Incus client variable naming the daemon socket.
pub const INCUS_SOCKET_ENV: &str = "INCUS_SOCKET";

/// Reads `INCUS_SOCKET` from this process, trimming blanks to `None`.
pub fn incus_socket_env() -> Option<String> {
    incus_socket_value(std::env::var(INCUS_SOCKET_ENV).ok())
}

fn incus_socket_value(raw: Option<String>) -> Option<String> {
    raw
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Adds the inherited `INCUS_SOCKET` to an `incus` child process.
///
/// Explicit `SafeCommand::env` values are applied after this call and win.
pub fn apply_incus_socket_env(cmd: &mut std::process::Command, command: &str) {
    if is_incus_command(command) {
        apply_incus_socket_to(cmd, incus_socket_env().as_deref());
    }
}

fn apply_incus_socket_to(cmd: &mut std::process::Command, socket: Option<&str>) {
    if let Some(socket) = socket {
        cmd.env(INCUS_SOCKET_ENV, socket);
    }
}

fn is_incus_command(command: &str) -> bool {
    let name = command
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(command);
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    stem.eq_ignore_ascii_case("incus")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_socket_values_are_treated_as_unset() {
        assert_eq!(incus_socket_value(None), None);
        assert_eq!(incus_socket_value(Some(String::new())), None);
        assert_eq!(incus_socket_value(Some("  \t".to_string())), None);
        assert_eq!(
            incus_socket_value(Some(" /tmp/incus.sock \n".to_string())).as_deref(),
            Some("/tmp/incus.sock")
        );
    }

    #[test]
    fn incus_command_names_are_recognized_across_platforms() {
        for name in ["incus", "/usr/bin/incus", "INCUS.EXE", r"C:\tools\incus.exe"] {
            assert!(is_incus_command(name), "{name} must be recognized as incus");
        }
        for name in ["incusd", "bash", "not-incus"] {
            assert!(!is_incus_command(name), "{name} must not be recognized as incus");
        }
    }

    #[cfg(unix)]
    #[test]
    fn socket_is_forwarded_only_to_incus_children() {
        let child_env = |command: &str, socket: Option<&str>| {
            let mut cmd = std::process::Command::new("sh");
            cmd.args(["-c", "printf '%s' \"${INCUS_SOCKET-}\""]);
            cmd.env_remove(INCUS_SOCKET_ENV);
            if is_incus_command(command) {
                apply_incus_socket_to(&mut cmd, socket);
            }
            let output = cmd.output().expect("spawn shell");
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        assert_eq!(child_env("incus", Some("/tmp/incus.sock")), "/tmp/incus.sock");
        assert_eq!(child_env("bash", Some("/tmp/incus.sock")), "");
        assert_eq!(child_env("incus", None), "");
    }
}
