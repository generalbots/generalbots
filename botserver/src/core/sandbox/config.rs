//! Environment configuration for every backend (#3093).
//!
//! Every knob is an environment variable read at registry construction, so a
//! secret (the bearer token, an SSH identity reference) lives in the process
//! environment or in Vault and is never written into the repository. A missing
//! value means the backend is not registered — which fails a run that asked for
//! it, instead of silently running the command somewhere else.

use std::path::PathBuf;
use std::time::Duration;

use super::kind::SandboxBackendKind;
use super::selection::{SelectionError, SCOPE_CONFIGURED};

/// Root of the local sandbox.
pub const DEFAULT_LOCAL_ROOT: &str = "/tmp/gb-sandbox";
/// The Incus binary the container backend drives.
pub const DEFAULT_INCUS_BIN: &str = "incus";
/// SSH user used when none is configured.
pub const DEFAULT_SSH_USER: &str = "runner";
/// SSH port used when none is configured.
pub const DEFAULT_SSH_PORT: u16 = 22;
/// Budget of the availability probe.
const DEFAULT_PROBE_MS: u64 = 30_000;

/// Configuration for the four backends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxConfig {
    /// Raw value of `GB_SANDBOX_BACKEND`, parsed on demand so a typo is a
    /// refusal rather than a silent default.
    pub default_backend: Option<String>,
    /// Root of the local sandbox.
    pub local_root: PathBuf,
    /// Incus binary (name or wrapper path).
    pub incus_bin: String,
    /// Workspace instance the container backend reuses, when configured.
    pub container_instance: Option<String>,
    /// Launch a throwaway instance per run instead of reusing one.
    pub container_ephemeral: bool,
    /// Remote host of the SSH backend.
    pub ssh_host: Option<String>,
    pub ssh_port: u16,
    pub ssh_user: String,
    /// Identity file, when the node configures one.
    pub ssh_identity: Option<String>,
    /// Endpoint of the serverless backend.
    pub serverless_url: Option<String>,
    /// Bearer token for that endpoint, from the environment or Vault.
    pub serverless_token: Option<String>,
    /// Optional health path probed before a run.
    pub serverless_health_path: Option<String>,
    /// Budget of the availability probe.
    pub probe_timeout: Duration,
}

/// Trims an environment variable; a blank value counts as unset.
fn env_value(key: &str) -> Option<String> {
    let value = std::env::var(key).ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Reads a boolean flag.
fn env_flag(key: &str) -> bool {
    matches!(
        env_value(key).as_deref(),
        Some("1") | Some("true") | Some("yes")
    )
}

/// Reads a positive integer, falling back to `default`.
fn env_u64(key: &str, default: u64) -> u64 {
    env_value(key)
        .as_deref()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

/// Reads a port, falling back to `default`.
fn env_u16(key: &str, default: u16) -> u16 {
    env_value(key)
        .as_deref()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

impl SandboxConfig {
    /// Reads the whole configuration from the environment.
    pub fn from_env() -> Self {
        Self {
            default_backend: Self::configured_default(),
            local_root: PathBuf::from(
                env_value("GB_SANDBOX_LOCAL_ROOT")
                    .unwrap_or_else(|| DEFAULT_LOCAL_ROOT.to_string()),
            ),
            incus_bin: env_value("GB_SANDBOX_INCUS_BIN")
                .unwrap_or_else(|| DEFAULT_INCUS_BIN.to_string()),
            container_instance: env_value("GB_SANDBOX_CONTAINER"),
            container_ephemeral: env_flag("GB_SANDBOX_CONTAINER_EPHEMERAL"),
            ssh_host: env_value("GB_SANDBOX_SSH_HOST"),
            ssh_port: env_u16("GB_SANDBOX_SSH_PORT", DEFAULT_SSH_PORT),
            ssh_user: env_value("GB_SANDBOX_SSH_USER")
                .unwrap_or_else(|| DEFAULT_SSH_USER.to_string()),
            ssh_identity: env_value("GB_SANDBOX_SSH_IDENTITY"),
            serverless_url: env_value("GB_SANDBOX_SERVERLESS_URL"),
            serverless_token: env_value("GB_SANDBOX_SERVERLESS_TOKEN"),
            serverless_health_path: env_value("GB_SANDBOX_SERVERLESS_HEALTH_PATH"),
            probe_timeout: Duration::from_millis(env_u64(
                "GB_SANDBOX_PROBE_TIMEOUT_MS",
                DEFAULT_PROBE_MS,
            )),
        }
    }

    /// The configured default backend name.
    ///
    /// The desktop edition ships offline, so it pins the default to the local
    /// backend and ignores an inherited `GB_SANDBOX_BACKEND`: a server profile
    /// must not make an offline install reach for a container or a remote host.
    fn configured_default() -> Option<String> {
        if cfg!(feature = "desktop-local") {
            None
        } else {
            env_value("GB_SANDBOX_BACKEND")
        }
    }

    /// The configured default, or the local backend when none is set.
    pub fn default_backend(&self) -> Result<SandboxBackendKind, SelectionError> {
        match self.default_backend.as_deref() {
            Some(value) => match SandboxBackendKind::parse(value) {
                Some(kind) => Ok(kind),
                None => Err(SelectionError::UnknownBackend {
                    value: value.to_string(),
                    scope: SCOPE_CONFIGURED,
                }),
            },
            None => Ok(SandboxBackendKind::Local),
        }
    }

    /// True when a container can be run: a workspace instance is configured, or
    /// the node allows a throwaway instance per run.
    pub fn container_configured(&self) -> bool {
        self.container_instance.is_some() || self.container_ephemeral
    }

    /// True when an SSH target is configured.
    pub fn ssh_configured(&self) -> bool {
        self.ssh_host.is_some()
    }

    /// True when a remote execution endpoint is configured.
    pub fn serverless_configured(&self) -> bool {
        self.serverless_url.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::SandboxConfig;
    use crate::core::sandbox::kind::SandboxBackendKind;

    #[test]
    fn the_default_backend_is_local_when_nothing_is_configured() {
        let config = SandboxConfig {
            default_backend: None,
            local_root: std::env::temp_dir().join("gb-sandbox-config-test"),
            incus_bin: "incus".to_string(),
            container_instance: None,
            container_ephemeral: false,
            ssh_host: None,
            ssh_port: 22,
            ssh_user: "runner".to_string(),
            ssh_identity: None,
            serverless_url: None,
            serverless_token: None,
            serverless_health_path: None,
            probe_timeout: std::time::Duration::from_secs(30),
        };
        assert_eq!(config.default_backend(), Ok(SandboxBackendKind::Local));
        assert!(!config.container_configured());
        assert!(!config.ssh_configured());
        assert!(!config.serverless_configured());
    }

    #[test]
    fn an_ephemeral_container_needs_no_instance() {
        let mut config = SandboxConfig::from_env();
        config.container_ephemeral = true;
        assert!(config.container_configured());
    }
}
