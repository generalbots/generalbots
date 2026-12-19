//! Connection-gateway tier reference implementation (#4617).
//!
//! WebSocket/SSE/HTTP connection state stays local to a connection node. The
//! registry is logically sharded by tenant/thread/connection hash, admission is
//! bounded by per-node and per-tenant limits, per-client queues are bounded
//! with backpressure/resync, and session checks use a cell revocation-epoch
//! cache instead of a global database lookup per frame.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::sync::Mutex;

use botcontracts::cell::{partition_for_key, ConnectionDemand, ConnectionTierPlan, ConnectionTierSpec};
use serde_json::Value;

use crate::cell_auth::CellAuthCache;
use crate::lock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionAdmission {
    pub connection_id: String,
    pub generation: u64,
    pub shard: usize,
    pub queue_depth: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionTierStats {
    pub active_connections: usize,
    pub active_operations: usize,
    pub admitted_total: u64,
    pub rejected_total: u64,
    pub dropped_total: u64,
    pub duplicate_suppressed: u64,
    pub resync_required: usize,
    pub resync_resumed: u64,
    pub tenants_active: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TierDeliveryReport {
    pub delivered: Vec<String>,
    pub dropped: Vec<String>,
    pub resync_required: Vec<String>,
}

struct LocalConnection {
    tenant_id: String,
    user_id: String,
    thread_id: String,
    generation: u64,
    sender: SyncSender<Value>,
    last_sequence: Option<u64>,
    requires_resync: bool,
}

struct ShardState {
    connections: HashMap<String, LocalConnection>,
}

struct TierState {
    shards: Vec<ShardState>,
    generation_counter: u64,
    active_operations: usize,
    operations: HashMap<String, String>,
    tenant_connections: HashMap<String, usize>,
    tenant_operations: HashMap<String, usize>,
    admitted_total: u64,
    rejected_total: u64,
    dropped_total: u64,
    duplicate_suppressed: u64,
    resync_resumed: u64,
    max_connections_per_node: usize,
    max_concurrent_operations: usize,
    max_connections_per_tenant: usize,
    max_operations_per_tenant: usize,
    shard_count: usize,
}

pub struct ConnectionGateway {
    cell_id: String,
    queue_depth: usize,
    session_cache: CellAuthCache,
    state: Mutex<TierState>,
}

impl ConnectionGateway {
    #[must_use]
    pub fn new(
        cell_id: impl Into<String>,
        spec: &ConnectionTierSpec,
        session_cache_entries: usize,
    ) -> Self {
        let cell_id = cell_id.into();
        let shard_count = spec.shards_per_node.max(1) as usize;
        let shards = (0..shard_count)
            .map(|_| ShardState {
                connections: HashMap::new(),
            })
            .collect();
        Self {
            cell_id: cell_id.clone(),
            queue_depth: spec.per_client_queue_depth.max(1) as usize,
            session_cache: CellAuthCache::new(cell_id, session_cache_entries),
            state: Mutex::new(TierState {
                shards,
                generation_counter: 0,
                active_operations: 0,
                operations: HashMap::new(),
                tenant_connections: HashMap::new(),
                tenant_operations: HashMap::new(),
                admitted_total: 0,
                rejected_total: 0,
                dropped_total: 0,
                duplicate_suppressed: 0,
                resync_resumed: 0,
                max_connections_per_node: usize::try_from(spec.max_connections_per_node).unwrap_or(usize::MAX),
                max_concurrent_operations: usize::try_from(
                    spec.max_concurrent_operations_per_node,
                )
                .unwrap_or(usize::MAX),
                max_connections_per_tenant: usize::try_from(spec.max_connections_per_tenant)
                    .unwrap_or(usize::MAX),
                max_operations_per_tenant: usize::try_from(spec.max_operations_per_tenant)
                    .unwrap_or(usize::MAX),
                shard_count,
            }),
        }
    }

    #[must_use]
    pub fn cell_id(&self) -> &str {
        self.cell_id.as_str()
    }

    #[must_use]
    pub fn session_cache(&self) -> &CellAuthCache {
        &self.session_cache
    }

    /// Register a bounded connection queue. The caller receives the receiver
    /// side; when the queue fills, delivery marks the client for resync rather
    /// than growing memory without bound.
    pub fn connect(
        &self,
        connection_id: &str,
        tenant_id: &str,
        user_id: &str,
        thread_id: &str,
        now_ms: i64,
    ) -> Result<(ConnectionAdmission, Receiver<Value>), String> {
        if connection_id.trim().is_empty()
            || tenant_id.trim().is_empty()
            || user_id.trim().is_empty()
            || thread_id.trim().is_empty()
        {
            return Err("connection, tenant, user and thread are required".to_string());
        }
        let _ = (now_ms, &user_id);
        let shard_count = {
            let state = lock(&self.state);
            state.shard_count
        };
        let shard = partition_for_key(
            self.cell_id.as_str(),
            u32::try_from(shard_count.max(1)).unwrap_or(1),
            &format!("{tenant_id}:{thread_id}:{connection_id}"),
        ) as usize;
        let (sender, receiver) = std::sync::mpsc::sync_channel(self.queue_depth);
        let mut state = lock(&self.state);
        let active_connections: usize = state
            .shards
            .iter()
            .map(|shard_state| shard_state.connections.len())
            .sum();
        if active_connections >= state.max_connections_per_node {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("connection node capacity reached".to_string());
        }
        let tenant_count = state
            .tenant_connections
            .get(tenant_id)
            .copied()
            .unwrap_or(0);
        if tenant_count >= state.max_connections_per_tenant {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("tenant connection quota reached".to_string());
        }
        let duplicate = state
            .shards
            .get(shard)
            .is_some_and(|shard_state| shard_state.connections.contains_key(connection_id));
        if duplicate {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("conflict: connection id already active".to_string());
        }
        state.generation_counter = state.generation_counter.saturating_add(1);
        let generation = state.generation_counter;
        if let Some(shard_state) = state.shards.get_mut(shard) {
            shard_state.connections.insert(
                connection_id.to_string(),
                LocalConnection {
                    tenant_id: tenant_id.to_string(),
                    user_id: user_id.to_string(),
                    thread_id: thread_id.to_string(),
                    generation,
                    sender,
                    last_sequence: None,
                    requires_resync: false,
                },
            );
        }
        *state
            .tenant_connections
            .entry(tenant_id.to_string())
            .or_insert(0) += 1;
        state.admitted_total = state.admitted_total.saturating_add(1);
        Ok((
            ConnectionAdmission {
                connection_id: connection_id.to_string(),
                generation,
                shard,
                queue_depth: self.queue_depth,
            },
            receiver,
        ))
    }

    /// Disconnect only the matching generation, so a stale close cannot
    /// remove a reconnected client.
    pub fn disconnect(&self, connection_id: &str, generation: u64) -> bool {
        let mut state = lock(&self.state);
        let mut removed_tenant: Option<String> = None;
        for shard in &mut state.shards {
            let matches = shard
                .connections
                .get(connection_id)
                .is_some_and(|connection| connection.generation == generation);
            if matches {
                if let Some(connection) = shard.connections.remove(connection_id) {
                    removed_tenant = Some(connection.tenant_id);
                }
                break;
            }
        }
        if let Some(tenant) = removed_tenant {
            let remove_tenant = match state.tenant_connections.get_mut(&tenant) {
                Some(count) => {
                    *count = count.saturating_sub(1);
                    *count == 0
                }
                None => false,
            };
            if remove_tenant {
                state.tenant_connections.remove(&tenant);
            }
            return true;
        }
        false
    }

    pub fn admit_operation(
        &self,
        tenant_id: &str,
        operation_id: &str,
    ) -> Result<(), String> {
        if tenant_id.trim().is_empty() || operation_id.trim().is_empty() {
            return Err("tenant and operation id are required".to_string());
        }
        let mut state = lock(&self.state);
        if state.operations.contains_key(operation_id) {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("duplicate operation id".to_string());
        }
        if state.active_operations >= state.max_concurrent_operations {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("connection node concurrent operation capacity reached".to_string());
        }
        let tenant_ops = state
            .tenant_operations
            .get(tenant_id)
            .copied()
            .unwrap_or(0);
        if tenant_ops >= state.max_operations_per_tenant {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("tenant operation quota reached".to_string());
        }
        state.active_operations = state.active_operations.saturating_add(1);
        state
            .tenant_operations
            .insert(tenant_id.to_string(), tenant_ops.saturating_add(1));
        state
            .operations
            .insert(operation_id.to_string(), tenant_id.to_string());
        Ok(())
    }

    pub fn finish_operation(&self, tenant_id: &str, operation_id: &str) -> bool {
        let mut state = lock(&self.state);
        let Some(owner) = state.operations.remove(operation_id) else {
            return false;
        };
        if owner != tenant_id {
            state
                .operations
                .insert(operation_id.to_string(), owner);
            return false;
        }
        state.active_operations = state.active_operations.saturating_sub(1);
        if let Some(count) = state.tenant_operations.get_mut(tenant_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                state.tenant_operations.remove(tenant_id);
            }
        }
        true
    }

    /// Route a frame only to connections of the same tenant and thread. Any
    /// full queue is marked for resync instead of unbounded buffering.
    pub fn deliver(
        &self,
        tenant_id: &str,
        thread_id: &str,
        frame: &Value,
        now_ms: i64,
    ) -> TierDeliveryReport {
        let sequence = frame.get("seq").and_then(Value::as_u64);
        let mut state = lock(&self.state);
        let mut report = TierDeliveryReport::default();
        let mut expired = Vec::new();
        let mut duplicate_added = 0_u64;
        let mut dropped_added = 0_u64;
        for (shard_index, shard) in state.shards.iter_mut().enumerate() {
            for (connection_id, connection) in shard.connections.iter_mut() {
                if connection.tenant_id != tenant_id || connection.thread_id != thread_id {
                    continue;
                }
                if connection.requires_resync {
                    report.resync_required.push(connection_id.clone());
                    continue;
                }
                let duplicate = matches!(
                    (sequence, connection.last_sequence),
                    (Some(seq), Some(last)) if seq <= last
                );
                if duplicate {
                    duplicate_added = duplicate_added.saturating_add(1);
                    continue;
                }
                match connection.sender.try_send(frame.clone()) {
                    Ok(()) => {
                        if let Some(seq) = sequence {
                            connection.last_sequence = Some(seq);
                        }
                        report.delivered.push(connection_id.clone());
                    }
                    Err(TrySendError::Full(_)) => {
                        connection.requires_resync = true;
                        dropped_added = dropped_added.saturating_add(1);
                        report.dropped.push(connection_id.clone());
                        report.resync_required.push(connection_id.clone());
                    }
                    Err(TrySendError::Disconnected(_)) => {
                        expired.push((shard_index, connection_id.clone()));
                        dropped_added = dropped_added.saturating_add(1);
                        report.dropped.push(connection_id.clone());
                    }
                }
            }
        }
        state.duplicate_suppressed = state.duplicate_suppressed.saturating_add(duplicate_added);
        state.dropped_total = state.dropped_total.saturating_add(dropped_added);
        let mut disconnected_tenants: Vec<String> = Vec::new();
        for (shard_index, connection_id) in expired {
            let removed = state
                .shards
                .get_mut(shard_index)
                .and_then(|shard| shard.connections.remove(&connection_id));
            if let Some(connection) = removed {
                disconnected_tenants.push(connection.tenant_id);
            }
        }
        for tenant in disconnected_tenants {
            let remove_tenant = match state.tenant_connections.get_mut(&tenant) {
                Some(count) => {
                    *count = count.saturating_sub(1);
                    *count == 0
                }
                None => false,
            };
            if remove_tenant {
                state.tenant_connections.remove(&tenant);
            }
        }
        let _ = now_ms;
        report
    }

    pub fn acknowledge(&self, connection_id: &str, sequence: u64) -> bool {
        let mut state = lock(&self.state);
        for shard in &mut state.shards {
            if let Some(connection) = shard.connections.get_mut(connection_id) {
                connection.last_sequence = Some(
                    connection
                        .last_sequence
                        .map(|last| last.max(sequence))
                        .unwrap_or(sequence),
                );
                return true;
            }
        }
        false
    }

    pub fn resume_after_resync(&self, connection_id: &str, generation: u64) -> bool {
        let mut state = lock(&self.state);
        let mut resumed = false;
        for shard in &mut state.shards {
            if let Some(connection) = shard.connections.get_mut(connection_id) {
                if connection.generation == generation {
                    connection.requires_resync = false;
                    resumed = true;
                }
                break;
            }
        }
        if resumed {
            state.resync_resumed = state.resync_resumed.saturating_add(1);
        }
        resumed
    }

    #[must_use]
    pub fn stats(&self) -> ConnectionTierStats {
        let state = lock(&self.state);
        let mut resync_required = 0;
        for shard in &state.shards {
            resync_required += shard
                .connections
                .values()
                .filter(|connection| connection.requires_resync)
                .count();
        }
        ConnectionTierStats {
            active_connections: state.shards.iter().map(|shard| shard.connections.len()).sum(),
            active_operations: state.active_operations,
            admitted_total: state.admitted_total,
            rejected_total: state.rejected_total,
            dropped_total: state.dropped_total,
            duplicate_suppressed: state.duplicate_suppressed,
            resync_required,
            resync_resumed: state.resync_resumed,
            tenants_active: state.tenant_connections.len(),
        }
    }

    #[must_use]
    pub fn bounded_memory_bytes(&self, spec: &ConnectionTierSpec) -> u64 {
        let headroom = 100_u64.saturating_sub(u64::from(spec.reserved_headroom_percent));
        spec.max_connections_per_node
            .saturating_mul(headroom)
            / 100
            * spec.estimated_bytes_per_connection
    }

    #[must_use]
    pub fn plan(&self, demand: &ConnectionDemand, spec: &ConnectionTierSpec) -> Result<ConnectionTierPlan, String> {
        botcontracts::cell::plan_connection_tier(demand, spec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcontracts::cell::ConnectionTierSpec;
    use serde_json::json;

    fn spec() -> ConnectionTierSpec {
        ConnectionTierSpec {
            max_connections_per_node: 100,
            max_concurrent_operations_per_node: 5,
            per_client_queue_depth: 2,
            shards_per_node: 8,
            max_connections_per_tenant: 2,
            max_operations_per_tenant: 2,
            estimated_bytes_per_connection: 1024,
            reserved_headroom_percent: 10,
            tolerate_one_node_loss: true,
        }
    }

    #[test]
    fn sharding_quotas_backpressure_resync_and_tenant_isolation() {
        let gateway = ConnectionGateway::new("cell-a", &spec(), 32);
        let (admission, receiver) = gateway
            .connect("c1", "tenant-a", "u1", "thread-1", 10)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(admission.shard < 8);
        let (_other, _other_receiver) = gateway
            .connect("c2", "tenant-a", "u2", "thread-1", 11)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(gateway.connect("c3", "tenant-a", "u3", "thread-1", 12).is_err());
        let (_tenant_b, tenant_b_receiver) = gateway
            .connect("c4", "tenant-b", "u4", "thread-1", 13)
            .unwrap_or_else(|error| panic!("{error}"));

        let first = gateway.deliver("tenant-a", "thread-1", &json!({"seq": 1}), 20);
        assert_eq!(first.delivered.len(), 2);
        let second = gateway.deliver("tenant-a", "thread-1", &json!({"seq": 2}), 21);
        assert_eq!(second.delivered.len(), 2);
        // queue depth is 2: the next frame marks both clients for resync.
        let third = gateway.deliver("tenant-a", "thread-1", &json!({"seq": 3}), 22);
        assert_eq!(third.dropped.len(), 2);
        assert_eq!(third.resync_required.len(), 2);
        assert!(gateway.stats().resync_required >= 2);
        // tenant B did not receive tenant A's frames.
        assert!(tenant_b_receiver.try_recv().is_err());
        assert!(receiver.try_recv().is_ok());
        assert!(gateway.resume_after_resync("c1", admission.generation));
        assert!(gateway.disconnect("c1", admission.generation));
        assert!(!gateway.disconnect("c1", admission.generation));
        // Reconnect with a new generation; a stale close of the old generation
        // cannot remove the new connection.
        let (reconnected, _receiver2) = gateway
            .connect("c1", "tenant-a", "u1", "thread-1", 30)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(reconnected.generation > admission.generation);
        assert!(!gateway.disconnect("c1", admission.generation));
        assert!(gateway.stats().active_connections >= 1);
    }

    #[test]
    fn operation_admission_is_fair_and_million_connection_plan_is_bounded() {
        let gateway = ConnectionGateway::new("cell-a", &spec(), 8);
        assert!(gateway.admit_operation("t1", "op1").is_ok());
        assert!(gateway.admit_operation("t1", "op2").is_ok());
        assert!(gateway.admit_operation("t1", "op3").is_err());
        assert!(gateway.admit_operation("t2", "op4").is_ok());
        assert!(gateway.finish_operation("t1", "op1"));
        assert!(gateway.admit_operation("t1", "op5").is_ok());

        let provider = ConnectionTierSpec::provider_scale();
        let plan = gateway
            .plan(
                &ConnectionDemand {
                    persistent_connections: 20_000_000,
                    concurrent_operations: 5_000_000,
                    active_tenants: 1_000_000,
                },
                &provider,
            )
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(plan.nodes_total > 1);
        assert!(plan.total_connection_capacity >= 20_000_000);
        assert!(plan.bounded_memory_bytes > 0);
        assert!(gateway.bounded_memory_bytes(&provider) > 0);
    }
}
