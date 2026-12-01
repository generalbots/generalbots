//! The container backend (#3093): Incus.
//!
//! Two modes, one isolation contract. A node that configures a workspace
//! instance reuses it for every run; otherwise each run gets a throwaway
//! instance launched from `images:ubuntu/24.04` with a memory and a CPU
//! ceiling, and it is deleted when the run ends. Nothing falls back to the
//! botserver host when the `incus` CLI or the daemon is unreachable.

use std::time::Duration;

use async_trait::async_trait;
use botlib::security::command_guard::SafeCommand;
use uuid::Uuid;

use super::backend::SandboxBackend;
use super::command::{confine_cwd, SandboxPlan};
use super::exec::{measure_artifact, measurement_argv, run_guarded, ExecFailure};
use super::kind::SandboxBackendKind;
use super::outcome::{ExecutionCapture, SandboxArtifact};

/// Image every sandbox instance is launched from.
pub const SANDBOX_IMAGE: &str = "images:ubuntu/24.04";
/// Root of the sandbox inside the instance.
pub const CONTAINER_ROOT: &str = "/sandbox";
/// Memory ceiling of an ephemeral instance.
const EPHEMERAL_MEMORY: &str = "512MiB";
/// CPU priority of an ephemeral instance.
const EPHEMERAL_CPU: &str = "10";
/// Budget for a cold launch, which may have to pull the image.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(600);
/// How often a cold launch is polled.
const LAUNCH_POLL: Duration = Duration::from_secs(1);
/// How many polls a cold launch may take.
const LAUNCH_ATTEMPTS: u32 = 120;

/// Runs a guarded command inside an Incus instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerBackend {
    /// The Incus binary: an allowlisted name, or a wrapper path.
    pub binary: String,
    /// A workspace instance to reuse, when the node configures one.
    pub instance: Option<String>,
}

impl ContainerBackend {
    /// A backend that uses the configured workspace instance.
    pub fn shared(binary: &str, instance: &str) -> Self {
        Self {
            binary: binary.to_string(),
            instance: Some(instance.to_string()),
        }
    }

    /// A backend that launches a throwaway instance per run.
    pub fn ephemeral(binary: &str) -> Self {
        Self {
            binary: binary.to_string(),
            instance: None,
        }
    }

    /// Builds `incus exec <instance> --cwd <dir> -- <program> <args...>`.
    fn build_exec(
        &self,
        instance: &str,
        cwd: &str,
        program: &str,
        args: &[String],
    ) -> Result<SafeCommand, ExecFailure> {
        let mut argv = vec![
            "exec".to_string(),
            instance.to_string(),
            "--cwd".to_string(),
            cwd.to_string(),
            "--".to_string(),
            program.to_string(),
        ];
        argv.extend(args.iter().cloned());
        self.build(&argv)
    }

    /// Builds one launcher command from an argv list.
    fn build(&self, argv: &[String]) -> Result<SafeCommand, ExecFailure> {
        let mut command = SafeCommand::new(&self.binary).map_err(|error| {
            ExecFailure::Spawn(format!("the container launcher is not allowed: {error}"))
        })?;
        for arg in argv {
            command = command
                .arg(arg)
                .map_err(|error| ExecFailure::Refused(error.to_string()))?;
        }
        Ok(command)
    }

    /// The working directory, confined to the sandbox root inside the instance.
    fn confined_cwd(&self, plan: &SandboxPlan) -> Result<String, ExecFailure> {
        confine_cwd(CONTAINER_ROOT, plan.cwd.as_deref()).ok_or_else(|| {
            ExecFailure::Refused("the working directory escapes the sandbox root".to_string())
        })
    }

    /// One ephemeral instance per run: name, launch, run, collect, delete.
    async fn run_ephemeral(&self, plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure> {
        let name = format!(
            "sbx-{}",
            Uuid::new_v4()
                .simple()
                .to_string()
                .chars()
                .take(8)
                .collect::<String>()
        );
        let cwd = self.confined_cwd(plan)?;
        if let Err(error) = self.launch(&name).await {
            self.delete(&name);
            return Err(error);
        }
        let command = self.build_exec(&name, &cwd, &plan.program, &plan.args)?;
        let mut capture = match run_guarded(&command, plan.timeout).await {
            Ok(capture) => capture,
            Err(error) => {
                self.delete(&name);
                return Err(error);
            }
        };
        if !capture.timed_out {
            capture.artifacts = self.measure_in(&name, plan).await;
        }
        self.delete(&name);
        Ok(capture)
    }

    /// Launches the throwaway instance and waits until it answers.
    async fn launch(&self, name: &str) -> Result<(), ExecFailure> {
        let memory = format!("limits.memory={EPHEMERAL_MEMORY}");
        let cpu = format!("limits.cpu.priority={EPHEMERAL_CPU}");
        let argv = vec![
            "launch".to_string(),
            SANDBOX_IMAGE.to_string(),
            name.to_string(),
            "--config".to_string(),
            memory,
            "--config".to_string(),
            cpu,
        ];
        let command = self.build(&argv)?;
        let launched = run_guarded(&command, LAUNCH_TIMEOUT).await?;
        if launched.exit_code != Some(0) {
            return Err(ExecFailure::Spawn(format!(
                "the sandbox instance could not be launched: {}",
                launched.stderr.trim()
            )));
        }
        for _ in 0..LAUNCH_ATTEMPTS {
            if self.is_running(name).await? {
                return Ok(());
            }
            tokio::time::sleep(LAUNCH_POLL).await;
        }
        Err(ExecFailure::Spawn(
            "the sandbox instance did not become ready".to_string(),
        ))
    }

    /// True when the instance is up.
    async fn is_running(&self, name: &str) -> Result<bool, ExecFailure> {
        let argv = vec![
            "list".to_string(),
            name.to_string(),
            "--format".to_string(),
            "csv".to_string(),
            "-c".to_string(),
            "s".to_string(),
        ];
        let command = self.build(&argv)?;
        let listed = run_guarded(&command, Duration::from_secs(30)).await?;
        Ok(listed.stdout.to_ascii_uppercase().contains("RUNNING"))
    }

    /// Best-effort teardown. A failed delete is logged, never returned: the run
    /// already has its outcome.
    fn delete(&self, name: &str) {
        let argv = vec![
            "delete".to_string(),
            "--force".to_string(),
            name.to_string(),
        ];
        match self.build(&argv) {
            Ok(command) => {
                let name = name.to_string();
                tokio::spawn(async move {
                    if let Ok(capture) = run_guarded(&command, Duration::from_secs(120)).await {
                        if capture.exit_code != Some(0) {
                            botlog::safe_warn!(
                                "sandbox instance {name} cleanup exited {}",
                                capture.exit_code.map_or(-1, |code| code)
                            );
                        }
                    }
                });
            }
            Err(error) => {
                botlog::safe_warn!("sandbox instance {name} cleanup skipped: {}", error.detail());
            }
        }
    }

    /// Measures every declared artifact inside one instance.
    async fn measure_in(&self, instance: &str, plan: &SandboxPlan) -> Vec<SandboxArtifact> {
        let cwd = match self.confined_cwd(plan) {
            Ok(cwd) => cwd,
            Err(error) => {
                botlog::safe_warn!("sandbox artifacts not measured: {}", error.detail());
                return Vec::new();
            }
        };
        let mut artifacts = Vec::new();
        for path in &plan.artifacts {
            let full = format!("{cwd}/{path}");
            let (size_argv, digest_argv) = measurement_argv(
                &["exec".to_string(), instance.to_string(), "--".to_string()],
                &full,
            );
            let size_command = match self.build(&size_argv) {
                Ok(command) => command,
                Err(error) => {
                    botlog::safe_warn!("sandbox artifact {path} not measured: {}", error.detail());
                    continue;
                }
            };
            let digest_command = match self.build(&digest_argv) {
                Ok(command) => command,
                Err(error) => {
                    botlog::safe_warn!("sandbox artifact {path} not measured: {}", error.detail());
                    continue;
                }
            };
            match measure_artifact(path, &size_command, &digest_command).await {
                Some(artifact) => artifacts.push(artifact),
                None => {
                    botlog::safe_warn!("sandbox artifact {path} could not be measured");
                }
            }
        }
        artifacts
    }
}

#[async_trait]
impl SandboxBackend for ContainerBackend {
    fn kind(&self) -> SandboxBackendKind {
        SandboxBackendKind::Container
    }

    async fn available(&self) -> Result<(), String> {
        let argv = vec![
            "list".to_string(),
            "--format".to_string(),
            "csv".to_string(),
        ];
        let command = self.build(&argv).map_err(|error| {
            format!("the container launcher is not allowed: {}", error.detail())
        })?;
        let listed = run_guarded(&command, Duration::from_secs(30))
            .await
            .map_err(|error| format!("the container CLI did not answer: {}", error.detail()))?;
        if listed.exit_code != Some(0) {
            return Err(format!(
                "the container CLI exited {}",
                listed.exit_code.map_or(-1, |code| code)
            ));
        }
        if let Some(instance) = self.instance.as_deref() {
            let argv = vec!["info".to_string(), instance.to_string()];
            let command = self.build(&argv).map_err(|error| {
                format!("the container launcher is not allowed: {}", error.detail())
            })?;
            let info = run_guarded(&command, Duration::from_secs(30))
                .await
                .map_err(|error| {
                    format!("the workspace container did not answer: {}", error.detail())
                })?;
            if info.exit_code != Some(0) {
                return Err(format!(
                    "the workspace container {instance} is not reachable: {}",
                    info.stderr.trim()
                ));
            }
        }
        Ok(())
    }

    async fn execute(&self, plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure> {
        match self.instance.as_deref() {
            Some(instance) => {
                let cwd = self.confined_cwd(plan)?;
                let command = self.build_exec(instance, &cwd, &plan.program, &plan.args)?;
                run_guarded(&command, plan.timeout).await
            }
            None => self.run_ephemeral(plan).await,
        }
    }

    async fn measure(&self, path: &str, cwd: Option<&str>) -> Option<SandboxArtifact> {
        let instance = self.instance.as_deref()?;
        let confined = confine_cwd(CONTAINER_ROOT, cwd)?;
        let full = format!("{confined}/{path}");
        let (size_argv, digest_argv) = measurement_argv(
            &["exec".to_string(), instance.to_string(), "--".to_string()],
            &full,
        );
        let size_command = self.build(&size_argv).ok()?;
        let digest_command = self.build(&digest_argv).ok()?;
        measure_artifact(path, &size_command, &digest_command).await
    }

    fn owns_artifact_collection(&self) -> bool {
        self.instance.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::backend::SandboxBackend;
    use super::{ContainerBackend, CONTAINER_ROOT, SANDBOX_IMAGE};
    use crate::core::sandbox::command::SandboxCommand;
    use crate::core::sandbox::guard::{evaluate, GuardDecision};

    #[test]
    fn the_image_and_the_root_are_the_contract() {
        assert_eq!(SANDBOX_IMAGE, "images:ubuntu/24.04");
        assert_eq!(CONTAINER_ROOT, "/sandbox");
    }

    #[test]
    fn an_ephemeral_backend_owns_its_artifacts() {
        let backend = ContainerBackend::ephemeral("incus");
        assert!(backend.owns_artifact_collection());
        assert_eq!(backend.kind().as_str(), "container");
    }

    #[test]
    fn a_shared_backend_measures_through_the_configured_instance() {
        let backend = ContainerBackend::shared("incus", "agent-1");
        assert!(!backend.owns_artifact_collection());
        let plan = match evaluate(&SandboxCommand::new("pandoc").arg("in.md")) {
            GuardDecision::Ready(plan) => plan,
            GuardDecision::Refused(_) => return,
        };
        assert_eq!(
            backend.confined_cwd(&plan).unwrap_or_default(),
            CONTAINER_ROOT.to_string()
        );
    }

    #[tokio::test]
    async fn a_launcher_outside_the_allowlist_fails_the_run() {
        let backend = ContainerBackend::ephemeral("not-an-incus-binary");
        let error = backend.available().await.err().unwrap_or_default();
        assert!(error.contains("not allowed"), "{error}");
    }
}
