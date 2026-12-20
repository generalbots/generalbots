//! Durable event log / transactional outbox adapter (#4559).
//!
//! The in-memory adapter has the same contract as the PostgreSQL table in
//! `migrations/6.10.12-scale-coordination`: append is transactional with a
//! business write, sequence allocation is atomic per stream, relay claims are
//! recoverable, and replay is authorized/indexed by last acknowledged cursor.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use botcontracts::events::{
    EventEnvelope, ReplayError, ReplayPage, ReplayRequest, StreamKey, EVENT_SCHEMA_VERSION,
};
use serde_json::Value;

use crate::lock;

#[derive(Debug, Clone)]
struct Claim {
    owner: String,
    expires_at_ms: i64,
}

#[derive(Default)]
struct LogState {
    events: Vec<EventEnvelope>,
    next_sequence: HashMap<(String, String), u64>,
    idempotency: HashMap<(String, String, String), String>,
    published: HashSet<String>,
    claims: HashMap<String, Claim>,
    next_attempt_at: HashMap<String, i64>,
    failed_attempts: HashMap<String, u32>,
    retention_floor: HashMap<(String, String), u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayMetrics {
    pub pending: usize,
    pub published: usize,
    pub total_attempts: u64,
    pub oldest_pending_age_ms: Option<i64>,
}

#[derive(Default)]
pub struct OutboxLog {
    state: Mutex<LogState>,
    attempts_total: Mutex<u64>,
}

impl OutboxLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a recoverable event to a stream. When `idempotency_key` matches
    /// an already committed event in the same stream, the existing event is
    /// returned instead of allocating another sequence.
    pub fn append(
        &self,
        tenant_id: &str,
        stream_id: &str,
        event_type: &str,
        schema_version: u32,
        payload: Value,
        occurred_at_ms: i64,
        correlation_id: Option<String>,
        causation_id: Option<String>,
        idempotency_key: Option<String>,
    ) -> Result<EventEnvelope, String> {
        let key = StreamKey::new(tenant_id, stream_id);
        if !key.valid() {
            return Err("tenant_id and stream_id are required".to_string());
        }
        if event_type.trim().is_empty() {
            return Err("event type is required".to_string());
        }
        let mut state = lock(&self.state);
        let idem_key = idempotency_key
            .as_ref()
            .map(|value| (tenant_id.to_string(), stream_id.to_string(), value.clone()));
        if let Some(idem) = &idem_key {
            if let Some(existing_id) = state.idempotency.get(idem) {
                if let Some(existing) = state.events.iter().find(|event| &event.event_id == existing_id) {
                    return Ok(existing.clone());
                }
            }
        }
        let counter = state
            .next_sequence
            .entry((tenant_id.to_string(), stream_id.to_string()))
            .or_insert(0);
        *counter += 1;
        let sequence = *counter;
        let event = EventEnvelope {
            event_id: format!("{tenant_id}:{stream_id}:{sequence}:{occurred_at_ms}"),
            event_type: event_type.to_string(),
            schema_version: schema_version.max(EVENT_SCHEMA_VERSION),
            tenant_id: tenant_id.to_string(),
            stream_id: stream_id.to_string(),
            sequence,
            occurred_at_ms,
            causation_id,
            correlation_id,
            idempotency_key,
            payload,
        };
        event.validate()?;
        if let Some(idem) = idem_key {
            state.idempotency.insert(idem, event.event_id.clone());
        }
        state.events.push(event.clone());
        Ok(event)
    }

    /// Commit a business write and its outbox event atomically from the
    /// caller's perspective: if the business write fails, no event exists.
    pub fn append_with_business_write<T, F>(
        &self,
        business_write: F,
        tenant_id: &str,
        stream_id: &str,
        event_type: &str,
        payload: Value,
        occurred_at_ms: i64,
        idempotency_key: Option<String>,
    ) -> Result<(T, EventEnvelope), String>
    where
        F: FnOnce() -> Result<T, String>,
    {
        let written = business_write()?;
        let event = self.append(
            tenant_id,
            stream_id,
            event_type,
            EVENT_SCHEMA_VERSION,
            payload,
            occurred_at_ms,
            None,
            None,
            idempotency_key,
        )?;
        Ok((written, event))
    }

    /// Claim a bounded batch for relay publication. Claims expire so killing a
    /// relay before acknowledge recovers the event after the claim deadline.
    pub fn claim_batch(
        &self,
        owner: &str,
        limit: usize,
        now_ms: i64,
        claim_ttl_ms: i64,
    ) -> Vec<EventEnvelope> {
        let mut state = lock(&self.state);
        let mut claimed = Vec::new();
        let mut candidates = Vec::new();
        {
            for event in &state.events {
                if candidates.len() >= limit.max(1) {
                    break;
                }
                if state.published.contains(&event.event_id) {
                    continue;
                }
                if let Some(claim) = state.claims.get(&event.event_id) {
                    if claim.expires_at_ms > now_ms || claim.owner.as_str() == owner {
                        continue;
                    }
                }
                if state
                    .next_attempt_at
                    .get(&event.event_id)
                    .is_some_and(|next| *next > now_ms)
                {
                    continue;
                }
                candidates.push(event.clone());
            }
        }
        for event in candidates {
            state.claims.insert(
                event.event_id.clone(),
                Claim {
                    owner: owner.to_string(),
                    expires_at_ms: now_ms.saturating_add(claim_ttl_ms.max(1)),
                },
            );
            let mut attempts_total = lock(&self.attempts_total);
            *attempts_total = attempts_total.saturating_add(1);
            *state.failed_attempts.entry(event.event_id.clone()).or_insert(0) += 1;
            claimed.push(event);
        }
        claimed
    }

    /// Claim a bounded batch while capping how many events one tenant may
    /// take in a single batch. This prevents a noisy tenant from filling a
    /// partition relay's whole batch while other tenants still progress.
    pub fn claim_batch_with_tenant_limit(
        &self,
        owner: &str,
        limit: usize,
        now_ms: i64,
        claim_ttl_ms: i64,
        max_per_tenant: usize,
    ) -> Vec<EventEnvelope> {
        let per_tenant = max_per_tenant.max(1);
        let mut state = lock(&self.state);
        let mut claimed = Vec::new();
        let mut candidates = Vec::new();
        let mut tenant_counts: HashMap<String, usize> = HashMap::new();
        {
            for event in &state.events {
                if candidates.len() >= limit.max(1) {
                    break;
                }
                if state.published.contains(&event.event_id) {
                    continue;
                }
                if state.claims.get(&event.event_id).is_some_and(|claim| {
                    claim.expires_at_ms > now_ms || claim.owner.as_str() == owner
                }) {
                    continue;
                }
                if state
                    .next_attempt_at
                    .get(&event.event_id)
                    .is_some_and(|next| *next > now_ms)
                {
                    continue;
                }
                let count = tenant_counts.get(&event.tenant_id).copied().unwrap_or(0);
                if count >= per_tenant {
                    continue;
                }
                *tenant_counts.entry(event.tenant_id.clone()).or_insert(0) += 1;
                candidates.push(event.clone());
            }
        }
        for event in candidates {
            state.claims.insert(
                event.event_id.clone(),
                Claim {
                    owner: owner.to_string(),
                    expires_at_ms: now_ms.saturating_add(claim_ttl_ms.max(1)),
                },
            );
            let mut attempts_total = lock(&self.attempts_total);
            *attempts_total = attempts_total.saturating_add(1);
            *state.failed_attempts.entry(event.event_id.clone()).or_insert(0) += 1;
            claimed.push(event);
        }
        claimed
    }

    pub fn acknowledge(&self, event_id: &str) -> bool {
        let mut state = lock(&self.state);
        state.claims.remove(event_id);
        state.next_attempt_at.remove(event_id);
        state.published.insert(event_id.to_string())
    }

    pub fn fail_and_backoff(&self, event_id: &str, now_ms: i64, backoff_ms: i64) {
        let mut state = lock(&self.state);
        state.claims.remove(event_id);
        state
            .next_attempt_at
            .insert(event_id.to_string(), now_ms.saturating_add(backoff_ms.max(0)));
    }

    /// Authorized replay by stream and last acknowledged sequence. Forbidden
    /// requests return before revealing retention/stream metadata.
    pub fn replay(
        &self,
        authorized: bool,
        request: &ReplayRequest,
        max_page: usize,
    ) -> Result<ReplayPage, ReplayError> {
        if !authorized {
            return Err(ReplayError::Forbidden);
        }
        if !request.stream.valid() {
            return Err(ReplayError::Forbidden);
        }
        if request.limit == 0 {
            return Err(ReplayError::InvalidLimit);
        }
        let bounded = request.bounded(max_page);
        let state = lock(&self.state);
        let key = (request.stream.tenant_id.clone(), request.stream.stream_id.clone());
        if let Some(floor) = state.retention_floor.get(&key) {
            if request.after_sequence.saturating_add(1) < *floor {
                return Err(ReplayError::CursorExpired {
                    oldest_available: *floor,
                });
            }
        }
        let mut events: Vec<EventEnvelope> = state
            .events
            .iter()
            .filter(|event| {
                event.tenant_id == request.stream.tenant_id
                    && event.stream_id == request.stream.stream_id
                    && event.sequence > bounded.after_sequence
            })
            .cloned()
            .collect();
        events.sort_by_key(|event| event.sequence);
        let has_more = events.len() > bounded.limit;
        events.truncate(bounded.limit);
        let next_sequence = events
            .last()
            .map(|event| event.sequence)
            .unwrap_or(bounded.after_sequence);
        Ok(ReplayPage {
            stream: request.stream.clone(),
            after_sequence: bounded.after_sequence,
            events,
            next_sequence,
            has_more,
            snapshot_required: false,
        })
    }

    /// Simulate retention expiry: cursors older than `oldest_available` must
    /// ask for an authorized snapshot instead of silently skipping events.
    pub fn set_retention_floor(&self, tenant_id: &str, stream_id: &str, oldest_sequence: u64) {
        let mut state = lock(&self.state);
        state.retention_floor.insert(
            (tenant_id.to_string(), stream_id.to_string()),
            oldest_sequence,
        );
    }

    /// Number of distinct tenants with at least one unpublished event.
    #[must_use]
    pub fn pending_tenant_count(&self) -> usize {
        let state = lock(&self.state);
        let mut tenants = HashSet::new();
        for event in &state.events {
            if !state.published.contains(&event.event_id) {
                tenants.insert(event.tenant_id.as_str());
            }
        }
        tenants.len()
    }

    #[must_use]
    pub fn metrics(&self, now_ms: i64) -> RelayMetrics {
        let state = lock(&self.state);
        let pending_events: Vec<&EventEnvelope> = state
            .events
            .iter()
            .filter(|event| !state.published.contains(&event.event_id))
            .collect();
        let oldest_pending_age_ms = pending_events
            .iter()
            .map(|event| now_ms.saturating_sub(event.occurred_at_ms).max(0))
            .max();
        RelayMetrics {
            pending: pending_events.len(),
            published: state.published.len(),
            total_attempts: *lock(&self.attempts_total),
            oldest_pending_age_ms,
        }
    }
}

impl Default for RelayMetrics {
    fn default() -> Self {
        Self {
            pending: 0,
            published: 0,
            total_attempts: 0,
            oldest_pending_age_ms: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rollback_produces_neither_visible_result_nor_event() {
        let log = OutboxLog::new();
        let result: Result<((), EventEnvelope), String> = log.append_with_business_write(
            || -> Result<(), String> { Err("transaction rolled back".to_string()) },
            "t1",
            "chat-1",
            "chat.done",
            json!({"ok": true}),
            10,
            Some("idem-rollback".to_string()),
        );
        assert!(result.is_err());
        let page = log
            .replay(
                true,
                &ReplayRequest {
                    stream: StreamKey::new("t1", "chat-1"),
                    after_sequence: 0,
                    limit: 10,
                },
                100,
            )
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(page.events.is_empty());
    }

    #[test]
    fn idempotency_and_stream_sequences_are_gap_free() {
        let log = OutboxLog::new();
        let first = log
            .append("t1", "s1", "chat.delta", 1, json!({"n": 1}), 10, None, None, Some("k".into()))
            .unwrap_or_else(|e| panic!("{e}"));
        let duplicate = log
            .append("t1", "s1", "chat.delta", 1, json!({"n": 1}), 11, None, None, Some("k".into()))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(first.sequence, 1);
        assert_eq!(duplicate.event_id, first.event_id);
        let second = log
            .append("t1", "s1", "chat.done", 1, json!({"n": 2}), 12, None, None, None)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(second.sequence, 2);
        let other_tenant = log
            .append("t2", "s1", "chat.done", 1, json!({"n": 1}), 13, None, None, None)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(other_tenant.sequence, 1);
    }

    #[test]
    fn relay_crash_before_and_after_ack_delivers_once() {
        let log = OutboxLog::new();
        for n in 1..=3 {
            log.append("t1", "s1", "chat.delta", 1, json!({"n": n}), n as i64, None, None, None)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let first = log.claim_batch("relay-1", 10, 100, 50);
        assert_eq!(first.len(), 3);
        // crash before acknowledge: lease expires and another relay recovers
        let recovered = log.claim_batch("relay-2", 10, 200, 50);
        assert_eq!(recovered.len(), 3);
        assert!(log.acknowledge(&recovered[0].event_id));
        // crash after publish before ack is harmless: retry still sees only unacked
        let retry = log.claim_batch("relay-2", 10, 300, 50);
        assert_eq!(retry.len(), 2);
    }

    #[test]
    fn unauthorized_replay_discloses_nothing_and_expired_cursor_asks_snapshot() {
        let log = OutboxLog::new();
        log.append("t1", "s1", "chat.done", 1, json!({}), 1, None, None, None)
            .unwrap_or_else(|e| panic!("{e}"));
        let request = ReplayRequest {
            stream: StreamKey::new("t1", "s1"),
            after_sequence: 0,
            limit: 10,
        };
        assert_eq!(log.replay(false, &request, 100), Err(ReplayError::Forbidden));
        log.set_retention_floor("t1", "s1", 50);
        assert_eq!(
            log.replay(true, &request, 100),
            Err(ReplayError::CursorExpired { oldest_available: 50 })
        );
    }
}
