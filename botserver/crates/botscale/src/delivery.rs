//! Cross-replica live delivery registry (#4561).
//!
//! WebSocket handles stay local. Shared coordination leases map
//! `(tenant, user, thread)` subscriptions to replicas; frames are cloned from
//! the local sender queues and slow clients are bounded with resync requests.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::Mutex;

use serde_json::Value;

use crate::lock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionLease {
    pub connection_id: String,
    pub tenant_id: String,
    pub user_id: String,
    pub thread_id: String,
    pub replica_id: String,
    pub generation: u64,
    pub expires_at_ms: i64,
    pub requires_resync: bool,
}

struct LocalConnection {
    lease: ConnectionLease,
    sender: SyncSender<Value>,
    last_sequence: Option<u64>,
}

#[derive(Default)]
struct State {
    connections: HashMap<String, LocalConnection>,
    last_ack: HashMap<String, u64>,
    approvals_consumed: HashSet<String>,
    extension_routes: HashMap<String, String>,
    dropped_total: u64,
    duplicate_suppressed: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliveryReport {
    pub delivered: Vec<String>,
    pub dropped: Vec<String>,
    pub resync_required: Vec<String>,
}

impl DeliveryReport {
    #[must_use]
    pub fn delivered_count(&self) -> usize {
        self.delivered.len()
    }
}

pub struct ConnectionRegistry {
    state: Mutex<State>,
}

impl ConnectionRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State::default()),
        }
    }

    pub fn register(
        &self,
        lease: ConnectionLease,
        sender: SyncSender<Value>,
    ) -> Result<(), String> {
        if lease.connection_id.trim().is_empty()
            || lease.tenant_id.trim().is_empty()
            || lease.user_id.trim().is_empty()
            || lease.thread_id.trim().is_empty()
        {
            return Err("connection, tenant, user and thread are required".to_string());
        }
        let mut state = lock(&self.state);
        state.connections.insert(
            lease.connection_id.clone(),
            LocalConnection {
                lease,
                sender,
                last_sequence: None,
            },
        );
        Ok(())
    }

    /// Remove only the closing connection's generation; a stale close cannot
    /// delete a reconnected lease with a newer generation.
    pub fn unregister(&self, connection_id: &str, generation: u64) -> bool {
        let mut state = lock(&self.state);
        let matches = state
            .connections
            .get(connection_id)
            .is_some_and(|connection| connection.lease.generation == generation);
        if matches {
            state.connections.remove(connection_id);
        }
        matches
    }

    pub fn renew(&self, connection_id: &str, generation: u64, expires_at_ms: i64) -> bool {
        let mut state = lock(&self.state);
        match state.connections.get_mut(connection_id) {
            Some(connection) if connection.lease.generation == generation => {
                connection.lease.expires_at_ms = expires_at_ms;
                true
            }
            _ => false,
        }
    }

    pub fn purge_expired(&self, now_ms: i64) -> usize {
        let mut state = lock(&self.state);
        let before = state.connections.len();
        state
            .connections
            .retain(|_, connection| connection.lease.expires_at_ms > now_ms);
        before.saturating_sub(state.connections.len())
    }

    /// Route a frame to all active, authorized subscriptions for one thread on
    /// this replica. Sequence duplicates are suppressed; overflow marks the
    /// client for resync instead of growing an unbounded queue.
    pub fn deliver_local(&self, thread_id: &str, frame: &Value, now_ms: i64) -> DeliveryReport {
        let sequence = frame.get("seq").and_then(Value::as_u64);
        let mut state = lock(&self.state);
        let mut report = DeliveryReport::default();
        let ids: Vec<(String, SyncSender<Value>)> = state
            .connections
            .iter()
            .filter(|(_, connection)| {
                connection.lease.thread_id.as_str() == thread_id
                    && connection.lease.expires_at_ms > now_ms
                    && !connection.lease.requires_resync
            })
            .map(|(id, connection)| (id.clone(), connection.sender.clone()))
            .collect();
        for (id, sender) in ids {
            let duplicate = state.connections.get(&id).is_some_and(|connection| {
                matches!(
                    (sequence, connection.last_sequence),
                    (Some(seq), Some(last)) if seq <= last
                )
            });
            if duplicate {
                state.duplicate_suppressed += 1;
                continue;
            }
            match sender.try_send(frame.clone()) {
                Ok(()) => {
                    if let Some(connection) = state.connections.get_mut(&id) {
                        if let Some(seq) = sequence {
                            connection.last_sequence = Some(seq);
                        }
                    }
                    report.delivered.push(id);
                }
                Err(TrySendError::Full(_)) => {
                    if let Some(connection) = state.connections.get_mut(&id) {
                        connection.lease.requires_resync = true;
                    }
                    state.dropped_total += 1;
                    report.dropped.push(id.clone());
                    report.resync_required.push(id);
                }
                Err(TrySendError::Disconnected(_)) => {
                    state.connections.remove(&id);
                    state.dropped_total += 1;
                    report.dropped.push(id);
                }
            }
        }
        report
    }

    pub fn acknowledge(&self, connection_id: &str, sequence: u64) {
        let mut state = lock(&self.state);
        state.last_ack.insert(connection_id.to_string(), sequence);
    }

    #[must_use]
    pub fn last_acknowledged(&self, connection_id: &str) -> u64 {
        lock(&self.state)
            .last_ack
            .get(connection_id)
            .copied()
            .unwrap_or(0)
    }

    /// An approval reply can be consumed once across replicas.
    pub fn consume_approval(&self, approval_id: &str) -> bool {
        lock(&self.state)
            .approvals_consumed
            .insert(approval_id.to_string())
    }

    /// Paired browser-extension relay route. Only a verified user connection
    /// can receive it; with no route the caller gets an explicit unavailable.
    pub fn register_extension_route(&self, user_id: &str, connection_id: &str) -> Result<(), String> {
        if user_id.trim().is_empty() || connection_id.trim().is_empty() {
            return Err("user and connection are required".to_string());
        }
        lock(&self.state)
            .extension_routes
            .insert(user_id.to_string(), connection_id.to_string());
        Ok(())
    }

    pub fn route_extension(&self, user_id: &str, payload: Value, now_ms: i64) -> Result<String, String> {
        let (connection_id, sender) = {
            let mut state = lock(&self.state);
            let Some(connection_id) = state.extension_routes.get(user_id).cloned() else {
                return Err("extension relay unavailable: no verified connection".to_string());
            };
            let connection_info = state
                .connections
                .get(&connection_id)
                .map(|connection| (connection.sender.clone(), connection.lease.expires_at_ms));
            let Some((sender, expires_at_ms)) = connection_info else {
                state.extension_routes.remove(user_id);
                return Err("extension relay unavailable: disconnected".to_string());
            };
            if expires_at_ms <= now_ms {
                state.extension_routes.remove(user_id);
                return Err("extension relay unavailable: lease expired".to_string());
            }
            (connection_id, sender)
        };
        sender
            .try_send(payload)
            .map_err(|_| "extension relay unavailable: client saturated".to_string())?;
        Ok(connection_id)
    }

    #[must_use]
    pub fn stats(&self) -> (u64, u64, usize) {
        let state = lock(&self.state);
        (
            state.dropped_total,
            state.duplicate_suppressed,
            state.connections.len(),
        )
    }
}

impl Default for ConnectionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lease(id: &str, thread: &str, generation: u64, expires: i64) -> ConnectionLease {
        ConnectionLease {
            connection_id: id.to_string(),
            tenant_id: "t1".to_string(),
            user_id: "u1".to_string(),
            thread_id: thread.to_string(),
            replica_id: "r1".to_string(),
            generation,
            expires_at_ms: expires,
            requires_resync: false,
        }
    }

    #[test]
    fn authorized_tabs_receive_run_once_and_duplicates_are_suppressed() {
        let registry = ConnectionRegistry::new();
        let (tx1, rx1) = std::sync::mpsc::sync_channel(8);
        let (tx2, rx2) = std::sync::mpsc::sync_channel(8);
        registry
            .register(lease("c1", "thread-1", 1, 1_000), tx1)
            .unwrap_or_else(|e| panic!("{e}"));
        registry
            .register(lease("c2", "thread-1", 1, 1_000), tx2)
            .unwrap_or_else(|e| panic!("{e}"));
        let report = registry.deliver_local("thread-1", &json!({"seq": 1, "type": "delta"}), 100);
        assert_eq!(report.delivered_count(), 2);
        let duplicate = registry.deliver_local("thread-1", &json!({"seq": 1, "type": "delta"}), 101);
        assert_eq!(duplicate.delivered_count(), 0);
        assert_eq!(rx1.try_recv().ok(), Some(json!({"seq": 1, "type": "delta"})));
        assert_eq!(rx2.try_recv().ok(), Some(json!({"seq": 1, "type": "delta"})));
    }

    #[test]
    fn slow_client_is_bounded_and_requires_resync() {
        let registry = ConnectionRegistry::new();
        let (tx, _rx) = std::sync::mpsc::sync_channel(1);
        registry
            .register(lease("slow", "thread-2", 1, 1_000), tx)
            .unwrap_or_else(|e| panic!("{e}"));
        let first = registry.deliver_local("thread-2", &json!({"seq": 1}), 100);
        assert_eq!(first.delivered_count(), 1);
        let second = registry.deliver_local("thread-2", &json!({"seq": 2}), 101);
        assert_eq!(second.resync_required, vec!["slow".to_string()]);
        let suppressed = registry.deliver_local("thread-2", &json!({"seq": 3}), 102);
        assert!(suppressed.delivered.is_empty());
    }

    #[test]
    fn stale_generation_cannot_close_or_renew_new_connection() {
        let registry = ConnectionRegistry::new();
        let (tx, _rx) = std::sync::mpsc::sync_channel(1);
        registry
            .register(lease("c1", "t", 2, 1_000), tx)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!registry.unregister("c1", 1));
        assert!(!registry.renew("c1", 1, 2_000));
        assert!(registry.unregister("c1", 2));
    }

    #[test]
    fn approval_once_and_extension_route_rules() {
        let registry = ConnectionRegistry::new();
        assert!(registry.consume_approval("a1"));
        assert!(!registry.consume_approval("a1"));
        assert!(registry.route_extension("u1", json!({}), 10).is_err());
        let (tx, rx) = std::sync::mpsc::sync_channel(2);
        registry
            .register(lease("ext", "ext-thread", 1, 1_000), tx)
            .unwrap_or_else(|e| panic!("{e}"));
        registry
            .register_extension_route("u1", "ext")
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            registry.route_extension("u1", json!({"ping": 1}), 10).ok(),
            Some("ext".to_string())
        );
        assert_eq!(rx.try_recv().ok(), Some(json!({"ping": 1})));
    }
}
