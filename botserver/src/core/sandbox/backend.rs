//! The backend trait (#3093).
//!
//! One contract, four implementations. Two rules are structural, not
//! conventional:
//!
//! * `available` is asked before `execute`. A backend that answers `Err` fails
//!   the run — the registry never retries the command on another backend.
//! * `execute` receives a [`SandboxPlan`], never a [`SandboxCommand`], so a
//!   backend cannot run anything the shared guard refused.

use async_trait::async_trait;

use super::command::SandboxPlan;
use super::exec::ExecFailure;
use super::kind::SandboxBackendKind;
use super::outcome::{ExecutionCapture, SandboxArtifact};

/// One execution backend for agent commands.
#[async_trait]
pub trait SandboxBackend: Send + Sync {
    /// The identity recorded on every run this backend touches.
    fn kind(&self) -> SandboxBackendKind;

    /// The isolation contract, surfaced verbatim on the run detail.
    fn isolation(&self) -> &'static str {
        self.kind().isolation_contract()
    }

    /// Probes the backend. `Err(detail)` means the run must fail with a
    /// sanitized error; it never means "try another backend".
    async fn available(&self) -> Result<(), String>;

    /// Runs an already-guarded plan and reports the raw capture.
    async fn execute(&self, plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure>;

    /// Measures one declared artifact inside the sandbox.
    ///
    /// `cwd` is the run's working directory, so the artifact is resolved
    /// against the same place the command wrote it to. A backend that cannot
    /// read its sandbox after the run answers `None`: the artifact is logged as
    /// unmeasured instead of being reported as an empty file.
    async fn measure(&self, path: &str, cwd: Option<&str>) -> Option<SandboxArtifact>;

    /// Collects every declared artifact, skipping the ones that no longer
    /// exist. Backends override [`SandboxBackend::measure`]; this stays shared
    /// so the "measured or logged" rule is identical everywhere.
    async fn collect_artifacts(&self, plan: &SandboxPlan) -> Vec<SandboxArtifact> {
        let mut artifacts = Vec::new();
        for path in &plan.artifacts {
            match self.measure(path, plan.cwd.as_deref()).await {
                Some(artifact) => artifacts.push(artifact),
                None => {
                    botlog::safe_warn!("sandbox artifact {path} could not be measured");
                }
            }
        }
        artifacts
    }

    /// True when [`SandboxBackend::execute`] already collected the artifacts
    /// because the sandbox it ran in does not outlive the call — an ephemeral
    /// container, or a remote endpoint that answers with its own manifest.
    fn owns_artifact_collection(&self) -> bool {
        false
    }
}

/// Turns a finished capture into the uniform outcome, filling in the artifacts
/// the backend collected.
pub async fn finish(
    backend: &dyn SandboxBackend,
    plan: &SandboxPlan,
) -> Result<ExecutionCapture, ExecFailure> {
    let mut capture = backend.execute(plan).await?;
    if capture.timed_out {
        // A timed-out run is force-terminated: whatever it wrote is gone with
        // the sandbox, so an artifact sweep would only report stale files.
        // Anything the capture already carried is stale for the same reason.
        capture.artifacts.clear();
        return Ok(capture);
    }
    if !backend.owns_artifact_collection() {
        capture.artifacts = backend.collect_artifacts(plan).await;
    }
    Ok(capture)
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use super::{SandboxBackend, finish};
    use crate::core::sandbox::command::{SandboxCommand, SandboxPlan};
    use crate::core::sandbox::exec::ExecFailure;
    use crate::core::sandbox::guard::{GuardDecision, evaluate};
    use crate::core::sandbox::kind::SandboxBackendKind;
    use crate::core::sandbox::outcome::{ExecutionCapture, SandboxArtifact};

    struct Stub {
        captured: Result<ExecutionCapture, ExecFailure>,
        measured: Vec<String>,
    }

    #[async_trait]
    impl SandboxBackend for Stub {
        fn kind(&self) -> SandboxBackendKind {
            SandboxBackendKind::Local
        }

        async fn available(&self) -> Result<(), String> {
            Ok(())
        }

        async fn execute(&self, _plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure> {
            self.captured.clone()
        }

        async fn measure(&self, path: &str, _cwd: Option<&str>) -> Option<SandboxArtifact> {
            if self.measured.iter().any(|value| value == path) {
                Some(SandboxArtifact {
                    path: path.to_string(),
                    size_bytes: 7,
                    checksum: Some("abc".to_string()),
                })
            } else {
                None
            }
        }
    }

    fn plan(artifacts: &[&str]) -> SandboxPlan {
        let mut command = SandboxCommand::new("true");
        for artifact in artifacts {
            command = command.artifact(artifact);
        }
        let GuardDecision::Ready(plan) = evaluate(&command) else {
            panic!("a clean command must be accepted");
        };
        plan
    }

    #[tokio::test]
    async fn a_finished_run_collects_the_artifacts_it_can_measure() {
        let backend = Stub {
            captured: Ok(ExecutionCapture {
                exit_code: Some(0),
                stdout: String::new(),
                stderr: String::new(),
                timed_out: false,
                artifacts: Vec::new(),
                wall_time_ms: 1,
            }),
            measured: vec!["out.pdf".to_string()],
        };
        let capture = finish(&backend, &plan(&["out.pdf", "missing.txt"]))
            .await
            .unwrap_or_default();
        assert_eq!(capture.exit_code, Some(0));
        assert_eq!(capture.artifacts.len(), 1);
        assert_eq!(capture.artifacts[0].path, "out.pdf");
    }

    #[tokio::test]
    async fn a_timed_out_run_reports_no_artifacts() {
        let backend = Stub {
            captured: Ok(ExecutionCapture {
                exit_code: None,
                stdout: String::new(),
                stderr: String::new(),
                timed_out: true,
                artifacts: vec![SandboxArtifact {
                    path: "stale".to_string(),
                    size_bytes: 3,
                    checksum: None,
                }],
                wall_time_ms: 1_000,
            }),
            measured: vec!["out.pdf".to_string()],
        };
        let capture = finish(&backend, &plan(&["out.pdf"]))
            .await
            .unwrap_or_default();
        assert!(capture.timed_out);
        assert!(capture.artifacts.is_empty());
    }
}
