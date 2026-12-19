//! PostgreSQL cell directory and tenant routing adapter (#4617).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Text};

use botcontracts::cell::{
    cell_redis_key, resolve_cell_route, CellAuthority, CellRecord, CellRevocationEpoch,
    CellRouteDecision, CellRouteRequest, CellState, TenantAssignmentState, TenantCellAssignment,
};

use crate::{begin, commit, pool_get, rollback, PgPool};

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CellRow {
    #[diesel(sql_type = Text)]
    cell_id: String,
    #[diesel(sql_type = Text)]
    region_id: String,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Text)]
    endpoint: String,
    #[diesel(sql_type = Text)]
    software_version: String,
    #[diesel(sql_type = Text)]
    postgres_authority: String,
    #[diesel(sql_type = Text)]
    redis_namespace: String,
    #[diesel(sql_type = Text)]
    object_storage_prefix: String,
    #[diesel(sql_type = Integer)]
    event_partition_count: i32,
    #[diesel(sql_type = Integer)]
    placement_shard_count: i32,
    #[diesel(sql_type = Integer)]
    connection_nodes: i32,
    #[diesel(sql_type = BigInt)]
    max_connections_per_node: i64,
    #[diesel(sql_type = BigInt)]
    max_concurrent_operations_per_node: i64,
    #[diesel(sql_type = Integer)]
    max_vms_per_host: i32,
    #[diesel(sql_type = Integer)]
    reserved_headroom_percent: i32,
    #[diesel(sql_type = Bool)]
    drain: bool,
    #[diesel(sql_type = BigInt)]
    last_heartbeat_ms: i64,
    #[diesel(sql_type = BigInt)]
    created_at_ms: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct AssignmentRow {
    #[diesel(sql_type = Text)]
    tenant_id: String,
    #[diesel(sql_type = Text)]
    cell_id: String,
    #[diesel(sql_type = Text)]
    region_id: String,
    #[diesel(sql_type = BigInt)]
    generation: i64,
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Nullable<Text>)]
    source_cell_id: Option<String>,
    #[diesel(sql_type = BigInt)]
    assigned_at_ms: i64,
    #[diesel(sql_type = BigInt)]
    updated_at_ms: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct EpochRow {
    #[diesel(sql_type = BigInt)]
    epoch: i64,
    #[diesel(sql_type = BigInt)]
    updated_at_ms: i64,
}

fn parse_cell_state(value: &str) -> CellState {
    match value {
        "enrolling" => CellState::Enrolling,
        "draining" => CellState::Draining,
        "maintenance" => CellState::Maintenance,
        "read_only" => CellState::ReadOnly,
        "retired" => CellState::Retired,
        _ => CellState::Active,
    }
}

fn cell_state_text(state: CellState) -> &'static str {
    match state {
        CellState::Enrolling => "enrolling",
        CellState::Active => "active",
        CellState::Draining => "draining",
        CellState::Maintenance => "maintenance",
        CellState::ReadOnly => "read_only",
        CellState::Retired => "retired",
    }
}

fn parse_assignment_state(value: &str) -> TenantAssignmentState {
    match value {
        "migrating" => TenantAssignmentState::Migrating,
        "draining" => TenantAssignmentState::Draining,
        "rolled_back" => TenantAssignmentState::RolledBack,
        _ => TenantAssignmentState::Active,
    }
}

fn assignment_state_text(state: TenantAssignmentState) -> &'static str {
    match state {
        TenantAssignmentState::Active => "active",
        TenantAssignmentState::Migrating => "migrating",
        TenantAssignmentState::Draining => "draining",
        TenantAssignmentState::RolledBack => "rolled_back",
    }
}

impl CellRow {
    fn into_cell(self) -> CellRecord {
        CellRecord {
            cell_id: self.cell_id,
            region_id: self.region_id,
            name: self.name,
            state: parse_cell_state(&self.state),
            endpoint: self.endpoint,
            software_version: self.software_version,
            authority: CellAuthority {
                postgres_authority: self.postgres_authority,
                redis_namespace: self.redis_namespace,
                object_storage_prefix: self.object_storage_prefix,
                event_partition_count: u32::try_from(self.event_partition_count).unwrap_or(1),
                placement_shard_count: u32::try_from(self.placement_shard_count).unwrap_or(1),
                connection_nodes: u32::try_from(self.connection_nodes).unwrap_or(1),
                max_connections_per_node: u64::try_from(self.max_connections_per_node).unwrap_or(0),
                max_concurrent_operations_per_node: u64::try_from(
                    self.max_concurrent_operations_per_node,
                )
                .unwrap_or(0),
                max_vms_per_host: u32::try_from(self.max_vms_per_host).unwrap_or(1),
                reserved_headroom_percent: u8::try_from(self.reserved_headroom_percent)
                    .unwrap_or(20)
                    .min(100),
            },
            drain: self.drain,
            last_heartbeat_ms: self.last_heartbeat_ms,
            created_at_ms: self.created_at_ms,
        }
    }
}

impl AssignmentRow {
    fn into_assignment(self) -> TenantCellAssignment {
        TenantCellAssignment {
            tenant_id: self.tenant_id,
            cell_id: self.cell_id,
            region_id: self.region_id,
            generation: u64::try_from(self.generation).unwrap_or(1),
            state: parse_assignment_state(&self.state),
            source_cell_id: self.source_cell_id,
            assigned_at_ms: self.assigned_at_ms,
            updated_at_ms: self.updated_at_ms,
        }
    }
}

const CELL_COLUMNS: &str = "cell_id, region_id, name, state, endpoint, software_version, \
    postgres_authority, redis_namespace, object_storage_prefix, event_partition_count, \
    placement_shard_count, connection_nodes, max_connections_per_node, \
    max_concurrent_operations_per_node, max_vms_per_host, reserved_headroom_percent, drain, \
    last_heartbeat_ms, created_at_ms";

const ASSIGNMENT_COLUMNS: &str = "tenant_id, cell_id, region_id, generation, state, \
    source_cell_id, assigned_at_ms, updated_at_ms";

#[derive(Clone)]
pub struct PgCellDirectory {
    pool: PgPool,
    heartbeat_ttl_ms: i64,
    cache_ttl_ms: i64,
}

impl PgCellDirectory {
    #[must_use]
    pub fn new(pool: PgPool, heartbeat_ttl_ms: i64, cache_ttl_ms: i64) -> Self {
        Self {
            pool,
            heartbeat_ttl_ms: heartbeat_ttl_ms.max(1),
            cache_ttl_ms: cache_ttl_ms.max(1),
        }
    }

    pub fn upsert_cell(&self, cell: &CellRecord) -> Result<CellRecord, String> {
        cell.validate()?;
        let mut conn = pool_get(&self.pool)?;
        let authority = &cell.authority;
        diesel::sql_query(
            "INSERT INTO scale_cells \
             (cell_id, region_id, name, state, endpoint, software_version, postgres_authority, \
              redis_namespace, object_storage_prefix, event_partition_count, placement_shard_count, \
              connection_nodes, max_connections_per_node, max_concurrent_operations_per_node, \
              max_vms_per_host, reserved_headroom_percent, drain, last_heartbeat_ms, created_at_ms) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19) \
             ON CONFLICT (cell_id) DO UPDATE SET \
               region_id = EXCLUDED.region_id, name = EXCLUDED.name, state = EXCLUDED.state, \
               endpoint = EXCLUDED.endpoint, software_version = EXCLUDED.software_version, \
               postgres_authority = EXCLUDED.postgres_authority, \
               redis_namespace = EXCLUDED.redis_namespace, \
               object_storage_prefix = EXCLUDED.object_storage_prefix, \
               event_partition_count = EXCLUDED.event_partition_count, \
               placement_shard_count = EXCLUDED.placement_shard_count, \
               connection_nodes = EXCLUDED.connection_nodes, \
               max_connections_per_node = EXCLUDED.max_connections_per_node, \
               max_concurrent_operations_per_node = EXCLUDED.max_concurrent_operations_per_node, \
               max_vms_per_host = EXCLUDED.max_vms_per_host, \
               reserved_headroom_percent = EXCLUDED.reserved_headroom_percent, \
               drain = EXCLUDED.drain, last_heartbeat_ms = EXCLUDED.last_heartbeat_ms",
        )
        .bind::<Text, _>(&cell.cell_id)
        .bind::<Text, _>(&cell.region_id)
        .bind::<Text, _>(&cell.name)
        .bind::<Text, _>(cell_state_text(cell.state))
        .bind::<Text, _>(&cell.endpoint)
        .bind::<Text, _>(&cell.software_version)
        .bind::<Text, _>(&authority.postgres_authority)
        .bind::<Text, _>(&authority.redis_namespace)
        .bind::<Text, _>(&authority.object_storage_prefix)
        .bind::<Integer, _>(i32::try_from(authority.event_partition_count).unwrap_or(1))
        .bind::<Integer, _>(i32::try_from(authority.placement_shard_count).unwrap_or(1))
        .bind::<Integer, _>(i32::try_from(authority.connection_nodes).unwrap_or(1))
        .bind::<BigInt, _>(i64::try_from(authority.max_connections_per_node).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(
            i64::try_from(authority.max_concurrent_operations_per_node).unwrap_or(i64::MAX),
        )
        .bind::<Integer, _>(i32::try_from(authority.max_vms_per_host).unwrap_or(1))
        .bind::<Integer, _>(i32::from(authority.reserved_headroom_percent))
        .bind::<Bool, _>(cell.drain)
        .bind::<BigInt, _>(cell.last_heartbeat_ms)
        .bind::<BigInt, _>(cell.created_at_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale cell upsert failed: {error}"))?;
        drop(conn);
        self.cell(&cell.cell_id)?
            .ok_or_else(|| "cell disappeared after upsert".to_string())
    }

    pub fn cell(&self, cell_id: &str) -> Result<Option<CellRecord>, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(format!(
            "SELECT {CELL_COLUMNS} FROM scale_cells WHERE cell_id = $1"
        ))
        .bind::<Text, _>(cell_id)
        .get_result::<CellRow>(&mut conn);
        match row {
            Ok(row) => Ok(Some(row.into_cell())),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(error) => Err(format!("scale cell lookup failed: {error}")),
        }
    }

    pub fn cells(&self) -> Result<Vec<CellRecord>, String> {
        let mut conn = pool_get(&self.pool)?;
        let rows = diesel::sql_query(format!(
            "SELECT {CELL_COLUMNS} FROM scale_cells ORDER BY region_id, cell_id"
        ))
        .load::<CellRow>(&mut conn)
        .map_err(|error| format!("scale cell list failed: {error}"))?;
        Ok(rows.into_iter().map(CellRow::into_cell).collect())
    }

    pub fn heartbeat(&self, cell_id: &str, now_ms: i64) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_cells SET last_heartbeat_ms = $2 \
             WHERE cell_id = $1 AND state <> 'retired'",
        )
        .bind::<Text, _>(cell_id)
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale cell heartbeat failed: {error}"))?;
        if updated == 1 {
            Ok(())
        } else {
            Err("unknown or retired cell".to_string())
        }
    }

    pub fn set_drain(&self, cell_id: &str, drain: bool) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_cells SET drain = $2 WHERE cell_id = $1",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Bool, _>(drain)
        .execute(&mut conn)
        .map_err(|error| format!("scale cell drain update failed: {error}"))?;
        if updated == 1 {
            Ok(())
        } else {
            Err("unknown cell".to_string())
        }
    }

    pub fn assignment(&self, tenant_id: &str) -> Result<Option<TenantCellAssignment>, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(format!(
            "SELECT {ASSIGNMENT_COLUMNS} FROM scale_cell_tenant_assignments WHERE tenant_id = $1"
        ))
        .bind::<Text, _>(tenant_id)
        .get_result::<AssignmentRow>(&mut conn);
        match row {
            Ok(row) => Ok(Some(row.into_assignment())),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(error) => Err(format!("scale tenant assignment lookup failed: {error}")),
        }
    }

    pub fn assign_tenant(
        &self,
        mut assignment: TenantCellAssignment,
        expected_generation: Option<u64>,
    ) -> Result<TenantCellAssignment, String> {
        assignment.validate()?;
        let cell = self
            .cell(&assignment.cell_id)?
            .ok_or_else(|| "unknown target cell".to_string())?;
        if assignment.region_id != cell.region_id {
            return Err("assignment region does not match cell region".to_string());
        }
        if !cell
            .effective_state(assignment.updated_at_ms, self.heartbeat_ttl_ms)
            .accepts_new_tenants()
        {
            return Err("target cell is not active for new tenants".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let existing = diesel::sql_query(format!(
            "SELECT {ASSIGNMENT_COLUMNS} FROM scale_cell_tenant_assignments \
             WHERE tenant_id = $1 FOR UPDATE"
        ))
        .bind::<Text, _>(&assignment.tenant_id)
        .get_result::<AssignmentRow>(&mut conn);
        match existing {
            Ok(row) => {
                let existing = row.into_assignment();
                if let Some(expected) = expected_generation {
                    if existing.generation != expected {
                        rollback(&mut conn);
                        return Err("conflict: stale tenant assignment generation".to_string());
                    }
                }
                if assignment.generation <= existing.generation {
                    assignment.generation = existing.generation.saturating_add(1);
                }
            }
            Err(diesel::result::Error::NotFound) => {}
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("scale tenant assignment lookup failed: {error}"));
            }
        }
        diesel::sql_query(
            "INSERT INTO scale_cell_tenant_assignments \
             (tenant_id, cell_id, region_id, generation, state, source_cell_id, \
              assigned_at_ms, updated_at_ms) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (tenant_id) DO UPDATE SET \
               cell_id = EXCLUDED.cell_id, region_id = EXCLUDED.region_id, \
               generation = EXCLUDED.generation, state = EXCLUDED.state, \
               source_cell_id = EXCLUDED.source_cell_id, \
               assigned_at_ms = EXCLUDED.assigned_at_ms, updated_at_ms = EXCLUDED.updated_at_ms",
        )
        .bind::<Text, _>(&assignment.tenant_id)
        .bind::<Text, _>(&assignment.cell_id)
        .bind::<Text, _>(&assignment.region_id)
        .bind::<BigInt, _>(i64::try_from(assignment.generation).unwrap_or(i64::MAX))
        .bind::<Text, _>(assignment_state_text(assignment.state))
        .bind::<Nullable<Text>, _>(assignment.source_cell_id.clone())
        .bind::<BigInt, _>(assignment.assigned_at_ms)
        .bind::<BigInt, _>(assignment.updated_at_ms)
        .execute(&mut conn)
        .map_err(|error| {
            rollback(&mut conn);
            format!("scale tenant assignment failed: {error}")
        })?;
        commit(&mut conn)?;
        Ok(assignment)
    }

    pub fn begin_migration(
        &self,
        tenant_id: &str,
        target_cell_id: &str,
        expected_generation: u64,
        now_ms: i64,
    ) -> Result<TenantCellAssignment, String> {
        let target = self
            .cell(target_cell_id)?
            .ok_or_else(|| "unknown target cell".to_string())?;
        if !target
            .effective_state(now_ms, self.heartbeat_ttl_ms)
            .accepts_new_tenants()
        {
            return Err("target cell is not active for migration".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let existing = diesel::sql_query(format!(
            "SELECT {ASSIGNMENT_COLUMNS} FROM scale_cell_tenant_assignments              WHERE tenant_id = $1 FOR UPDATE"
        ))
        .bind::<Text, _>(tenant_id)
        .get_result::<AssignmentRow>(&mut conn);
        let existing = match existing {
            Ok(row) => row.into_assignment(),
            Err(diesel::result::Error::NotFound) => {
                rollback(&mut conn);
                return Err("unknown tenant assignment".to_string());
            }
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("scale tenant migration lookup failed: {error}"));
            }
        };
        if existing.generation != expected_generation {
            rollback(&mut conn);
            return Err("conflict: stale tenant assignment generation".to_string());
        }
        if existing.cell_id == target_cell_id {
            rollback(&mut conn);
            return Err("tenant is already assigned to target cell".to_string());
        }
        let next_generation = existing.generation.saturating_add(1);
        let updated = diesel::sql_query(
            "UPDATE scale_cell_tenant_assignments              SET cell_id = $2, region_id = $3, generation = $4, state = 'migrating', \
                 source_cell_id = $5, updated_at_ms = $6              WHERE tenant_id = $1 AND generation = $7              RETURNING tenant_id, cell_id, region_id, generation, state, source_cell_id, \
                       assigned_at_ms, updated_at_ms",
        )
        .bind::<Text, _>(tenant_id)
        .bind::<Text, _>(target_cell_id)
        .bind::<Text, _>(&target.region_id)
        .bind::<BigInt, _>(i64::try_from(next_generation).unwrap_or(i64::MAX))
        .bind::<Nullable<Text>, _>(Some(existing.cell_id.clone()))
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(i64::try_from(expected_generation).unwrap_or(i64::MAX))
        .get_result::<AssignmentRow>(&mut conn);
        match updated {
            Ok(row) => {
                commit(&mut conn)?;
                Ok(row.into_assignment())
            }
            Err(error) => {
                rollback(&mut conn);
                Err(format!("scale tenant migration begin failed: {error}"))
            }
        }
    }

    pub fn finish_migration(
        &self,
        tenant_id: &str,
        expected_generation: u64,
        now_ms: i64,
    ) -> Result<TenantCellAssignment, String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_cell_tenant_assignments              SET state = 'active', source_cell_id = NULL, updated_at_ms = $3              WHERE tenant_id = $1 AND generation = $2 AND state = 'migrating'              RETURNING tenant_id, cell_id, region_id, generation, state, source_cell_id, \
                       assigned_at_ms, updated_at_ms",
        )
        .bind::<Text, _>(tenant_id)
        .bind::<BigInt, _>(i64::try_from(expected_generation).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(now_ms)
        .get_result::<AssignmentRow>(&mut conn);
        match updated {
            Ok(row) => Ok(row.into_assignment()),
            Err(diesel::result::Error::NotFound) => {
                Err("conflict: stale or non-migrating tenant assignment".to_string())
            }
            Err(error) => Err(format!("scale tenant migration finish failed: {error}")),
        }
    }

    pub fn rollback_migration(
        &self,
        tenant_id: &str,
        expected_generation: u64,
        now_ms: i64,
    ) -> Result<TenantCellAssignment, String> {
        let existing = self
            .assignment(tenant_id)?
            .ok_or_else(|| "unknown tenant assignment".to_string())?;
        if existing.generation != expected_generation
            || existing.state != TenantAssignmentState::Migrating
        {
            return Err("conflict: stale or non-migrating tenant assignment".to_string());
        }
        let source = existing
            .source_cell_id
            .clone()
            .ok_or_else(|| "migration has no source cell".to_string())?;
        let source_cell = self
            .cell(&source)?
            .ok_or_else(|| "source cell is not registered".to_string())?;
        let next_generation = existing.generation.saturating_add(1);
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let updated = diesel::sql_query(
            "UPDATE scale_cell_tenant_assignments \
             SET cell_id = $2, region_id = $3, generation = $4, state = 'active', \
                 source_cell_id = NULL, updated_at_ms = $5 \
             WHERE tenant_id = $1 AND generation = $6 AND state = 'migrating' \
             RETURNING tenant_id, cell_id, region_id, generation, state, source_cell_id, \
                       assigned_at_ms, updated_at_ms",
        )
        .bind::<Text, _>(tenant_id)
        .bind::<Text, _>(&source)
        .bind::<Text, _>(&source_cell.region_id)
        .bind::<BigInt, _>(i64::try_from(next_generation).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(i64::try_from(expected_generation).unwrap_or(i64::MAX))
        .get_result::<AssignmentRow>(&mut conn);
        match updated {
            Ok(row) => {
                commit(&mut conn)?;
                Ok(row.into_assignment())
            }
            Err(diesel::result::Error::NotFound) => {
                rollback(&mut conn);
                Err("conflict: stale or non-migrating tenant assignment".to_string())
            }
            Err(error) => {
                rollback(&mut conn);
                Err(format!("scale tenant migration rollback failed: {error}"))
            }
        }
    }

    pub fn route(
        &self,
        request: &CellRouteRequest,
        now_ms: i64,
    ) -> Result<CellRouteDecision, String> {
        let assignment = self
            .assignment(&request.tenant_id)?
            .ok_or_else(|| "tenant has no cell assignment".to_string())?;
        let cell = self
            .cell(&assignment.cell_id)?
            .ok_or_else(|| "assigned cell is not registered".to_string())?;
        resolve_cell_route(
            request,
            &[assignment],
            &[cell],
            now_ms,
            self.heartbeat_ttl_ms,
            self.cache_ttl_ms,
        )
    }

    pub fn revocation_epoch(&self, cell_id: &str) -> Result<CellRevocationEpoch, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(
            "SELECT epoch, updated_at_ms FROM scale_cell_revocation_epochs WHERE cell_id = $1",
        )
        .bind::<Text, _>(cell_id)
        .get_result::<EpochRow>(&mut conn);
        match row {
            Ok(row) => Ok(CellRevocationEpoch {
                cell_id: cell_id.to_string(),
                epoch: u64::try_from(row.epoch).unwrap_or(0),
                updated_at_ms: row.updated_at_ms,
            }),
            Err(diesel::result::Error::NotFound) => Ok(CellRevocationEpoch {
                cell_id: cell_id.to_string(),
                epoch: 0,
                updated_at_ms: 0,
            }),
            Err(error) => Err(format!("scale cell epoch lookup failed: {error}")),
        }
    }

    pub fn bump_revocation_epoch(&self, cell_id: &str, now_ms: i64) -> Result<u64, String> {
        if self.cell(cell_id)?.is_none() {
            return Err("unknown cell".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(
            "INSERT INTO scale_cell_revocation_epochs (cell_id, epoch, updated_at_ms) \
             VALUES ($1, 1, $2) \
             ON CONFLICT (cell_id) DO UPDATE SET \
               epoch = scale_cell_revocation_epochs.epoch + 1, \
               updated_at_ms = EXCLUDED.updated_at_ms \
             RETURNING epoch, updated_at_ms",
        )
        .bind::<Text, _>(cell_id)
        .bind::<BigInt, _>(now_ms)
        .get_result::<EpochRow>(&mut conn)
        .map_err(|error| format!("scale cell epoch bump failed: {error}"))?;
        Ok(u64::try_from(row.epoch).unwrap_or(1))
    }

    pub fn redis_key(
        &self,
        cell_id: &str,
        tenant_id: &str,
        surface: &str,
        key: &str,
    ) -> Result<String, String> {
        let cell = self
            .cell(cell_id)?
            .ok_or_else(|| "unknown cell".to_string())?;
        cell_redis_key(&cell.authority.redis_namespace, tenant_id, surface, key)
    }
}
