//! The SSH backend (#3093).
//!
//! The command runs on a remote host reached over the SSH transport; nothing
//! runs on the botserver host except the transport itself. A host that does not
//! answer fails the run — the registry never retries the command on the local
//! backend.

use std::time::Duration;

use async_trait::async_trait;
use botlib::security::command_guard::SafeCommand;

use super::backend::SandboxBackend;
use super::command::{confine_cwd, SandboxPlan};
use super::exec::{measure_artifact, measurement_argv, run_guarded, ExecFailure};
use super::kind::SandboxBackendKind;
use super::outcome::{ExecutionCapture, SandboxArtifact};

/// Root of the sandbox on the remote host.
pub const SSH_ROOT: &str = "/sandbox";
/// Budget for the availability probe.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Runs a guarded command on a remote host over the SSH transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshBackend {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Identity file, when the node configures one.
    pub identity: Option<String>,
}

impl SshBackend {
    /// A backend for one remote host.
    pub fn new(host: &str, port: u16, user: &str, identity: Option<String>) -> Self {
        Self {
            host: host.to_string(),
            port,
            user: user.to_string(),
            identity,
        }
    }

    /// One transport invocation of a remote command line.
    fn build(&self, remote_command: &str) -> Result<SafeCommand, ExecFailure> {
        let script = self.transport_script(remote_command);
        let command = SafeCommand::new("sh").map_err(|error| {
            ExecFailure::Spawn(format!("the transport launcher is not allowed: {error}"))
        })?;
        let command = command
            .arg("-c")
            .map_err(|error| ExecFailure::Spawn(error.to_string()))?;
        command
            .trusted_shell_script_arg(&script)
            .map_err(|error| ExecFailure::Refused(error.to_string()))
    }

    /// The transport script.
    ///
    /// The remote command is wrapped in double quotes: every token inside it is
    /// single-quoted by [`quote_all`], and the shared guard has already refused
    /// `$`, backticks, double quotes and backslashes in every argument, so the
    /// nested quoting can neither expand nor terminate.
    fn transport_script(&self, remote_command: &str) -> String {
        let mut transport = format!("ssh -p {} -o BatchMode=yes", self.port);
        if let Some(identity) = self.identity.as_deref() {
            transport.push_str(" -i ");
            transport.push_str(identity);
        }
        format!(
            "{transport} {}@{} \"{remote_command}\"",
            self.user, self.host
        )
    }

    /// The working directory, confined to the sandbox root on the remote host.
    fn confined_cwd(&self, plan: &SandboxPlan) -> Result<String, ExecFailure> {
        confine_cwd(SSH_ROOT, plan.cwd.as_deref()).ok_or_else(|| {
            ExecFailure::Refused("the working directory escapes the sandbox root".to_string())
        })
    }
}

/// Wraps every token in single quotes. A quote can never appear inside a token:
/// the guard rejects it as a shell metacharacter, so the quoting is exact.
fn quote_all(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|token| format!("'{token}'"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[async_trait]
impl SandboxBackend for SshBackend {
    fn kind(&self) -> SandboxBackendKind {
        SandboxBackendKind::Ssh
    }

    async fn available(&self) -> Result<(), String> {
        let command = self
            .build("true")
            .map_err(|error| format!("the transport could not be built: {}", error.detail()))?;
        let probe = run_guarded(&command, PROBE_TIMEOUT)
            .await
            .map_err(|error| format!("the ssh host did not answer: {}", error.detail()))?;
        if probe.exit_code != Some(0) {
            return Err(format!(
                "the ssh host refused the probe: {}",
                probe.stderr.trim()
            ));
        }
        Ok(())
    }

    async fn execute(&self, plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure> {
        let cwd = self.confined_cwd(plan)?;
        let mut tokens = vec![plan.program.clone()];
        tokens.extend(plan.args.iter().cloned());
        let remote = format!("cd '{}' && {}", cwd, quote_all(&tokens));
        let command = self.build(&remote)?;
        run_guarded(&command, plan.timeout).await
    }

    async fn measure(&self, path: &str, cwd: Option<&str>) -> Option<SandboxArtifact> {
        let confined = confine_cwd(SSH_ROOT, cwd)?;
        let full = format!("{confined}/{path}");
        let (size_argv, digest_argv) = measurement_argv(&[], &full);
        let size_command = self.build(&quote_all(&size_argv)).ok()?;
        let digest_command = self.build(&quote_all(&digest_argv)).ok()?;
        measure_artifact(path, &size_command, &digest_command).await
    }
}

#[cfg(test)]
mod tests {
    use super::{quote_all, SshBackend, SSH_ROOT};
    use crate::core::sandbox::command::SandboxCommand;
    use crate::core::sandbox::guard::{evaluate, GuardDecision};

    #[test]
    fn every_token_is_quoted_so_no_argument_can_change_the_command() {
        assert_eq!(
            quote_all(&["pandoc".to_string(), "in out.md".to_string()]),
            "'pandoc' 'in out.md'"
        );
    }

    #[test]
    fn the_transport_names_the_host_and_the_port() {
        let backend = SshBackend::new("sandbox.example", 2222, "runner", None);
        let script = backend.transport_script("true");
        assert!(script.contains("ssh -p 2222"));
        assert!(script.contains("runner@sandbox.example"));
        assert!(script.ends_with("\"true\""));
    }

    #[test]
    fn a_working_directory_is_confined_before_it_reaches_the_host() {
        let backend = SshBackend::new("sandbox.example", 22, "runner", None);
        let mut plan = match evaluate(&SandboxCommand::new("true")) {
            GuardDecision::Ready(plan) => plan,
            GuardDecision::Refused(_) => return,
        };
        assert_eq!(
            backend.confined_cwd(&plan).unwrap_or_default(),
            SSH_ROOT.to_string()
        );
        plan.cwd = Some("/../escape".to_string());
        assert!(backend.confined_cwd(&plan).is_err());
    }
}
