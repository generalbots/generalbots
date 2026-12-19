//! Best-effort Vibe VM lifecycle projection into the scale placement store
//! (#4563/#4564). Local Incus operations remain authoritative for this host;
//! the durable placement row carries the fenced owner, generation and observed
//! state so another replica/host can recover or move the workload.

use crate::types::DbPool;
use crate::vm_lifecycle::VmInstance;
use botcontracts::placement::WorkloadId;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn host_id() -> String {
    std::env::var("GB_HOST_ID")
        .or_else(|_| std::env::var("GB_REPLICA_ID"))
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "local".to_string())
}

fn states(status: &str) -> (&'static str, &'static str) {
    match status {
        "deleted" => ("deleted", "stopped"),
        "running" => ("running", "running"),
        "stopped" => ("running", "stopped"),
        "failed" | "unavailable" => ("running", "failed"),
        "missing" => ("running", "unknown"),
        _ => ("running", "starting"),
    }
}

pub(crate) fn sync_vm_placement(pool: &DbPool, inst: &VmInstance, status: &str) {
    let workload = WorkloadId::project(inst.project_id.to_string(), inst.env.clone());
    let workload_key = workload.stable_key();
    let (desired, observed) = states(status);
    let storage_reference = format!("gbdrive://vibe/{}/{}", inst.project_id, inst.env);
    let image_version = format!("incus:{}:{}", inst.tier, inst.id);
    let store = botscale_pg::placement::PgPlacementStore::new(pool.clone());
    if let Err(error) = store.observe_workload(
        &inst.container_name,
        &workload_key,
        "project_environment",
        &inst.project_id.to_string(),
        &inst.env,
        &host_id(),
        &storage_reference,
        &image_version,
        desired,
        observed,
        now_ms(),
    ) {
        log::warn!(
            "Vibe placement sync failed for {} ({status}): {error}",
            inst.container_name
        );
    }
}
