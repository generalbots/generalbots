//! Incus capability errors: missing binary/daemon, socket permissions and
//! instance creation failures.
//!
//! Split out of `incus.rs` to keep both files under the 450-line limit.
//! #2086 — the Windows phrases matter: without them a host with no Incus
//! retried `incus list` five times (≈30 s) before every LLM call.

use axum::http::StatusCode;

// ── Error messages ─────────────────────────────────────────────────────

/// The binary cannot start or the daemon cannot be reached at all.
#[cfg(target_os = "windows")]
pub(super) const INCUS_MISSING_MESSAGE: &str =
    "The agent workspace daemon is not reachable. Open Settings \u{2192} Agent Mode to install or repair it.";
#[cfg(not(target_os = "windows"))]
pub(super) const INCUS_MISSING_MESSAGE: &str =
    "Incus is not available on this host: install the incus package (Debian/Ubuntu: apt install incus), run `incus admin init --minimal`, add the botserver user to the incus-admin group, then restart the botserver service";

/// Socket permission denied.
#[cfg(target_os = "windows")]
const INCUS_PERMISSION_MESSAGE: &str =
    "The agent workspace daemon refused access. Open Settings \u{2192} Agent Mode to repair it.";
#[cfg(not(target_os = "windows"))]
const INCUS_PERMISSION_MESSAGE: &str =
    "The botserver service cannot access the Incus daemon: add the botserver user to the incus-admin group (sudo usermod -aG incus-admin botserver) and restart the botserver service";

/// The daemon answered but the instance could not be created: an image is
/// missing/corrupt, a storage pool is full, or a network resource failed.
#[cfg(target_os = "windows")]
const INSTANCE_CREATE_MESSAGE: &str =
    "The agent workspace could not be started: a required image is missing or damaged. Open Settings \u{2192} Agent Mode to repair or reinstall it.";
#[cfg(not(target_os = "windows"))]
const INSTANCE_CREATE_MESSAGE: &str =
    "The agent workspace could not be started: a required image is missing or damaged in the Incus image store. Run `incus image list` to check; re-importing or re-downloading the image is the remedy.";

// ── Stable error codes for the UI ──────────────────────────────────────

/// Stable machine-readable code for each error class. The route handler
/// includes this in the JSON response so the UI can map to localized text
/// without matching English prose.
pub fn error_code(message: &str) -> Option<&'static str> {
    if message == INCUS_MISSING_MESSAGE { return Some("incus_missing"); }
    if message == INCUS_PERMISSION_MESSAGE { return Some("incus_permission"); }
    if message == INSTANCE_CREATE_MESSAGE { return Some("instance_image_failed"); }
    None
}

// ── Classification ─────────────────────────────────────────────────────

/// Maps an Incus failure to an actionable capability error.
///
/// Three classes, checked in order:
/// 1. **Permission denied** — the daemon is there but refuses access.
/// 2. **Instance creation failed** — the daemon answered but the instance
///    could not be built (missing/corrupt image, storage, network).
/// 3. **Daemon missing** — the binary is not installed or the daemon is
///    unreachable. The "no such file or directory" test is narrowed to
///    exclude instance creation context, which also contains that phrase
///    for missing image files.
///
/// Returns `None` for everything else so callers keep the generic
/// sanitized message and its detail stays in the log.
pub(super) fn incus_setup_error(detail: &str) -> Option<(StatusCode, String)> {
    let lower = detail.to_ascii_lowercase();

    // ── 1. Permission denied ───────────────────────────────────────────
    let permission_denied = lower.contains("permission denied")
        || lower.contains("needed permissions")
        || lower.contains("access denied")
        || lower.contains("os error 13");
    if permission_denied {
        tracing::error!("incus socket permission denied: {detail}");
        return Some((
            StatusCode::SERVICE_UNAVAILABLE,
            INCUS_PERMISSION_MESSAGE.to_string(),
        ));
    }

    // ── 2. Instance creation failed (Incus IS running) ─────────────────
    let instance_failed = lower.contains("failed instance creation")
        || lower.contains("failed creating instance")
        || lower.contains("failed to create instance");
    if instance_failed {
        tracing::error!("incus instance creation failed: {detail}");
        return Some((
            StatusCode::SERVICE_UNAVAILABLE,
            INSTANCE_CREATE_MESSAGE.to_string(),
        ));
    }

    // ── 3. Daemon missing / unreachable ────────────────────────────────
    // "no such file or directory" only when the context is NOT an instance
    // creation (covered above) and NOT an image path.
    let is_image_path = lower.contains("/images/")
        || lower.contains("\\images\\")
        || lower.contains("image store");
    let no_such_file = (lower.contains("no such file or directory")
        || lower.contains("os error 2"))
        && !is_image_path;
    let daemon_missing = no_such_file
        || lower.contains("cannot find the file specified")
        || lower.contains("not recognized as an internal or external command")
        || lower.contains("os error 3")
        || lower.contains("failed to connect to local daemon")
        || lower.contains("daemon is not running")
        || lower.contains("cannot connect to the incus daemon");
    if daemon_missing {
        tracing::error!("incus unavailable: {detail}");
        return Some((
            StatusCode::SERVICE_UNAVAILABLE,
            INCUS_MISSING_MESSAGE.to_string(),
        ));
    }
    None
}

#[cfg(test)]
mod incus_error_tests {
    use super::*;
    use axum::http::StatusCode;

    #[test]
    fn missing_binary_is_daemon_missing() {
        let (code, message) =
            incus_setup_error("Command execution failed: No such file or directory (os error 2)")
                .expect("missing binary must map to a setup error");
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(message, INCUS_MISSING_MESSAGE);
        assert_eq!(error_code(&message), Some("incus_missing"));
    }

    #[test]
    fn socket_permission_is_actionable() {
        let (code, message) = incus_setup_error(
            "Error: You don't have the needed permissions to talk with the incus daemon",
        )
        .expect("socket permission must map to a setup error");
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(message, INCUS_PERMISSION_MESSAGE);
        assert_eq!(error_code(&message), Some("incus_permission"));
    }

    #[test]
    fn unreachable_daemon_is_daemon_missing() {
        let (code, message) = incus_setup_error(
            "Error: Failed to connect to local daemon: dial unix socket: no such file or directory",
        )
        .expect("missing daemon must map to a setup error");
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(message, INCUS_MISSING_MESSAGE);
    }

    #[test]
    fn unrelated_failures_keep_the_generic_error() {
        assert!(incus_setup_error("Error: Instance ag-u1234 is not running").is_none());
        assert!(incus_setup_error("Error: Image not found").is_none());
    }

    #[test]
    fn windows_missing_binary_is_daemon_missing() {
        for detail in [
            "Command execution failed: The system cannot find the file specified. (os error 3)",
            "'incus' is not recognized as an internal or external command, operable program or batch file.",
        ] {
            let (code, message) =
                incus_setup_error(detail).expect("windows missing binary must map to setup error");
            assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(message, INCUS_MISSING_MESSAGE);
        }
    }

    /// The exact error from the owner's log: Incus IS running but the image
    /// file inside its store is missing. This must NOT be classified as
    /// "daemon missing" (the old `no such file or directory` match caught it).
    #[test]
    fn image_file_missing_is_instance_creation_failure() {
        let detail = "Error: Failed instance creation: Failed creating instance from image: open /var/lib/incus/images/d0d7a11ddd2bd37705d80: no such file or directory";
        let (code, message) =
            incus_setup_error(detail).expect("image failure must map to instance error");
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(message, INSTANCE_CREATE_MESSAGE);
        assert_eq!(error_code(&message), Some("instance_image_failed"));
    }

    /// A storage-pool failure during instance creation is also an instance
    /// error, not a daemon error.
    #[test]
    fn storage_pool_failure_is_instance_creation() {
        let detail = "Error: Failed instance creation: Failed creating instance: storage pool is full";
        let (code, message) =
            incus_setup_error(detail).expect("storage failure must map to instance error");
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(message, INSTANCE_CREATE_MESSAGE);
    }

    #[test]
    fn error_codes_map_correctly() {
        assert_eq!(error_code(INCUS_MISSING_MESSAGE), Some("incus_missing"));
        assert_eq!(error_code(INCUS_PERMISSION_MESSAGE), Some("incus_permission"));
        assert_eq!(error_code(INSTANCE_CREATE_MESSAGE), Some("instance_image_failed"));
        assert_eq!(error_code("some random text"), None);
    }
}
