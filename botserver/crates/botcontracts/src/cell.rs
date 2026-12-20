//! Hyperscale cell and regional routing contracts (#4617).
//!
//! A cell is an independent write/failure domain with its own PostgreSQL
//! authority, Redis namespace, object-storage prefix, event partitions,
//! scheduler leases and Vibe placement shards. The directory tier is the only
//! global metadata lookup and resolves a tenant/workspace/project to one cell;
//! live frames, job claims, sessions and VM placement never cross a global
//! authority. Single-machine `--role all` is the implicit `local` cell.

use serde::{Deserialize, Serialize};

pub const DEFAULT_CELL_ID: &str = "local";
pub const DEFAULT_REGION_ID: &str = "default";
pub const MAX_EVENT_PARTITIONS: u32 = 4_096;
pub const MAX_PLACEMENT_SHARDS: u32 = 1_024;

fn safe_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

fn safe_prefix(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.starts_with('/')
        && !value.contains("..")
        && !value.contains('\\')
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellState {
    Enrolling,
    Active,
    Draining,
    Maintenance,
    ReadOnly,
    Retired,
}

impl CellState {
    #[must_use]
    pub fn accepts_new_tenants(self) -> bool {
        matches!(self, Self::Active)
    }

    #[must_use]
    pub fn serves_existing_tenants(self) -> bool {
        matches!(self, Self::Active | Self::ReadOnly)
    }
}

/// Cell-local infrastructure boundaries. These are identifiers/namespaces, not
/// credentials: each cell resolver resolves its own secrets locally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellAuthority {
    /// Stable identifier of this cell's PostgreSQL authority (DSN is resolved
    /// locally by the process, never stored here).
    pub postgres_authority: String,
    /// Cell-scoped Redis key namespace / connection group.
    pub redis_namespace: String,
    /// Cell-scoped object storage prefix or bucket. Never shared with another
    /// cell without an explicit audited replication boundary.
    pub object_storage_prefix: String,
    pub event_partition_count: u32,
    pub placement_shard_count: u32,
    /// Connection-tier nodes and their per-node connection target.
    pub connection_nodes: u32,
    pub max_connections_per_node: u64,
    pub max_concurrent_operations_per_node: u64,
    pub max_vms_per_host: u32,
    pub reserved_headroom_percent: u8,
}

impl CellAuthority {
    pub fn validate(&self) -> Result<(), String> {
        if self.postgres_authority.trim().is_empty() {
            return Err("cell postgres authority is required".to_string());
        }
        if !safe_component(self.redis_namespace.trim()) {
            return Err("cell redis namespace has invalid characters".to_string());
        }
        if !safe_prefix(self.object_storage_prefix.trim()) {
            return Err("cell object storage prefix is invalid".to_string());
        }
        if self.event_partition_count == 0 || self.event_partition_count > MAX_EVENT_PARTITIONS {
            return Err(format!(
                "event_partition_count must be between 1 and {MAX_EVENT_PARTITIONS}"
            ));
        }
        if (self.event_partition_count & (self.event_partition_count - 1)) != 0 {
            return Err("event_partition_count must be a power of two".to_string());
        }
        if self.placement_shard_count == 0 || self.placement_shard_count > MAX_PLACEMENT_SHARDS {
            return Err(format!(
                "placement_shard_count must be between 1 and {MAX_PLACEMENT_SHARDS}"
            ));
        }
        if self.connection_nodes == 0
            || self.max_connections_per_node == 0
            || self.max_concurrent_operations_per_node == 0
            || self.max_vms_per_host == 0
        {
            return Err("cell node counts and per-node limits must be positive".to_string());
        }
        if self.reserved_headroom_percent > 90 {
            return Err("reserved headroom must not exceed 90 percent".to_string());
        }
        Ok(())
    }

    #[must_use]
    pub fn effective_connection_capacity(&self) -> u64 {
        let headroom = 100_u64.saturating_sub(u64::from(self.reserved_headroom_percent));
        u64::from(self.connection_nodes)
            .saturating_mul(self.max_connections_per_node)
            .saturating_mul(headroom)
            / 100
    }

    #[must_use]
    pub fn effective_operation_capacity(&self) -> u64 {
        let headroom = 100_u64.saturating_sub(u64::from(self.reserved_headroom_percent));
        u64::from(self.connection_nodes)
            .saturating_mul(self.max_concurrent_operations_per_node)
            .saturating_mul(headroom)
            / 100
    }

    #[must_use]
    pub fn scoped_storage_prefix(&self) -> &str {
        self.object_storage_prefix.trim()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRecord {
    pub cell_id: String,
    pub region_id: String,
    pub name: String,
    pub state: CellState,
    pub endpoint: String,
    pub software_version: String,
    pub authority: CellAuthority,
    pub drain: bool,
    pub last_heartbeat_ms: i64,
    pub created_at_ms: i64,
}

impl CellRecord {
    pub fn validate(&self) -> Result<(), String> {
        if !safe_component(self.cell_id.trim()) {
            return Err("cell id must be a safe identifier".to_string());
        }
        if !safe_component(self.region_id.trim()) {
            return Err("region id must be a safe identifier".to_string());
        }
        if self.name.trim().is_empty() || self.endpoint.trim().is_empty() {
            return Err("cell name and endpoint are required".to_string());
        }
        self.authority.validate()
    }

    #[must_use]
    pub fn effective_state(&self, now_ms: i64, heartbeat_ttl_ms: i64) -> CellState {
        if self.state == CellState::Retired {
            return CellState::Retired;
        }
        if self.drain {
            return CellState::Draining;
        }
        if self.state == CellState::Active
            && now_ms.saturating_sub(self.last_heartbeat_ms) > heartbeat_ttl_ms.max(1)
        {
            return CellState::Maintenance;
        }
        self.state
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TenantAssignmentState {
    Active,
    Migrating,
    Draining,
    RolledBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantCellAssignment {
    pub tenant_id: String,
    pub cell_id: String,
    pub region_id: String,
    pub generation: u64,
    pub state: TenantAssignmentState,
    pub source_cell_id: Option<String>,
    pub assigned_at_ms: i64,
    pub updated_at_ms: i64,
}

impl TenantCellAssignment {
    pub fn validate(&self) -> Result<(), String> {
        if self.tenant_id.trim().is_empty() || self.tenant_id.len() > 128 {
            return Err("tenant id is required".to_string());
        }
        if !safe_component(self.cell_id.trim()) || !safe_component(self.region_id.trim()) {
            return Err("assignment cell/region must be safe identifiers".to_string());
        }
        if self.generation == 0 {
            return Err("assignment generation must start at 1".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRouteRequest {
    pub tenant_id: String,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
}

impl CellRouteRequest {
    #[must_use]
    pub fn route_key(&self) -> &str {
        if let Some(project_id) = self.project_id.as_deref().filter(|value| !value.trim().is_empty()) {
            return project_id;
        }
        if let Some(workspace_id) = self.workspace_id.as_deref().filter(|value| !value.trim().is_empty()) {
            return workspace_id;
        }
        self.tenant_id.as_str()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRouteDecision {
    pub tenant_id: String,
    pub cell_id: String,
    pub region_id: String,
    pub generation: u64,
    pub endpoint: String,
    pub storage_prefix: String,
    pub cache_ttl_ms: i64,
    pub reason: String,
}

/// Resolve a tenant/workspace/project to the active cell assignment. Only the
/// cell directory is global metadata; all subsequent writes stay cell-local.
pub fn resolve_cell_route(
    request: &CellRouteRequest,
    assignments: &[TenantCellAssignment],
    cells: &[CellRecord],
    now_ms: i64,
    heartbeat_ttl_ms: i64,
    cache_ttl_ms: i64,
) -> Result<CellRouteDecision, String> {
    if request.tenant_id.trim().is_empty() {
        return Err("tenant id is required for cell routing".to_string());
    }
    let assignment = assignments
        .iter()
        .find(|assignment| {
            assignment.tenant_id == request.tenant_id
                && matches!(
                    assignment.state,
                    TenantAssignmentState::Active | TenantAssignmentState::Migrating
                )
        })
        .ok_or_else(|| "tenant has no cell assignment".to_string())?;
    assignment.validate()?;
    let cell = cells
        .iter()
        .find(|cell| cell.cell_id == assignment.cell_id)
        .ok_or_else(|| "assigned cell is not registered".to_string())?;
    let effective = cell.effective_state(now_ms, heartbeat_ttl_ms);
    if !effective.serves_existing_tenants() {
        return Err(format!("assigned cell is not serving tenants ({effective:?})"));
    }
    Ok(CellRouteDecision {
        tenant_id: request.tenant_id.clone(),
        cell_id: cell.cell_id.clone(),
        region_id: cell.region_id.clone(),
        generation: assignment.generation,
        endpoint: cell.endpoint.clone(),
        storage_prefix: cell.authority.scoped_storage_prefix().to_string(),
        cache_ttl_ms: cache_ttl_ms.max(1),
        reason: if assignment.state == TenantAssignmentState::Migrating {
            "migrating assignment; write owner remains generation-bound".to_string()
        } else {
            format!("directory route key {}", request.route_key())
        },
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRevocationEpoch {
    pub cell_id: String,
    pub epoch: u64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedSessionValidation {
    pub session_id: String,
    pub tenant_id: String,
    pub cell_id: String,
    pub revocation_epoch: u64,
    pub validated_at_ms: i64,
    pub expires_at_ms: i64,
    pub revoked: bool,
}

fn fnv1a(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Stable bounded partition assignment; cell identity is part of the hash so
/// two cells never contend on the same shard-local sequence allocation.
#[must_use]
pub fn partition_for_key(cell_id: &str, partition_count: u32, key: &str) -> u32 {
    if partition_count == 0 {
        return 0;
    }
    let cell_hash = fnv1a(0, cell_id.as_bytes());
    let hash = fnv1a(cell_hash, b"event:");
    let hash = fnv1a(hash, key.as_bytes());
    (hash % u64::from(partition_count)) as u32
}

#[must_use]
pub fn placement_shard_for_key(cell_id: &str, shard_count: u32, workload_key: &str) -> u32 {
    if shard_count == 0 {
        return 0;
    }
    let cell_hash = fnv1a(0, cell_id.as_bytes());
    let hash = fnv1a(cell_hash, b"placement:");
    let hash = fnv1a(hash, workload_key.as_bytes());
    (hash % u64::from(shard_count)) as u32
}

/// Per-cell Redis key namespace helper. Every key in a cell includes the
/// boundary so keys from two cells or tenants can never collide even when a
/// shared test instance is used.
#[must_use]
pub fn cell_redis_key(
    namespace: &str,
    tenant_id: &str,
    surface: &str,
    key: &str,
) -> Result<String, String> {
    if !safe_component(namespace)
        || tenant_id.trim().is_empty()
        || surface.trim().is_empty()
        || key.trim().is_empty()
    {
        return Err("cell redis key parts are required and namespace must be safe".to_string());
    }
    Ok(format!(
        "gb:cell:{namespace}:t:{tenant_id}:{surface}:{key}"
    ))
}

/// Per-node connection-gateway limits for the hyperscale connection tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionTierSpec {
    pub max_connections_per_node: u64,
    pub max_concurrent_operations_per_node: u64,
    pub per_client_queue_depth: u32,
    pub shards_per_node: u32,
    pub max_connections_per_tenant: u64,
    pub max_operations_per_tenant: u64,
    pub estimated_bytes_per_connection: u64,
    pub reserved_headroom_percent: u8,
    pub tolerate_one_node_loss: bool,
}

impl ConnectionTierSpec {
    #[must_use]
    pub fn provider_scale() -> Self {
        Self {
            max_connections_per_node: 500_000,
            max_concurrent_operations_per_node: 80_000,
            per_client_queue_depth: 64,
            shards_per_node: 64,
            max_connections_per_tenant: 50_000,
            max_operations_per_tenant: 2_000,
            estimated_bytes_per_connection: 8_192,
            reserved_headroom_percent: 20,
            tolerate_one_node_loss: true,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.max_connections_per_node == 0
            || self.max_concurrent_operations_per_node == 0
            || self.per_client_queue_depth == 0
            || self.shards_per_node == 0
            || self.max_connections_per_tenant == 0
            || self.max_operations_per_tenant == 0
            || self.estimated_bytes_per_connection == 0
        {
            return Err("connection tier node limits must be positive".to_string());
        }
        if self.reserved_headroom_percent > 90 {
            return Err("connection tier reserved headroom must not exceed 90 percent".to_string());
        }
        if self.max_connections_per_tenant > self.max_connections_per_node {
            return Err("per-tenant connection limit cannot exceed per-node capacity".to_string());
        }
        Ok(())
    }

    #[must_use]
    pub fn effective_connections_per_node(&self) -> u64 {
        let headroom = 100_u64.saturating_sub(u64::from(self.reserved_headroom_percent));
        self.max_connections_per_node.saturating_mul(headroom) / 100
    }

    #[must_use]
    pub fn effective_operations_per_node(&self) -> u64 {
        let headroom = 100_u64.saturating_sub(u64::from(self.reserved_headroom_percent));
        self.max_concurrent_operations_per_node.saturating_mul(headroom) / 100
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionDemand {
    pub persistent_connections: u64,
    pub concurrent_operations: u64,
    pub active_tenants: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionTierPlan {
    pub nodes_required: u64,
    pub nodes_total: u64,
    pub connection_nodes_with_failover: u64,
    pub connections_per_node: u64,
    pub concurrent_operations_per_node: u64,
    pub total_connection_capacity: u64,
    pub total_operation_capacity: u64,
    pub shards_total: u64,
    pub per_client_queue_depth: u32,
    pub bounded_memory_bytes: u64,
    pub notes: Vec<String>,
}

/// Plan the connection-gateway tier for a cell or deployment demand.
/// Persistent connections, concurrent active operations and active tenants are
/// sized independently from registered accounts.
pub fn plan_connection_tier(
    demand: &ConnectionDemand,
    spec: &ConnectionTierSpec,
) -> Result<ConnectionTierPlan, String> {
    spec.validate()?;
    if demand.persistent_connections == 0
        || demand.concurrent_operations == 0
        || demand.active_tenants == 0
    {
        return Err("connection demand fields must be positive".to_string());
    }
    let connection_capacity = spec.effective_connections_per_node();
    let operation_capacity = spec.effective_operations_per_node();
    let node_connections = demand.persistent_connections.saturating_add(connection_capacity.saturating_sub(1))
        / connection_capacity;
    let node_operations = demand.concurrent_operations.saturating_add(operation_capacity.saturating_sub(1))
        / operation_capacity;
    let node_tenants = demand.active_tenants.saturating_add(spec.max_connections_per_tenant.saturating_sub(1))
        / spec.max_connections_per_tenant;
    let nodes_required = node_connections.max(node_operations).max(node_tenants).max(1);
    let nodes_total = if spec.tolerate_one_node_loss {
        nodes_required.saturating_add(1)
    } else {
        nodes_required
    };
    let total_connection_capacity = nodes_total.saturating_mul(connection_capacity);
    let total_operation_capacity = nodes_total.saturating_mul(operation_capacity);
    let shards_total = nodes_total.saturating_mul(u64::from(spec.shards_per_node));
    let bounded_memory_bytes = nodes_total
        .saturating_mul(spec.max_connections_per_node)
        .saturating_mul(spec.estimated_bytes_per_connection);
    let mut notes = vec![
        format!("connection capacity per node: {connection_capacity}"),
        format!("concurrent operation capacity per node: {operation_capacity}"),
        format!("bounded queue depth per client: {}", spec.per_client_queue_depth),
        "connections are hashed into sharded local registries; revocation epochs avoid a global lookup per frame".to_string(),
    ];
    if spec.tolerate_one_node_loss {
        notes.push("one node of failure headroom included in nodes_total".to_string());
    }
    Ok(ConnectionTierPlan {
        nodes_required,
        nodes_total,
        connection_nodes_with_failover: nodes_total,
        connections_per_node: spec.max_connections_per_node,
        concurrent_operations_per_node: spec.max_concurrent_operations_per_node,
        total_connection_capacity,
        total_operation_capacity,
        shards_total,
        per_client_queue_depth: spec.per_client_queue_depth,
        bounded_memory_bytes,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authority() -> CellAuthority {
        CellAuthority {
            postgres_authority: "pg-cell-a".to_string(),
            redis_namespace: "cell-a".to_string(),
            object_storage_prefix: "cells/cell-a/".to_string(),
            event_partition_count: 64,
            placement_shard_count: 16,
            connection_nodes: 2,
            max_connections_per_node: 100_000,
            max_concurrent_operations_per_node: 20_000,
            max_vms_per_host: 256,
            reserved_headroom_percent: 20,
        }
    }

    fn cell(id: &str, region: &str, state: CellState) -> CellRecord {
        CellRecord {
            cell_id: id.to_string(),
            region_id: region.to_string(),
            name: id.to_string(),
            state,
            endpoint: format!("{id}.cell.example"),
            software_version: "7.1.3".to_string(),
            authority: CellAuthority {
                postgres_authority: format!("pg-{id}"),
                redis_namespace: id.to_string(),
                object_storage_prefix: format!("cells/{id}/"),
                ..authority()
            },
            drain: false,
            last_heartbeat_ms: 1_000,
            created_at_ms: 500,
        }
    }

    #[test]
    fn partitions_are_stable_bounded_and_cell_scoped() {
        let a = partition_for_key("cell-a", 64, "tenant-1");
        let b = partition_for_key("cell-b", 64, "tenant-1");
        assert!(a < 64);
        assert_eq!(a, partition_for_key("cell-a", 64, "tenant-1"));
        assert_ne!(a, b);
        assert!(placement_shard_for_key("cell-a", 16, "project:p1:prod") < 16);
        let key = cell_redis_key("cell-a", "t1", "rl", "route:/api/chat")
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(key.starts_with("gb:cell:cell-a:t:t1:"));
        assert!(cell_redis_key("bad namespace", "t1", "rl", "k").is_err());
    }

    #[test]
    fn cell_boundaries_and_routing_reject_draining_or_unassigned_tenants() {
        let authority = authority();
        assert!(authority.validate().is_ok());
        assert_eq!(authority.effective_connection_capacity(), 160_000);
        let mut bad = authority.clone();
        bad.event_partition_count = 3;
        assert!(bad.validate().is_err());

        let cells = vec![cell("cell-a", "us-east", CellState::Active)];
        let assignment = TenantCellAssignment {
            tenant_id: "tenant-1".to_string(),
            cell_id: "cell-a".to_string(),
            region_id: "us-east".to_string(),
            generation: 3,
            state: TenantAssignmentState::Active,
            source_cell_id: None,
            assigned_at_ms: 1_000,
            updated_at_ms: 1_000,
        };
        let route = resolve_cell_route(
            &CellRouteRequest {
                tenant_id: "tenant-1".to_string(),
                workspace_id: Some("ws-1".to_string()),
                project_id: None,
            },
            &[assignment.clone()],
            &cells,
            1_100,
            5_000,
            30_000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(route.cell_id, "cell-a");
        assert_eq!(route.storage_prefix, "cells/cell-a/");
        assert!(resolve_cell_route(
            &CellRouteRequest {
                tenant_id: "tenant-2".to_string(),
                workspace_id: None,
                project_id: None,
            },
            &[assignment],
            &cells,
            1_100,
            5_000,
            30_000,
        )
        .is_err());

        let mut draining = cells;
        draining[0].drain = true;
        assert!(resolve_cell_route(
            &CellRouteRequest {
                tenant_id: "tenant-1".to_string(),
                workspace_id: None,
                project_id: None,
            },
            &[TenantCellAssignment {
                tenant_id: "tenant-1".to_string(),
                cell_id: "cell-a".to_string(),
                region_id: "us-east".to_string(),
                generation: 4,
                state: TenantAssignmentState::Active,
                source_cell_id: None,
                assigned_at_ms: 1_000,
                updated_at_ms: 1_000,
            }],
            &draining,
            1_100,
            5_000,
            30_000,
        )
        .is_err());
    }

    #[test]
    fn connection_tier_plans_millions_with_bounded_memory_and_headroom() {
        let spec = ConnectionTierSpec::provider_scale();
        let demand = ConnectionDemand {
            persistent_connections: 20_000_000,
            concurrent_operations: 5_000_000,
            active_tenants: 1_000_000,
        };
        let plan = plan_connection_tier(&demand, &spec)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(plan.nodes_required >= 1);
        assert_eq!(plan.nodes_total, plan.nodes_required + 1);
        assert!(plan.total_connection_capacity >= demand.persistent_connections);
        assert!(plan.total_operation_capacity >= demand.concurrent_operations);
        assert!(plan.shards_total >= plan.nodes_total);
        assert!(plan.bounded_memory_bytes > 0);
        assert!(plan.per_client_queue_depth > 0);
    }
}
