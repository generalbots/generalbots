//! The command contract every backend executes (#3093).
//!
//! A [`SandboxCommand`] is what an agent asks for; a [`SandboxPlan`] is what a
//! backend may run. Only [`crate::core::sandbox::guard`] turns one into the
//! other, so no backend ever sees a command that skipped the allowlist.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Longest accepted program name or path.
pub const MAX_PROGRAM_CHARS: usize = 512;
/// Most arguments one command may carry.
pub const MAX_ARGS: usize = 64;
/// Longest accepted working directory.
pub const MAX_CWD_CHARS: usize = 512;
/// Shortest wall-clock budget, so a run can never be a no-op.
pub const MIN_TIMEOUT_MS: u64 = 1_000;
/// Ceiling a caller may request; a node raises it with its own configuration.
pub const MAX_TIMEOUT_MS: u64 = 600_000;
/// Budget used when the caller names none.
pub const DEFAULT_TIMEOUT_MS: u64 = 60_000;

/// One command an agent asks a sandbox to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxCommand {
    /// Program name, resolved inside the sandbox.
    pub program: String,
    /// Arguments, passed verbatim as separate argv entries.
    #[serde(default)]
    pub args: Vec<String>,
    /// Working directory, taken relative to the backend's sandbox root.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Wall-clock budget in milliseconds, clamped to the ceiling.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// Relative paths the run is expected to produce, captured as artifacts.
    #[serde(default)]
    pub artifacts: Vec<String>,
}

impl SandboxCommand {
    /// A command with no arguments.
    pub fn new(program: &str) -> Self {
        Self {
            program: program.to_string(),
            args: Vec::new(),
            cwd: None,
            timeout_ms: None,
            artifacts: Vec::new(),
        }
    }

    /// Adds one argument.
    pub fn arg(mut self, arg: &str) -> Self {
        self.args.push(arg.to_string());
        self
    }

    /// Sets the working directory.
    pub fn cwd(mut self, dir: &str) -> Self {
        self.cwd = Some(dir.to_string());
        self
    }

    /// Declares one artifact to capture.
    pub fn artifact(mut self, path: &str) -> Self {
        self.artifacts.push(path.to_string());
        self
    }

    /// The effective wall-clock budget.
    pub fn timeout(&self) -> Duration {
        Duration::from_millis(
            self.timeout_ms
                .unwrap_or(DEFAULT_TIMEOUT_MS)
                .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS),
        )
    }

    /// The command as one line, for logs, the run detail and the ledger.
    pub fn argv(&self) -> String {
        let mut parts = Vec::with_capacity(self.args.len() + 1);
        parts.push(self.program.trim().to_string());
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }
}

/// A command the shared guard accepted: the program is in the allowlist and
/// every argument is free of shell metacharacters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPlan {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub timeout: Duration,
    pub artifacts: Vec<String>,
}

/// Confines a working directory inside a sandbox root.
///
/// The caller's directory is taken relative to the root, so an absolute path
/// cannot point outside it. `None` — the caller must then be refused — comes
/// back for a value that tries to escape.
pub fn confine_cwd(root: &str, cwd: Option<&str>) -> Option<String> {
    let relative = cwd.unwrap_or("").trim().trim_start_matches('/');
    if relative.contains("..") {
        return None;
    }
    let trimmed_root = root.trim_end_matches('/');
    if relative.is_empty() {
        Some(trimmed_root.to_string())
    } else {
        Some(format!("{trimmed_root}/{relative}"))
    }
}

#[cfg(test)]
mod tests {
    use super::{confine_cwd, SandboxCommand};
    use std::time::Duration;

    #[test]
    fn argv_joins_program_and_arguments_for_the_ledger() {
        let command = SandboxCommand::new("pandoc")
            .arg("in.md")
            .arg("-o")
            .arg("out.pdf");
        assert_eq!(command.argv(), "pandoc in.md -o out.pdf");
    }

    #[test]
    fn a_missing_timeout_uses_the_default_and_a_huge_one_is_clamped() {
        assert_eq!(
            SandboxCommand::new("true").timeout(),
            Duration::from_millis(60_000)
        );
        let mut long = SandboxCommand::new("true");
        long.timeout_ms = Some(9_000_000);
        assert_eq!(long.timeout(), Duration::from_millis(600_000));
        let mut short = SandboxCommand::new("true");
        short.timeout_ms = Some(1);
        assert_eq!(short.timeout(), Duration::from_millis(1_000));
    }

    #[test]
    fn a_cwd_is_confined_inside_the_root() {
        assert_eq!(
            confine_cwd("/tmp/gb-sandbox", None).as_deref(),
            Some("/tmp/gb-sandbox")
        );
        assert_eq!(
            confine_cwd("/tmp/gb-sandbox", Some("work")).as_deref(),
            Some("/tmp/gb-sandbox/work")
        );
        assert_eq!(
            confine_cwd("/tmp/gb-sandbox/", Some("/etc")).as_deref(),
            Some("/tmp/gb-sandbox/etc")
        );
    }

    #[test]
    fn a_traversing_cwd_is_refused() {
        assert_eq!(confine_cwd("/tmp/gb-sandbox", Some("../etc")), None);
        assert_eq!(confine_cwd("/tmp/gb-sandbox", Some("/../etc")), None);
    }
}
