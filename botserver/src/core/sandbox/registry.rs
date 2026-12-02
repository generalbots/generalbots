//! The registry: one entry point, four backends, no silent fallback (#3093).
//!
//! The order of a run is fixed, and it is the same for every backend:
//! resolve the selection, run the guard, probe the backend, execute. A run that
//! cannot follow that order fails with a sanitized error. It is never retried
//! on the local backend, so a misconfigured or unreachable backend is visible
//! instead of quietly moving an isolated command onto the botserver host.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use super::backend::{SandboxBackend, finish};
use super::command::SandboxCommand;
use super::config::SandboxConfig;
use super::container::ContainerBackend;
use super::exec::ExecFailure;
use super::guard::{GuardDecision, evaluate};
use super::kind::SandboxBackendKind;
use super::local::LocalBackend;
use super::outcome::SandboxOutcome;
use super::selection::{SCOPE_CONFIGURED, SandboxSelection, SelectionError};
use super::serverless::ServerlessBackend;
use super::ssh::SshBackend;

/// The backends this node can run, keyed by identity.
pub struct SandboxRegistry {
    backends: HashMap<SandboxBackendKind, Arc<dyn SandboxBackend>>,
    default: SandboxBackendKind,
}

impl SandboxRegistry {
    /// Builds the registry from the environment. A backend that is not
    /// configured is simply absent, so a run that asks for it fails.
    pub fn new(config: &SandboxConfig, default: SandboxBackendKind) -> Self {
        let mut backends: HashMap<SandboxBackendKind, Arc<dyn SandboxBackend>> = HashMap::new();
        backends.insert(
            SandboxBackendKind::Local,
            Arc::new(LocalBackend::new(config.local_root.clone())),
        );
        if config.container_configured() {
            let backend = match config.container_instance.as_deref() {
                Some(instance) => ContainerBackend::shared(&config.incus_bin, instance),
                None => ContainerBackend::ephemeral(&config.incus_bin),
            };
            backends.insert(SandboxBackendKind::Container, Arc::new(backend));
        }
        if let Some(host) = config.ssh_host.as_deref() {
            let backend = SshBackend::new(
                host,
                config.ssh_port,
                &config.ssh_user,
                config.ssh_identity.clone(),
            );
            backends.insert(SandboxBackendKind::Ssh, Arc::new(backend));
        }
        if let Some(url) = config.serverless_url.as_deref() {
            let backend = ServerlessBackend::new(
                url,
                config.serverless_token.clone(),
                config.serverless_health_path.clone(),
            );
            backends.insert(SandboxBackendKind::Serverless, Arc::new(backend));
        }
        Self { backends, default }
    }

    /// Reads the environment and builds the registry.
    pub fn from_env() -> Result<Self, SelectionError> {
        let config = SandboxConfig::from_env();
        let default = config.default_backend()?;
        Ok(Self::new(&config, default))
    }

    /// The backends this node can run.
    pub fn kinds(&self) -> Vec<SandboxBackendKind> {
        SandboxBackendKind::ALL
            .into_iter()
            .filter(|kind| self.backends.contains_key(kind))
            .collect()
    }

    /// The isolation contract of one backend, for the run detail.
    pub fn isolation(&self, kind: SandboxBackendKind) -> &'static str {
        match self.backends.get(&kind) {
            Some(backend) => backend.isolation(),
            None => kind.isolation_contract(),
        }
    }

    /// The configured default backend.
    pub fn default_backend(&self) -> SandboxBackendKind {
        self.default
    }

    /// Runs one command on the selected backend and reports the uniform
    /// outcome. The registry keeps no per-session state, so switching backend
    /// between two steps of the same run simply records a different backend on
    /// each step — the timeline never loses a frame.
    pub async fn execute(
        &self,
        selection: &SandboxSelection,
        command: &SandboxCommand,
    ) -> SandboxOutcome {
        let argv = command.argv();
        let requested = selection.requested();
        let (kind, scope) = match selection.resolve_detail(self.default) {
            Ok(resolved) => resolved,
            Err(error) => {
                // There is no layer to credit for an invalid name, so the
                // configured default is the honest record.
                return SandboxOutcome::unavailable(
                    self.default,
                    &argv,
                    SCOPE_CONFIGURED,
                    requested,
                    &error.message(),
                );
            }
        };
        let plan = match evaluate(command) {
            GuardDecision::Ready(plan) => plan,
            GuardDecision::Refused(refusal) => {
                return SandboxOutcome::refused(kind, &argv, scope, requested, &refusal.message());
            }
        };
        let Some(backend) = self.backends.get(&kind).cloned() else {
            return SandboxOutcome::unavailable(
                kind,
                &argv,
                scope,
                requested,
                &format!("the {kind} sandbox backend is not configured on this node"),
            );
        };
        match backend.available().await {
            Ok(()) => {}
            Err(detail) => {
                return SandboxOutcome::unavailable(kind, &argv, scope, requested, &detail);
            }
        }
        let started = Instant::now();
        match finish(backend.as_ref(), &plan).await {
            Ok(mut capture) => {
                let wall = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                capture.wall_time_ms = capture.wall_time_ms.max(wall);
                SandboxOutcome::executed(kind, &argv, scope, requested, capture)
            }
            Err(ExecFailure::Refused(detail)) => {
                SandboxOutcome::refused(kind, &argv, scope, requested, &detail)
            }
            Err(failure) => {
                SandboxOutcome::unavailable(kind, &argv, scope, requested, &failure.detail())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;

    use super::SandboxRegistry;
    use crate::core::sandbox::backend::SandboxBackend;
    use crate::core::sandbox::command::{SandboxCommand, SandboxPlan};
    use crate::core::sandbox::config::SandboxConfig;
    use crate::core::sandbox::exec::ExecFailure;
    use crate::core::sandbox::kind::SandboxBackendKind;
    use crate::core::sandbox::outcome::{ExecutionCapture, SandboxArtifact, SandboxStatus};
    use crate::core::sandbox::selection::SandboxSelection;
    use crate::core::sandbox::ssh::SshBackend;

    struct Unreachable;

    #[async_trait]
    impl SandboxBackend for Unreachable {
        fn kind(&self) -> SandboxBackendKind {
            SandboxBackendKind::Ssh
        }

        async fn available(&self) -> Result<(), String> {
            Err("the host did not answer".to_string())
        }

        async fn execute(&self, _plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure> {
            Ok(ExecutionCapture {
                exit_code: Some(0),
                ..ExecutionCapture::default()
            })
        }

        async fn measure(&self, path: &str, cwd: Option<&str>) -> Option<SandboxArtifact> {
            botlog::safe_debug!("an unreachable backend reports no artifact {path} (cwd {cwd:?})");
            None
        }
    }

    fn config() -> SandboxConfig {
        SandboxConfig {
            default_backend: None,
            local_root: std::env::temp_dir().join("gb-sandbox-registry-test"),
            incus_bin: "incus".to_string(),
            container_instance: None,
            container_ephemeral: false,
            ssh_host: Some("unreachable.invalid".to_string()),
            ssh_port: 22,
            ssh_user: "runner".to_string(),
            ssh_identity: None,
            serverless_url: None,
            serverless_token: None,
            serverless_health_path: None,
            probe_timeout: std::time::Duration::from_secs(5),
        }
    }

    /// A session that selected one backend, with no run override.
    fn selection(session: Option<&str>) -> SandboxSelection {
        SandboxSelection {
            agent: None,
            session: session.map(str::to_string),
            run: None,
        }
    }

    /// A per-run override: the most specific layer, used by the tests that
    /// pin a backend for a single step.
    fn run_override(name: &str) -> SandboxSelection {
        SandboxSelection {
            agent: None,
            session: None,
            run: Some(name.to_string()),
        }
    }

    #[tokio::test]
    async fn a_down_backend_fails_the_run_instead_of_falling_back() {
        let config = config();
        let mut registry = SandboxRegistry::new(&config, SandboxBackendKind::Local);
        registry
            .backends
            .insert(SandboxBackendKind::Ssh, Arc::new(Unreachable));
        let selection = SandboxSelection {
            agent: None,
            session: Some("ssh".to_string()),
            run: None,
        };
        let outcome = registry
            .execute(&selection, &SandboxCommand::new("true"))
            .await;
        assert_eq!(outcome.status, SandboxStatus::Unavailable);
        assert_eq!(outcome.backend, SandboxBackendKind::Ssh);
        assert!(!outcome.was_executed());
    }

    #[tokio::test]
    async fn an_allowlisted_command_runs_on_the_local_backend() {
        let registry = SandboxRegistry::new(&config(), SandboxBackendKind::Local);
        let outcome = registry
            .execute(&SandboxSelection::new(), &SandboxCommand::new("true"))
            .await;
        assert_eq!(outcome.backend, SandboxBackendKind::Local);
        assert_eq!(outcome.selection_scope, "configured");
        assert!(outcome.was_executed());
    }

    #[tokio::test]
    async fn a_refused_command_never_reaches_a_backend() {
        let registry = SandboxRegistry::new(&config(), SandboxBackendKind::Local);
        let outcome = registry
            .execute(
                &SandboxSelection::new(),
                &SandboxCommand::new("nc").arg("-l"),
            )
            .await;
        assert_eq!(outcome.status, SandboxStatus::Refused);
        assert!(outcome.refusal.is_some());
    }

    #[tokio::test]
    async fn an_unconfigured_backend_fails_the_run() {
        let registry = SandboxRegistry::new(&config(), SandboxBackendKind::Local);
        let selection = SandboxSelection {
            agent: None,
            session: None,
            run: Some("serverless".to_string()),
        };
        let outcome = registry
            .execute(&selection, &SandboxCommand::new("true"))
            .await;
        assert_eq!(outcome.status, SandboxStatus::Unavailable);
        assert_eq!(outcome.backend, SandboxBackendKind::Serverless);
    }

    #[tokio::test]
    async fn an_unknown_backend_name_fails_the_run() {
        let registry = SandboxRegistry::new(&config(), SandboxBackendKind::Local);
        let selection = SandboxSelection {
            agent: None,
            session: None,
            run: Some("vm".to_string()),
        };
        let outcome = registry
            .execute(&selection, &SandboxCommand::new("true"))
            .await;
        assert_eq!(outcome.status, SandboxStatus::Unavailable);
    }

    #[tokio::test]
    async fn the_same_command_is_refused_identically_on_two_backends() {
        let registry = SandboxRegistry::new(&config(), SandboxBackendKind::Local);
        let command = SandboxCommand::new("nc").arg("-l");
        let local = registry.execute(&run_override("local"), &command).await;
        let remote = registry
            .execute(&run_override("serverless"), &command)
            .await;
        // The guard runs before the backend is even looked up, so the refusal
        // text is the same whether the selected backend could have run it.
        assert_eq!(local.status, SandboxStatus::Refused);
        assert_eq!(remote.status, SandboxStatus::Refused);
        assert_eq!(local.refusal, remote.refusal);
    }

    #[tokio::test]
    async fn switching_backend_between_steps_records_each_step() {
        let registry = SandboxRegistry::new(&config(), SandboxBackendKind::Local);
        let first = registry
            .execute(&selection(Some("local")), &SandboxCommand::new("true"))
            .await;
        let second = registry
            .execute(&selection(Some("serverless")), &SandboxCommand::new("true"))
            .await;
        assert_eq!(first.backend, SandboxBackendKind::Local);
        assert_eq!(first.selection_scope, "session");
        // The second step failed because that backend is not configured — the
        // first step's outcome is unaffected and nothing ran locally instead.
        assert_eq!(second.backend, SandboxBackendKind::Serverless);
        assert_eq!(second.status, SandboxStatus::Unavailable);
        assert_eq!(second.requested_backend.as_deref(), Some("serverless"));
    }

    #[test]
    fn the_registry_knows_its_isolation_contract() {
        let registry = SandboxRegistry::new(&config(), SandboxBackendKind::Local);
        assert!(
            registry
                .isolation(SandboxBackendKind::Local)
                .contains("same host")
        );
        assert!(
            registry
                .isolation(SandboxBackendKind::Container)
                .contains("images:ubuntu/24.04")
        );
        assert_eq!(
            registry.kinds(),
            vec![SandboxBackendKind::Local, SandboxBackendKind::Ssh]
        );
    }

    #[test]
    fn an_ssh_backend_is_built_from_the_configuration() {
        let config = config();
        let backend = SshBackend::new(
            config.ssh_host.as_deref().unwrap_or(""),
            config.ssh_port,
            &config.ssh_user,
            None,
        );
        assert_eq!(backend.kind(), SandboxBackendKind::Ssh);
    }
}
