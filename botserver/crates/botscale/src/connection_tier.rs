//! Connection-gateway tier reference implementation (#4617).
//!
//! WebSocket/SSE/HTTP connection state stays local to a connection node. The
//! registry is logically sharded by tenant/thread/connection hash, admission is
//! bounded by per-node and per-tenant limits, per-client queues are bounded
//! with backpressure/resync, and session checks use a cell revocation-epoch
//! cache instead of a global database lookup per frame.

use std::collections::{HashMap, VecDeque};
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
    pub draining: bool,
    pub saturated: bool,
    pub connection_utilization_percent: u8,
    pub operation_utilization_percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedOperation {
    pub tenant_id: String,
    pub operation_id: String,
    pub enqueued_at_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FairQueueStats {
    pub queued: usize,
    pub tenants_queued: usize,
    pub enqueued_total: u64,
    pub dequeued_total: u64,
    pub rejected_total: u64,
    pub saturated: bool,
    pub oldest_queue_age_ms: i64,
}

struct FairQueueState {
    queues: HashMap<String, VecDeque<QueuedOperation>>,
    tenant_order: VecDeque<String>,
    total: usize,
    enqueued_total: u64,
    dequeued_total: u64,
    rejected_total: u64,
}

/// Bounded round-robin admission queue for active operations. Each tenant gets
/// at most `max_per_tenant` waiting operations and the queue has a hard total
/// ceiling; dequeue rotates across tenants so one noisy tenant cannot starve
/// the others.
pub struct FairQueue {
    max_total: usize,
    max_per_tenant: usize,
    state: Mutex<FairQueueState>,
}

impl FairQueue {
    #[must_use]
    pub fn new(max_total: usize, max_per_tenant: usize) -> Self {
        Self {
            max_total: max_total.max(1),
            max_per_tenant: max_per_tenant.max(1),
            state: Mutex::new(FairQueueState {
                queues: HashMap::new(),
                tenant_order: VecDeque::new(),
                total: 0,
                enqueued_total: 0,
                dequeued_total: 0,
                rejected_total: 0,
            }),
        }
    }

    pub fn enqueue(
        &self,
        tenant_id: &str,
        operation_id: &str,
        now_ms: i64,
    ) -> Result<usize, String> {
        if tenant_id.trim().is_empty() || operation_id.trim().is_empty() {
            return Err("tenant and operation id are required".to_string());
        }
        let mut state = lock(&self.state);
        if state.total >= self.max_total {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("operation admission queue is saturated".to_string());
        }
        let tenant_depth = state
            .queues
            .get(tenant_id)
            .map(VecDeque::len)
            .unwrap_or(0);
        if tenant_depth >= self.max_per_tenant {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("tenant operation queue quota reached".to_string());
        }
        let was_empty = tenant_depth == 0;
        let duplicate = state
            .queues
            .get(tenant_id)
            .is_some_and(|queue| {
                queue
                    .iter()
                    .any(|queued| queued.operation_id.as_str() == operation_id)
            });
        if duplicate {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("duplicate queued operation id".to_string());
        }
        {
            let queue = state
                .queues
                .entry(tenant_id.to_string())
                .or_insert_with(VecDeque::new);
            queue.push_back(QueuedOperation {
                tenant_id: tenant_id.to_string(),
                operation_id: operation_id.to_string(),
                enqueued_at_ms: now_ms,
            });
        }
        if was_empty {
            state.tenant_order.push_back(tenant_id.to_string());
        }
        state.total = state.total.saturating_add(1);
        state.enqueued_total = state.enqueued_total.saturating_add(1);
        Ok(tenant_depth + 1)
    }

    pub fn dequeue(&self) -> Option<QueuedOperation> {
        let mut state = lock(&self.state);
        loop {
            let tenant = state.tenant_order.pop_front()?;
            let next = state
                .queues
                .get_mut(&tenant)
                .and_then(VecDeque::pop_front);
            let remaining = state
                .queues
                .get(&tenant)
                .map(VecDeque::len)
                .unwrap_or(0);
            if remaining > 0 {
                state.tenant_order.push_back(tenant.clone());
            } else {
                state.queues.remove(&tenant);
            }
            if let Some(operation) = next {
                state.total = state.total.saturating_sub(1);
                state.dequeued_total = state.dequeued_total.saturating_add(1);
                return Some(operation);
            }
        }
    }

    #[must_use]
    pub fn stats(&self, now_ms: i64) -> FairQueueStats {
        let state = lock(&self.state);
        let mut oldest_enqueued: Option<i64> = None;
        for queue in state.queues.values() {
            if let Some(front) = queue.front() {
                oldest_enqueued = Some(match oldest_enqueued {
                    Some(current) => current.min(front.enqueued_at_ms),
                    None => front.enqueued_at_ms,
                });
            }
        }
        FairQueueStats {
            queued: state.total,
            tenants_queued: state.queues.len(),
            enqueued_total: state.enqueued_total,
            dequeued_total: state.dequeued_total,
            rejected_total: state.rejected_total,
            saturated: state.total >= self.max_total,
            oldest_queue_age_ms: oldest_enqueued
                .map(|enqueued| now_ms.saturating_sub(enqueued).max(0))
                .unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TierDeliveryReport {
    pub delivered: Vec<String>,
    pub dropped: Vec<String>,
    pub resync_required: Vec<String>,
}

#[allow(dead_code)]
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
    draining: bool,
}

pub struct ConnectionGateway {
    cell_id: String,
    queue_depth: usize,
    session_cache: CellAuthCache,
    fair_queue: FairQueue,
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
        let fair_total = usize::try_from(spec.max_concurrent_operations_per_node.saturating_mul(4))
            .unwrap_or(usize::MAX)
            .max(1_024);
        let fair_per_tenant = usize::try_from(spec.max_operations_per_tenant)
            .unwrap_or(usize::MAX)
            .max(16);
        Self {
            cell_id: cell_id.clone(),
            queue_depth: spec.per_client_queue_depth.max(1) as usize,
            session_cache: CellAuthCache::new(cell_id, session_cache_entries),
            fair_queue: FairQueue::new(fair_total, fair_per_tenant),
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
                draining: false,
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

    #[must_use]
    pub fn fair_queue(&self) -> &FairQueue {
        &self.fair_queue
    }

    /// Graceful drain under a connection storm: existing connections and
    /// operations keep working, while new connections/operations are refused.
    pub fn begin_drain(&self) {
        lock(&self.state).draining = true;
    }

    pub fn resume(&self) {
        lock(&self.state).draining = false;
    }

    #[must_use]
    pub fn is_draining(&self) -> bool {
        lock(&self.state).draining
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
        if state.draining {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("connection node is draining".to_string());
        }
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
        if state.draining {
            state.rejected_total = state.rejected_total.saturating_add(1);
            return Err("connection node is draining".to_string());
        }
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
        let active_connections: usize = state.shards.iter().map(|shard| shard.connections.len()).sum();
        let connection_utilization_percent = if state.max_connections_per_node == 0 {
            100
        } else {
            u8::try_from(active_connections.saturating_mul(100) / state.max_connections_per_node)
                .unwrap_or(100)
                .min(100)
        };
        let operation_utilization_percent = if state.max_concurrent_operations == 0 {
            100
        } else {
            u8::try_from(
                state.active_operations.saturating_mul(100)
                    / state.max_concurrent_operations,
            )
            .unwrap_or(100)
            .min(100)
        };
        ConnectionTierStats {
            active_connections,
            active_operations: state.active_operations,
            admitted_total: state.admitted_total,
            rejected_total: state.rejected_total,
            dropped_total: state.dropped_total,
            duplicate_suppressed: state.duplicate_suppressed,
            resync_required,
            resync_resumed: state.resync_resumed,
            tenants_active: state.tenant_connections.len(),
            draining: state.draining,
            saturated: active_connections >= state.max_connections_per_node
                || state.active_operations >= state.max_concurrent_operations,
            connection_utilization_percent,
            operation_utilization_percent,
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

    #[test]
    fn fair_queue_round_robins_tenants_and_reports_queue_age() {
        let queue = FairQueue::new(5, 2);
        assert!(queue.enqueue("t1", "a1", 100).is_ok());
        assert!(queue.enqueue("t1", "a2", 110).is_ok());
        assert!(queue.enqueue("t1", "a3", 120).is_err());
        assert!(queue.enqueue("t2", "b1", 100).is_ok());
        assert!(queue.enqueue("t3", "c1", 100).is_ok());
        let first = queue.dequeue().unwrap_or_else(|| panic!("missing t1 op"));
        let second = queue.dequeue().unwrap_or_else(|| panic!("missing t2 op"));
        let third = queue.dequeue().unwrap_or_else(|| panic!("missing t3 op"));
        let fourth = queue.dequeue().unwrap_or_else(|| panic!("missing second t1 op"));
        assert_eq!(first.tenant_id, "t1");
        assert_eq!(second.tenant_id, "t2");
        assert_eq!(third.tenant_id, "t3");
        assert_eq!(fourth.tenant_id, "t1");
        assert!(queue.dequeue().is_none());
        assert!(queue.enqueue("t1", "x1", 500).is_ok());
        let stats = queue.stats(650);
        assert_eq!(stats.queued, 1);
        assert_eq!(stats.tenants_queued, 1);
        assert_eq!(stats.oldest_queue_age_ms, 150);
    }

    #[test]
    fn graceful_drain_keeps_existing_connections_and_rejects_new_work() {
        let gateway = ConnectionGateway::new("cell-a", &spec(), 32);
        let (admission, _receiver) = gateway
            .connect("c1", "tenant-a", "u1", "thread-1", 10)
            .unwrap_or_else(|error| panic!("{error}"));
        gateway.begin_drain();
        assert!(gateway.is_draining());
        assert!(gateway.stats().draining);
        assert!(gateway
            .connect("c2", "tenant-b", "u2", "thread-1", 11)
            .is_err());
        assert!(gateway.admit_operation("tenant-a", "op-1").is_err());
        assert!(gateway
            .deliver("tenant-a", "thread-1", &json!({"seq": 1}), 12)
            .delivered
            .contains(&"c1".to_string()));
        assert!(gateway.disconnect("c1", admission.generation));
        gateway.resume();
        assert!(gateway
            .connect("c2", "tenant-b", "u2", "thread-1", 13)
            .is_ok());
    }
}
