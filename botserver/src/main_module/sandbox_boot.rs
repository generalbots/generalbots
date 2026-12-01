//! Builds the sandbox registry once per boot (#3101).
//!
//! The registry is built from the environment here — never per run — and
//! shared through `AppState::extensions`, so every command execution path
//! resolves the same backends. A backend that is not configured is simply
//! absent, and a run that asks for it fails instead of running somewhere else.

use crate::core::sandbox::{SandboxBackendKind, SandboxConfig, SandboxRegistry};

/// Builds the registry this node runs.
///
/// A rejected `GB_SANDBOX_BACKEND` is a deployment typo, not a run failure: it
/// is reported here, at boot, and the node registers the local backend instead.
/// A run that names a backend — its own override, its session's or its agent's
/// — is still refused by `selection.rs` with the value that was misspelled, so
/// the typo never becomes a silent `local`.
///
/// The desktop edition ships offline: its default is pinned to the local
/// backend and no remote backend is registered, so an offline install never
/// reaches out even with an inherited environment.
pub fn build_registry() -> SandboxRegistry {
    let mut config = SandboxConfig::from_env();
    if cfg!(feature = "desktop-local") {
        config.default_backend = None;
        config.container_instance = None;
        config.container_ephemeral = false;
        config.ssh_host = None;
        config.serverless_url = None;
        config.serverless_token = None;
    }
    let registry = match config.default_backend() {
        Ok(default) => SandboxRegistry::new(&config, default),
        Err(error) => {
            log::error!(
                "the configured sandbox default backend was rejected: {}; the local backend is registered until it is fixed",
                error.message()
            );
            SandboxRegistry::new(&config, SandboxBackendKind::Local)
        }
    };
    log::info!(
        "sandbox backends registered: {:?} (default {})",
        registry.kinds(),
        registry.default_backend()
    );
    registry
}

#[cfg(test)]
mod tests {
    use super::{build_registry, SandboxBackendKind};

    #[test]
    fn the_boot_registers_the_local_backend_at_least() {
        let registry = build_registry();
        assert!(registry.kinds().contains(&SandboxBackendKind::Local));
    }
}
