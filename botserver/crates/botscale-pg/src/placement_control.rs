//! Vibe control-plane placement decisions and fenced host command dispatch.
//!
//! The control plane persists the authoritative host/generation record and
//! enqueues a `vibe-host` job on the selected host. Host agents execute the
//! command over their authenticated channel (or direct database fallback) and
//! re-check the same generation fence before touching Incus.

use botcontracts::jobs::JobRecord;
use botcontracts::placement::{
    choose_host, VmPlacement, WorkloadId, WorkloadKind,
};
use serde_json::json;
use uuid::Uuid;

use crate::placement::PgPlacementStore;
use crate::scheduler::PgSchedulerStore;
use crate::PgPool;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn heartbeat_ttl_ms() -> i64 {
    std::env::var("GB_HOST_HEARTBEAT_TTL_MS")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(30_000)
}

#[derive(Debug, Clone)]
pub struct PlacementCommand {
    pub tenant_id: String,
    pub operation: String,
    pub workload: WorkloadId,
    pub vm_id: Option<String>,
    pub preferred_host: Option<String>,
    pub new_host: Option<String>,
    pub required_labels: Vec<String>,
    pub storage_reference: String,
    pub image_version: String,
    pub tier: String,
    pub runner_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct PlacementDispatch {
    pub job_id: String,
    pub placement: VmPlacement,
}

pub struct PlacementController {
    pool: PgPool,
}

impl PlacementController {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Choose/retain a host, update the fenced placement record and enqueue
    /// the command for the owning host. `move` requires `new_host` and
    /// increments the generation so stale commands from the former host fail.
    pub fn dispatch(&self, command: &PlacementCommand) -> Result<PlacementDispatch, String> {
        let operation = command.operation.trim().to_ascii_lowercase();
        if operation.is_empty() {
            return Err("invalid: placement operation is required".to_string());
        }
        let tenant_id = command.tenant_id.trim();
        if tenant_id.is_empty() {
            return Err("invalid: tenant id is required".to_string());
        }
        let store = PgPlacementStore::new(self.pool.clone());
        let workload_key = command.workload.stable_key();
        let now = now_ms();
        let mut placement = match store.placement_by_key(&workload_key)? {
            Some(existing) => existing,
            None => {
                if operation == "move" || operation == "stop" || operation == "delete" || operation == "sync" {
                    return Err("unknown workload placement".to_string());
                }
                let hosts = store.hosts()?;
                let decision = choose_host(
                    &command.workload,
                    &hosts,
                    command.preferred_host.as_deref(),
                    &command.required_labels,
                    now,
                    heartbeat_ttl_ms(),
                )
                .ok_or_else(|| "no eligible host with available capacity".to_string())?;
                let vm_id = command
                    .vm_id
                    .clone()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| format!("vm-{}", Uuid::new_v4().simple()));
                let kind = match command.workload.kind {
                    WorkloadKind::AgentHome => "agent_home",
                    WorkloadKind::ProjectEnvironment => "project_environment",
                };
                store.place(
                    &vm_id,
                    &workload_key,
                    kind,
                    &command.workload.owner_id,
                    &command.workload.environment,
                    &decision.host_id,
                    &command.storage_reference,
                    &command.image_version,
                    now,
                )?
            }
        };

        if operation == "move" {
            let new_host = command
                .new_host
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "invalid: move requires new_host".to_string())?;
            placement = store.move_workload(&workload_key, new_host, now)?;
        } else if matches!(operation.as_str(), "stop" | "delete" | "suspend") {
            let (desired, observed) = match operation.as_str() {
                "stop" => ("stopped", "stopped"),
                "delete" => ("deleted", "stopped"),
                "suspend" => ("suspended", "suspended"),
                _ => ("running", "starting"),
            };
            placement = store.observe_workload(
                &placement.vm_id,
                &workload_key,
                match command.workload.kind {
                    WorkloadKind::AgentHome => "agent_home",
                    WorkloadKind::ProjectEnvironment => "project_environment",
                },
                &command.workload.owner_id,
                &command.workload.environment,
                &placement.host_id,
                &placement.storage_reference,
                &placement.image_version,
                desired,
                observed,
                now,
            )?;
            // Desired/observed state is projected but host/lease/generation
            // remain authoritative on the existing row.
        }

        let scheduler = PgSchedulerStore::new(self.pool.clone());
        let job_id = format!("vibe-{}-{}", operation, Uuid::new_v4().simple());
        let occurrence_key = format!(
            "vibe-host:{}:{}:{}:{}",
            placement.host_id, placement.placement_generation, operation, job_id
        );
        let job = JobRecord::queued(
            job_id.clone(),
            tenant_id,
            "vibe-host",
            occurrence_key.clone(),
            occurrence_key,
        );
        let payload = json!({
            "operation": operation.clone(),
            "workload_key": workload_key.clone(),
            "workload_kind": match command.workload.kind {
                WorkloadKind::AgentHome => "agent_home",
                WorkloadKind::ProjectEnvironment => "project_environment",
            },
            "host_id": placement.host_id.clone(),
            "placement_generation": placement.placement_generation,
            "generation": placement.placement_generation,
            "vm_id": placement.vm_id.clone(),
            "project_id": command.workload.owner_id.clone(),
            "env": command.workload.environment.clone(),
            "environment": command.workload.environment.clone(),
            "tier": command.tier.clone(),
            "runner_enabled": command.runner_enabled,
            "storage_reference": placement.storage_reference.clone(),
            "image_version": placement.image_version.clone(),
        });
        scheduler.enqueue(&job, payload)?;
        Ok(PlacementDispatch { job_id, placement })
    }
}
