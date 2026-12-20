//! In-memory cell directory and tenant routing reference adapter (#4617).
//!
//! The directory is intentionally the only global metadata surface: it maps a
//! tenant to one cell and records cell drain/migration state. Every data-plane
//! operation after routing uses the selected cell's own authority.

use std::collections::HashMap;
use std::sync::Mutex;

use botcontracts::cell::{
    cell_redis_key, resolve_cell_route, CellRecord, CellRevocationEpoch, CellRouteDecision,
    CellRouteRequest, CellState, TenantAssignmentState, TenantCellAssignment,
};

use crate::lock;

#[derive(Default)]
struct DirectoryState {
    cells: HashMap<String, CellRecord>,
    assignments: HashMap<String, TenantCellAssignment>,
    revocation_epochs: HashMap<String, CellRevocationEpoch>,
}

pub struct CellDirectory {
    heartbeat_ttl_ms: i64,
    cache_ttl_ms: i64,
    state: Mutex<DirectoryState>,
}

impl CellDirectory {
    #[must_use]
    pub fn new(heartbeat_ttl_ms: i64, cache_ttl_ms: i64) -> Self {
        Self {
            heartbeat_ttl_ms: heartbeat_ttl_ms.max(1),
            cache_ttl_ms: cache_ttl_ms.max(1),
            state: Mutex::new(DirectoryState::default()),
        }
    }

    pub fn register_cell(&self, cell: CellRecord) -> Result<(), String> {
        cell.validate()?;
        let mut state = lock(&self.state);
        if state.cells.contains_key(&cell.cell_id) {
            return Err("conflict: cell already registered".to_string());
        }
        state.cells.insert(cell.cell_id.clone(), cell);
        Ok(())
    }

    pub fn heartbeat_cell(&self, cell_id: &str, now_ms: i64) -> Result<(), String> {
        let mut state = lock(&self.state);
        let cell = state
            .cells
            .get_mut(cell_id)
            .ok_or_else(|| "unknown cell".to_string())?;
        if cell.state == CellState::Retired {
            return Err("retired cell cannot heartbeat".to_string());
        }
        cell.last_heartbeat_ms = now_ms;
        Ok(())
    }

    pub fn set_cell_state(&self, cell_id: &str, state_value: CellState) -> Result<(), String> {
        let mut state = lock(&self.state);
        let cell = state
            .cells
            .get_mut(cell_id)
            .ok_or_else(|| "unknown cell".to_string())?;
        cell.state = state_value;
        Ok(())
    }

    pub fn set_drain(&self, cell_id: &str, drain: bool) -> Result<(), String> {
        let mut state = lock(&self.state);
        let cell = state
            .cells
            .get_mut(cell_id)
            .ok_or_else(|| "unknown cell".to_string())?;
        cell.drain = drain;
        Ok(())
    }

    pub fn cell(&self, cell_id: &str) -> Option<CellRecord> {
        lock(&self.state).cells.get(cell_id).cloned()
    }

    #[must_use]
    pub fn cells(&self) -> Vec<CellRecord> {
        let mut cells: Vec<CellRecord> = lock(&self.state).cells.values().cloned().collect();
        cells.sort_by(|left, right| left.cell_id.cmp(&right.cell_id));
        cells
    }

    pub fn assign_tenant(
        &self,
        mut assignment: TenantCellAssignment,
        expected_generation: Option<u64>,
    ) -> Result<TenantCellAssignment, String> {
        assignment.validate()?;
        let mut state = lock(&self.state);
        if let Some(existing) = state.assignments.get(&assignment.tenant_id) {
            if let Some(expected) = expected_generation {
                if existing.generation != expected {
                    return Err("conflict: stale tenant assignment generation".to_string());
                }
            }
            if assignment.generation <= existing.generation {
                assignment.generation = existing.generation.saturating_add(1);
            }
        }
        let cell = state
            .cells
            .get(&assignment.cell_id)
            .ok_or_else(|| "unknown target cell".to_string())?;
        if !cell.effective_state(assignment.updated_at_ms, self.heartbeat_ttl_ms).accepts_new_tenants() {
            return Err("target cell is not active for new tenants".to_string());
        }
        if assignment.region_id != cell.region_id {
            return Err("assignment region does not match cell region".to_string());
        }
        state
            .assignments
            .insert(assignment.tenant_id.clone(), assignment.clone());
        Ok(assignment)
    }

    pub fn assignment(&self, tenant_id: &str) -> Option<TenantCellAssignment> {
        lock(&self.state).assignments.get(tenant_id).cloned()
    }

    pub fn begin_migration(
        &self,
        tenant_id: &str,
        target_cell_id: &str,
        expected_generation: u64,
        now_ms: i64,
    ) -> Result<TenantCellAssignment, String> {
        let mut state = lock(&self.state);
        let existing = state
            .assignments
            .get(tenant_id)
            .cloned()
            .ok_or_else(|| "unknown tenant assignment".to_string())?;
        if existing.generation != expected_generation {
            return Err("conflict: stale tenant assignment generation".to_string());
        }
        if existing.cell_id == target_cell_id {
            return Err("tenant is already assigned to target cell".to_string());
        }
        let target = state
            .cells
            .get(target_cell_id)
            .cloned()
            .ok_or_else(|| "unknown target cell".to_string())?;
        if !target.effective_state(now_ms, self.heartbeat_ttl_ms).accepts_new_tenants() {
            return Err("target cell is not active for migration".to_string());
        }
        let updated = TenantCellAssignment {
            tenant_id: existing.tenant_id.clone(),
            cell_id: target_cell_id.to_string(),
            region_id: target.region_id,
            generation: existing.generation.saturating_add(1),
            state: TenantAssignmentState::Migrating,
            source_cell_id: Some(existing.cell_id),
            assigned_at_ms: existing.assigned_at_ms,
            updated_at_ms: now_ms,
        };
        updated.validate()?;
        state.assignments.insert(tenant_id.to_string(), updated.clone());
        Ok(updated)
    }

    pub fn finish_migration(
        &self,
        tenant_id: &str,
        expected_generation: u64,
        now_ms: i64,
    ) -> Result<TenantCellAssignment, String> {
        let mut state = lock(&self.state);
        let assignment = state
            .assignments
            .get_mut(tenant_id)
            .ok_or_else(|| "unknown tenant assignment".to_string())?;
        if assignment.generation != expected_generation {
            return Err("conflict: stale tenant assignment generation".to_string());
        }
        if assignment.state != TenantAssignmentState::Migrating {
            return Err("tenant is not migrating".to_string());
        }
        assignment.state = TenantAssignmentState::Active;
        assignment.source_cell_id = None;
        assignment.updated_at_ms = now_ms;
        Ok(assignment.clone())
    }

    pub fn rollback_migration(
        &self,
        tenant_id: &str,
        expected_generation: u64,
        now_ms: i64,
    ) -> Result<TenantCellAssignment, String> {
        let mut state = lock(&self.state);
        let (source, source_region) = {
            let assignment = state
                .assignments
                .get(tenant_id)
                .ok_or_else(|| "unknown tenant assignment".to_string())?;
            if assignment.generation != expected_generation
                || assignment.state != TenantAssignmentState::Migrating
            {
                return Err("conflict: stale or non-migrating tenant assignment".to_string());
            }
            let source = assignment
                .source_cell_id
                .clone()
                .ok_or_else(|| "migration has no source cell".to_string())?;
            let source_cell = state
                .cells
                .get(&source)
                .ok_or_else(|| "source cell is not registered".to_string())?;
            (source, source_cell.region_id.clone())
        };
        let assignment = state
            .assignments
            .get_mut(tenant_id)
            .ok_or_else(|| "unknown tenant assignment".to_string())?;
        assignment.cell_id = source;
        assignment.region_id = source_region;
        assignment.generation = assignment.generation.saturating_add(1);
        assignment.state = TenantAssignmentState::Active;
        assignment.source_cell_id = None;
        assignment.updated_at_ms = now_ms;
        Ok(assignment.clone())
    }

    pub fn route(
        &self,
        request: &CellRouteRequest,
        now_ms: i64,
    ) -> Result<CellRouteDecision, String> {
        let state = lock(&self.state);
        let assignments: Vec<TenantCellAssignment> =
            state.assignments.values().cloned().collect();
        let cells: Vec<CellRecord> = state.cells.values().cloned().collect();
        resolve_cell_route(
            request,
            &assignments,
            &cells,
            now_ms,
            self.heartbeat_ttl_ms,
            self.cache_ttl_ms,
        )
    }

    pub fn revocation_epoch(&self, cell_id: &str) -> u64 {
        lock(&self.state)
            .revocation_epochs
            .get(cell_id)
            .map(|epoch| epoch.epoch)
            .unwrap_or(0)
    }

    pub fn bump_revocation_epoch(&self, cell_id: &str, now_ms: i64) -> Result<u64, String> {
        let mut state = lock(&self.state);
        if !state.cells.contains_key(cell_id) {
            return Err("unknown cell".to_string());
        }
        let next = state
            .revocation_epochs
            .get(cell_id)
            .map(|epoch| epoch.epoch.saturating_add(1))
            .unwrap_or(1);
        state.revocation_epochs.insert(
            cell_id.to_string(),
            CellRevocationEpoch {
                cell_id: cell_id.to_string(),
                epoch: next,
                updated_at_ms: now_ms,
            },
        );
        Ok(next)
    }

    pub fn cell_redis_key(
        &self,
        cell_id: &str,
        tenant_id: &str,
        surface: &str,
        key: &str,
    ) -> Result<String, String> {
        let state = lock(&self.state);
        let cell = state
            .cells
            .get(cell_id)
            .ok_or_else(|| "unknown cell".to_string())?;
        cell_redis_key(&cell.authority.redis_namespace, tenant_id, surface, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcontracts::cell::{CellAuthority, DEFAULT_CELL_ID};

    fn cell(id: &str, region: &str) -> CellRecord {
        CellRecord {
            cell_id: id.to_string(),
            region_id: region.to_string(),
            name: id.to_string(),
            state: CellState::Active,
            endpoint: format!("{id}.cell.example"),
            software_version: "7.1.3".to_string(),
            authority: CellAuthority {
                postgres_authority: format!("pg-{id}"),
                redis_namespace: id.to_string(),
                object_storage_prefix: format!("cells/{id}/"),
                event_partition_count: 32,
                placement_shard_count: 16,
                connection_nodes: 2,
                max_connections_per_node: 100_000,
                max_concurrent_operations_per_node: 20_000,
                max_vms_per_host: 256,
                reserved_headroom_percent: 20,
            },
            drain: false,
            last_heartbeat_ms: 1_000,
            created_at_ms: 500,
        }
    }

    fn assignment(tenant: &str, cell_id: &str, region: &str) -> TenantCellAssignment {
        TenantCellAssignment {
            tenant_id: tenant.to_string(),
            cell_id: cell_id.to_string(),
            region_id: region.to_string(),
            generation: 1,
            state: TenantAssignmentState::Active,
            source_cell_id: None,
            assigned_at_ms: 1_000,
            updated_at_ms: 1_000,
        }
    }

    #[test]
    fn directory_routes_tenants_to_cells_and_supports_migration_rollback() {
        let directory = CellDirectory::new(5_000, 30_000);
        directory
            .register_cell(cell("cell-a", "us-east"))
            .unwrap_or_else(|error| panic!("{error}"));
        directory
            .register_cell(cell("cell-b", "us-east"))
            .unwrap_or_else(|error| panic!("{error}"));
        let assigned = directory
            .assign_tenant(assignment("tenant-1", "cell-a", "us-east"), None)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(assigned.region_id, "us-east");
        let route = directory
            .route(
                &CellRouteRequest {
                    tenant_id: "tenant-1".to_string(),
                    workspace_id: Some("ws-1".to_string()),
                    project_id: None,
                },
                1_100,
            )
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(route.cell_id, "cell-a");
        assert!(directory
            .cell_redis_key("cell-a", "tenant-1", "rl", "chat")
            .unwrap_or_default()
            .contains("gb:cell:cell-a:t:tenant-1:rl:chat"));

        let migrating = directory
            .begin_migration("tenant-1", "cell-b", 1, 1_200)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(migrating.state, TenantAssignmentState::Migrating);
        assert_eq!(migrating.source_cell_id.as_deref(), Some("cell-a"));
        let rolled_back = directory
            .rollback_migration("tenant-1", migrating.generation, 1_300)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(rolled_back.cell_id, "cell-a");
        assert_eq!(rolled_back.state, TenantAssignmentState::Active);
        assert_eq!(rolled_back.generation, 3);

        assert!(directory.set_drain("cell-a", true).is_ok());
        assert!(directory
            .route(
                &CellRouteRequest {
                    tenant_id: "tenant-1".to_string(),
                    workspace_id: None,
                    project_id: None,
                },
                1_400,
            )
            .is_err());
        assert_eq!(DEFAULT_CELL_ID, "local");
    }

    #[test]
    fn revocation_epochs_are_cell_local() {
        let directory = CellDirectory::new(5_000, 30_000);
        directory
            .register_cell(cell("cell-a", "us-east"))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(directory.revocation_epoch("cell-a"), 0);
        assert_eq!(
            directory
                .bump_revocation_epoch("cell-a", 100)
                .unwrap_or_else(|error| panic!("{error}")),
            1
        );
        assert_eq!(
            directory
                .bump_revocation_epoch("cell-a", 200)
                .unwrap_or_else(|error| panic!("{error}")),
            2
        );
        assert_eq!(directory.revocation_epoch("missing"), 0);
    }
}
