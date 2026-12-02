//! The local backend (#3093).
//!
//! The command runs inside the botserver host, confined to one directory. That
//! is the whole isolation contract: the shared command allowlist plus the
//! directory boundary. It is the only backend that works offline, so it is the
//! `desktop-local` default — and it is never selected implicitly when another
//! backend was asked for.

use std::io::Read;
use std::path::PathBuf;

use async_trait::async_trait;
use botlib::security::command_guard::SafeCommand;
use sha2::{Digest, Sha256};

use super::backend::SandboxBackend;
use super::command::{SandboxPlan, confine_cwd};
use super::exec::{ExecFailure, run_guarded};
use super::kind::SandboxBackendKind;
use super::outcome::{ExecutionCapture, SandboxArtifact};

/// Runs a guarded command on the botserver host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalBackend {
    /// Sandbox root: every working directory and artifact is confined to it.
    pub root: PathBuf,
}

impl LocalBackend {
    /// A backend rooted at `root`.
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The working directory, confined to the root and created on demand.
    fn resolve_dir(&self, plan: &SandboxPlan) -> Result<PathBuf, ExecFailure> {
        let root = self.root.to_string_lossy().to_string();
        let confined = confine_cwd(&root, plan.cwd.as_deref()).ok_or_else(|| {
            ExecFailure::Refused(format!(
                "the working directory escapes the sandbox root {}",
                self.root.display()
            ))
        })?;
        let dir = PathBuf::from(confined);
        match std::fs::create_dir_all(&dir) {
            Ok(()) => Ok(dir),
            Err(error) => Err(ExecFailure::Spawn(format!(
                "the sandbox directory {} cannot be created: {error}",
                dir.display()
            ))),
        }
    }

    /// Reads one artifact and digests it. A file the run did not produce is
    /// `None`, so it is logged as unmeasured rather than reported as empty.
    fn read_artifact(&self, path: &str, cwd: Option<&str>) -> Option<SandboxArtifact> {
        let root = self.root.to_string_lossy().to_string();
        let full = PathBuf::from(confine_cwd(&root, cwd)?).join(path);
        let metadata = std::fs::metadata(&full).ok()?;
        let mut file = std::fs::File::open(&full).ok()?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 8192];
        loop {
            let count = match file.read(&mut buffer) {
                Ok(count) => count,
                Err(error) => {
                    botlog::safe_warn!("local sandbox artifact {path} unreadable: {error}");
                    return None;
                }
            };
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
        }
        Some(SandboxArtifact {
            path: path.to_string(),
            size_bytes: metadata.len(),
            checksum: Some(hex::encode(hasher.finalize())),
        })
    }
}

#[async_trait]
impl SandboxBackend for LocalBackend {
    fn kind(&self) -> SandboxBackendKind {
        SandboxBackendKind::Local
    }

    async fn available(&self) -> Result<(), String> {
        match std::fs::create_dir_all(&self.root) {
            Ok(()) => Ok(()),
            Err(error) => Err(format!("the local sandbox root is not writable: {error}")),
        }
    }

    async fn execute(&self, plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure> {
        let dir = self.resolve_dir(plan)?;
        let command = SafeCommand::new(&plan.program).map_err(|error| {
            ExecFailure::Refused(format!(
                "{} is not an allowed command: {error}",
                plan.program
            ))
        })?;
        let mut command = command.allow_path(dir.clone());
        for arg in &plan.args {
            command = command
                .arg(arg)
                .map_err(|error| ExecFailure::Refused(error.to_string()))?;
        }
        let command = command
            .working_dir(&dir)
            .map_err(|error| ExecFailure::Refused(error.to_string()))?;
        run_guarded(&command, plan.timeout).await
    }

    async fn measure(&self, path: &str, cwd: Option<&str>) -> Option<SandboxArtifact> {
        self.read_artifact(path, cwd)
    }
}

// The fixture builds its working directory from the system temp directory,
// and the guard only accepts a `/` path: on Windows the plan is refused
// before the backend is reached, so the module is not built there.
#[cfg(all(test, not(windows)))]
mod tests {
    use super::LocalBackend;
    use super::SandboxBackend;
    use crate::core::sandbox::command::{SandboxCommand, SandboxPlan};
    use crate::core::sandbox::guard::{GuardDecision, evaluate};

    fn plan(cwd: Option<&str>) -> SandboxPlan {
        let mut command = SandboxCommand::new("true");
        if let Some(dir) = cwd {
            command = command.cwd(dir);
        }
        let GuardDecision::Ready(plan) = evaluate(&command) else {
            panic!("a clean command must be accepted");
        };
        plan
    }

    #[tokio::test]
    async fn a_working_directory_is_confined_and_created() {
        let root = std::env::temp_dir().join("gb-sandbox-local-test");
        let backend = LocalBackend::new(root.clone());
        // The shared guard only accepts an absolute cwd, so the fixture uses
        // one under the backend's own root.
        let work = root.join("work").to_string_lossy().to_string();
        let dir = backend.resolve_dir(&plan(Some(&work))).unwrap_or_default();
        assert!(dir.starts_with(&root));
        assert!(backend.available().await.is_ok());
        let mut escaped = plan(Some(&work));
        escaped.cwd = Some("/../escape".to_string());
        assert!(backend.resolve_dir(&escaped).is_err());
    }
}
