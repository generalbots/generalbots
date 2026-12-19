//! Process role selection and drain state for the compatibility executable.
//!
//! `botserver` with no role flag remains `--role all`. Distributed deployments
//! can pass `--role gateway|realtime|office|agents|inference|vibe|vibe-host|
//! mail|scheduler|integrations` and `--workers N`; role-specific executables
//! live in their own small crates under `botserver/crates`.

use std::sync::OnceLock;

use botcontracts::roles::{ExecutionRole, RuntimeConfig};

static CONFIG: OnceLock<RuntimeConfig> = OnceLock::new();

/// Parse `--role`/`--workers` once before side effects. Invalid values return
/// a clear error and stop startup.
pub fn init_from_args(args: &[String]) -> Result<(), String> {
    let config = RuntimeConfig::parse_args(args)?;
    if CONFIG.set(config).is_err() {
        return Err("runtime role already initialized".to_string());
    }
    Ok(())
}

#[must_use]
pub fn role() -> ExecutionRole {
    CONFIG
        .get()
        .map(|config| config.role)
        .unwrap_or(ExecutionRole::All)
}

#[must_use]
pub fn config() -> Option<RuntimeConfig> {
    CONFIG.get().cloned()
}

/// Drain mode for rolling upgrades: `/health` stays live while `/ready`
/// deliberately stops advertising the replica to the edge.
#[must_use]
pub fn is_draining() -> bool {
    std::env::var("GB_DRAINING")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Wait for the process shutdown signal when a role has no public HTTP
/// listener (for example an Office-only worker or Vibe host).
pub async fn wait_for_shutdown() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            log::error!("Failed to install Ctrl+C handler: {error}");
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                log::error!("Failed to install SIGTERM handler: {error}");
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => log::info!("Shutdown signal received"),
        () = terminate => log::info!("Shutdown signal received"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_role_preserves_single_machine_mode() {
        let args = vec!["botserver".to_string()];
        let config = RuntimeConfig::parse_args(&args).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(config.role, ExecutionRole::All);
        assert_eq!(config.workers, 1);
    }
}
