//! Vibe host-agent command execution (#4563/#4565).
//!
//! Executes fenced VM lifecycle commands on the local Incus host after the
//! control plane has claimed the command for this host. Every destructive or
//! state-changing command re-checks the placement generation fence before
//! touching Incus. Failover/move requires a configured shared Incus storage
//! pool so a VM recreated on another host attaches the same durable workspace
//! volume rather than silently starting empty.

use botscale_pg::placement::PgPlacementStore;
use serde_json::Value;
use uuid::Uuid;

use crate::projects::ProjectRegistry;
use crate::types::DbPool;
use crate::vm_lifecycle::{CreateVmRequest, VmLifecycle};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn token_hash() -> String {
    use sha2::{Digest, Sha256};
    std::env::var("GB_HOST_AUTH_TOKEN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(|token| {
            Sha256::digest(token.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        })
        .unwrap_or_default()
}

fn required_str<'a>(payload: &'a Value, key: &str) -> Result<&'a str, String> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("vibe-host command missing {key}"))
}

fn parse_uuid(payload: &Value, key: &str) -> Result<Uuid, String> {
    Uuid::parse_str(required_str(payload, key)?)
        .map_err(|error| format!("vibe-host invalid {key}: {error}"))
}

fn placement_generation(payload: &Value) -> Option<u64> {
    payload
        .get("placement_generation")
        .or_else(|| payload.get("generation"))
        .and_then(Value::as_u64)
}

fn authorize_placement(pool: &DbPool, payload: &Value) -> Result<String, String> {
    let workload_key = payload
        .get("workload_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "vibe-host command missing workload_key".to_string())?;
    let host_id = required_str(payload, "host_id")?;
    let generation = placement_generation(payload)
        .ok_or_else(|| "vibe-host command missing placement_generation".to_string())?;
    let store = PgPlacementStore::new(pool.clone());
    store.authorize_authenticated_command(
        workload_key,
        host_id,
        generation,
        &token_hash(),
        now_ms(),
    )?;
    Ok(workload_key.to_string())
}

fn operation(payload: &Value) -> Result<&str, String> {
    payload
        .get("operation")
        .or_else(|| payload.get("action"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "vibe-host command missing operation".to_string())
}

fn require_shared_storage_for_failover() -> Result<(), String> {
    let configured = std::env::var("GB_VIBE_SHARED_STORAGE_POOL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if configured.is_some() {
        Ok(())
    } else {
        Err("durable shared storage pool is required for VM move/failover".to_string())
    }
}

fn project_context(pool: &DbPool, payload: &Value) -> Result<(Uuid, Uuid, String), String> {
    let project_id = parse_uuid(payload, "project_id")?;
    let explicit_branch = payload
        .get("branch_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| Uuid::parse_str(value).map_err(|error| format!("invalid branch_id: {error}")))
        .transpose()?;
    let explicit_name = payload
        .get("project_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if let (Some(branch_id), Some(name)) = (explicit_branch, explicit_name) {
        return Ok((project_id, branch_id, name));
    }
    let registry = ProjectRegistry::new(pool.clone());
    let project = registry
        .get(project_id)?
        .ok_or_else(|| format!("project {project_id} not found for vibe-host command"))?;
    Ok((project_id, project.branch_id, project.name))
}

fn lifecycle_for(pool: &DbPool, payload: &Value) -> VmLifecycle {
    let lifecycle = VmLifecycle::new(pool.clone());
    match payload
        .get("storage_reference")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(reference) => lifecycle.with_storage_reference(reference),
        None => lifecycle,
    }
}

fn ensure_vm(pool: &DbPool, payload: &Value) -> Result<String, String> {
    let (project_id, branch_id, name) = project_context(pool, payload)?;
    let env = payload
        .get("env")
        .or_else(|| payload.get("environment"))
        .and_then(Value::as_str)
        .unwrap_or("development");
    let tier = payload
        .get("tier")
        .and_then(Value::as_str)
        .unwrap_or("small");
    let runner_enabled = payload
        .get("runner_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let lifecycle = lifecycle_for(pool, payload);
    let vm = lifecycle.create_project_vm(
        project_id,
        branch_id,
        &name,
        &CreateVmRequest {
            env: env.to_string(),
            tier: tier.to_string(),
            runner_enabled,
        },
    )?;
    Ok(format!(
        "incus://{}/{}/{}",
        vm.container_name, vm.id, vm.status
    ))
}

fn resolve_vm_id(lifecycle: &VmLifecycle, payload: &Value) -> Result<Uuid, String> {
    if payload
        .get("vm_id")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
    {
        return parse_uuid(payload, "vm_id");
    }
    let project_id = parse_uuid(payload, "project_id")?;
    let env = payload
        .get("env")
        .or_else(|| payload.get("environment"))
        .and_then(Value::as_str)
        .unwrap_or("development");
    lifecycle
        .list(project_id)?
        .into_iter()
        .find(|vm| vm.env == env)
        .map(|vm| vm.id)
        .ok_or_else(|| format!("no VM found for project {project_id} env {env}"))
}

/// Execute one host command payload. Returns a stable result reference that
/// is persisted in `scale_job_results` by the worker/control plane.
pub fn execute_host_command(pool: &DbPool, payload: &Value) -> Result<String, String> {
    let _workload = authorize_placement(pool, payload)?;
    let operation = operation(payload)?;
    let lifecycle = lifecycle_for(pool, payload);
    match operation {
        "create" | "ensure" | "provision" | "start" | "recover" | "move" => {
            if matches!(operation, "recover" | "move") {
                require_shared_storage_for_failover()?;
            }
            ensure_vm(pool, payload)
        }
        "stop" => {
            let vm_id = resolve_vm_id(&lifecycle, payload)?;
            let vm = lifecycle.stop(vm_id)?;
            Ok(format!("incus://{}/{}/stopped", vm.container_name, vm.id))
        }
        "delete" | "destroy" => {
            let vm_id = resolve_vm_id(&lifecycle, payload)?;
            lifecycle.delete(vm_id)?;
            Ok(format!("incus://deleted/{}", vm_id))
        }
        "sync" | "status" | "observe" => {
            let vm_id = resolve_vm_id(&lifecycle, payload)?;
            let vm = lifecycle.sync_status(vm_id)?;
            Ok(format!(
                "incus://{}/{}/{}",
                vm.container_name, vm.id, vm.status
            ))
        }
        "list" => {
            let project_id = parse_uuid(payload, "project_id")?;
            let vms = lifecycle.list(project_id)?;
            Ok(format!("incus://project/{}/{}", project_id, vms.len()))
        }
        other => Err(format!("unsupported vibe-host operation '{other}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn host_commands_require_operation_and_identity() {
        assert!(operation(&json!({})).is_err());
        assert!(operation(&json!({"operation": "stop"})).is_ok());
        assert!(required_str(&json!({}), "host_id").is_err());
        assert_eq!(placement_generation(&json!({"generation": 7})), Some(7));
    }
}
