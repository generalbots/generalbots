//! Process role selection and drain state for the compatibility executable.
//!
//! The compatibility runtime defaults to `all` after launcher selection. Deployments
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

/// Cell identity of this process in distributed cell mode (#4617). The
/// default `local` cell preserves single-machine `--role all` behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellRuntimeConfig {
    pub cell_id: String,
    pub region_id: String,
    pub endpoint: String,
    pub event_partition_count: u32,
    pub placement_shard_count: u32,
    pub cell_mode: bool,
}

#[must_use]
pub fn cell_config() -> CellRuntimeConfig {
    let cell_id = std::env::var("GB_CELL_ID")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| botcontracts::cell::DEFAULT_CELL_ID.to_string());
    let region_id = std::env::var("GB_REGION_ID")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| botcontracts::cell::DEFAULT_REGION_ID.to_string());
    let endpoint = std::env::var("GB_CELL_ENDPOINT")
        .ok()
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    let event_partition_count = std::env::var("GB_CELL_EVENT_PARTITIONS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| {
            *value > 0
                && *value <= botcontracts::cell::MAX_EVENT_PARTITIONS
                && (*value & (*value - 1)) == 0
        })
        .unwrap_or(32);
    let placement_shard_count = std::env::var("GB_CELL_PLACEMENT_SHARDS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| *value > 0 && *value <= botcontracts::cell::MAX_PLACEMENT_SHARDS)
        .unwrap_or(16);
    CellRuntimeConfig {
        cell_mode: cell_id != botcontracts::cell::DEFAULT_CELL_ID,
        cell_id,
        region_id,
        endpoint,
        event_partition_count,
        placement_shard_count,
    }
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
