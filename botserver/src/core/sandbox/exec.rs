//! The one async runner every backend that launches a process uses (#3093).
//!
//! `SafeCommand::execute_async_with_timeout` already owns the hard parts — the
//! allowlisted launcher, a scrubbed environment, a deadline that kills the whole
//! process group — so this module only adapts its result to the uniform capture
//! and adds the artifact measurement the backends share.

use std::time::{Duration, Instant};

use botlib::security::command_guard::SafeCommand;

use super::outcome::{ExecutionCapture, SandboxArtifact};

/// Why one backend could not complete a run.
///
/// A run whose wall-clock budget expired is not a failure of this kind: it comes
/// back as a capture with `timed_out` set, because the sanitizer already
/// terminated the whole process tree and there is no detail to report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecFailure {
    /// The process could not be started, or the launcher the backend builds is
    /// not one the shared guard allows.
    Spawn(String),
    /// The backend refused the plan: a working directory outside its root, an
    /// artifact it cannot read, a container that never became ready.
    Refused(String),
}

impl ExecFailure {
    /// Operator-facing detail, already free of secrets.
    pub fn detail(&self) -> String {
        match self {
            Self::Spawn(detail) | Self::Refused(detail) => detail.clone(),
        }
    }
}

fn elapsed_ms(elapsed: Duration) -> u64 {
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// Runs one already-guarded command under a deadline, capturing both streams.
pub async fn run_guarded(
    cmd: &SafeCommand,
    timeout: Duration,
) -> Result<ExecutionCapture, ExecFailure> {
    let started = Instant::now();
    match cmd.execute_async_with_timeout(timeout).await {
        Ok(Some(output)) => Ok(ExecutionCapture {
            exit_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            timed_out: false,
            artifacts: Vec::new(),
            wall_time_ms: elapsed_ms(started.elapsed()),
        }),
        Ok(None) => Ok(ExecutionCapture {
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            timed_out: true,
            artifacts: Vec::new(),
            wall_time_ms: elapsed_ms(started.elapsed()),
        }),
        Err(error) => Err(ExecFailure::Spawn(error.to_string())),
    }
}

/// Reads the byte count out of `wc -c` output (`"  12 /path"`).
pub fn parse_size(text: &str) -> Option<u64> {
    text.split_whitespace()
        .next()
        .and_then(|value| value.parse().ok())
}

/// Reads the digest out of `sha256sum` output (`"<digest>  /path"`).
pub fn parse_checksum(text: &str) -> Option<String> {
    let digest = text.split_whitespace().next()?;
    if digest.is_empty() {
        None
    } else {
        Some(digest.to_string())
    }
}

/// Measures one artifact inside a sandbox: its size from `wc -c` and its digest
/// from `sha256sum`, both run as separate argv entries — never through a shell.
/// `None` when the artifact does not exist or cannot be read; the caller logs
/// it instead of reporting a zero-byte file that does not exist.
pub async fn measure_artifact(
    path: &str,
    size_command: &SafeCommand,
    digest_command: &SafeCommand,
) -> Option<SandboxArtifact> {
    let size = run_guarded(size_command, MEASURE_TIMEOUT).await.ok()?;
    let size_bytes = parse_size(&size.stdout)?;
    let digest = run_guarded(digest_command, MEASURE_TIMEOUT).await.ok()?;
    let checksum = parse_checksum(&digest.stdout);
    Some(SandboxArtifact {
        path: path.to_string(),
        size_bytes,
        checksum,
    })
}

/// Budget for one measurement call. A sandbox that cannot answer `wc -c` in
/// thirty seconds is reported as an unmeasured artifact, not a hung run.
pub const MEASURE_TIMEOUT: Duration = Duration::from_secs(30);

/// Builds the two argv lists [`measure_artifact`] needs for one artifact.
///
/// `prefix` are the launcher's own arguments before the program the sandbox
/// runs — `incus exec <instance> --`. A transport that builds its own argv (the
/// SSH backend) passes an empty prefix and its program becomes `wc`/`sha256sum`.
pub fn measurement_argv(prefix: &[String], path: &str) -> (Vec<String>, Vec<String>) {
    let mut size = prefix.to_vec();
    size.push("wc".to_string());
    size.push("-c".to_string());
    size.push(path.to_string());
    let mut digest = prefix.to_vec();
    digest.push("sha256sum".to_string());
    digest.push(path.to_string());
    (size, digest)
}

#[cfg(test)]
mod tests {
    use super::{measurement_argv, parse_checksum, parse_size};

    #[test]
    fn wc_and_sha256sum_output_are_parsed() {
        assert_eq!(parse_size("  12 /tmp/out.pdf\n"), Some(12));
        assert_eq!(parse_size("no output"), None);
        assert_eq!(
            parse_checksum("9f86d081  /tmp/out.pdf\n").as_deref(),
            Some("9f86d081")
        );
        assert_eq!(parse_checksum("   \n"), None);
    }

    #[test]
    fn measurement_argv_never_uses_a_shell() {
        let prefix = vec!["exec".to_string(), "sbx-1".to_string(), "--".to_string()];
        let (size, digest) = measurement_argv(&prefix, "/tmp/out.pdf");
        assert_eq!(size.last().map(String::as_str), Some("/tmp/out.pdf"));
        assert_eq!(digest.first().map(String::as_str), Some("exec"));
        assert!(size.iter().all(|arg| !arg.contains(';')));
        assert!(digest.iter().all(|arg| !arg.contains('|')));
    }
}
