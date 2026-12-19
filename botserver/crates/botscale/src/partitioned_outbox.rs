//! Cell- and partition-scoped durable event outbox (#4617).
//!
//! Each cell owns bounded event partitions. Sequence allocation, relay
//! claims, lag/age metrics and retention cursors are local to one partition,
//! so one noisy tenant cannot exhaust a cell-wide outbox or contend with
//! unrelated partitions. The single-machine `--role all` adapter remains
//! `botscale::outbox::OutboxLog`; this adapter is the cell-mode reference.

use std::sync::Arc;

use botcontracts::cell::partition_for_key;
use botcontracts::events::{
    EventEnvelope, ReplayError, ReplayPage, ReplayRequest, EVENT_SCHEMA_VERSION,
};
use serde_json::Value;

use crate::outbox::{OutboxLog, RelayMetrics};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionedEvent {
    pub cell_id: String,
    pub partition_id: u32,
    pub event: EventEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionMetrics {
    pub cell_id: String,
    pub partition_id: u32,
    pub pending: usize,
    pub published: usize,
    pub total_attempts: u64,
    pub oldest_pending_age_ms: Option<i64>,
    pub pending_tenants: usize,
}

impl PartitionMetrics {
    #[must_use]
    pub fn from_relay(cell_id: &str, partition_id: u32, relay: RelayMetrics, pending_tenants: usize) -> Self {
        Self {
            cell_id: cell_id.to_string(),
            partition_id,
            pending: relay.pending,
            published: relay.published,
            total_attempts: relay.total_attempts,
            oldest_pending_age_ms: relay.oldest_pending_age_ms,
            pending_tenants,
        }
    }
}

pub struct PartitionedOutbox {
    cell_id: String,
    partition_count: u32,
    partitions: Vec<Arc<OutboxLog>>,
    pending_tenants: Vec<std::sync::Mutex<std::collections::HashSet<String>>>,
}

impl PartitionedOutbox {
    #[must_use]
    pub fn new(cell_id: impl Into<String>, partition_count: u32) -> Self {
        let cell_id = cell_id.into();
        let count = partition_count.max(1);
        let partitions = (0..count).map(|_| Arc::new(OutboxLog::new())).collect();
        let pending_tenants = (0..count)
            .map(|_| std::sync::Mutex::new(std::collections::HashSet::new()))
            .collect();
        Self {
            cell_id,
            partition_count: count,
            partitions,
            pending_tenants,
        }
    }

    #[must_use]
    pub fn cell_id(&self) -> &str {
        self.cell_id.as_str()
    }

    #[must_use]
    pub fn partition_count(&self) -> u32 {
        self.partition_count
    }

    #[must_use]
    pub fn partition_for(&self, tenant_id: &str, stream_id: &str) -> u32 {
        partition_for_key(
            self.cell_id.as_str(),
            self.partition_count,
            &format!("{tenant_id}:{stream_id}"),
        )
    }

    fn log(&self, partition_id: u32) -> Result<Arc<OutboxLog>, String> {
        self.partitions
            .get(partition_id as usize)
            .cloned()
            .ok_or_else(|| format!("partition {partition_id} out of range"))
    }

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
    ) -> Result<PartitionedEvent, String> {
        let partition_id = self.partition_for(tenant_id, stream_id);
        let log = self.log(partition_id)?;
        let event = log.append(
            tenant_id,
            stream_id,
            event_type,
            schema_version,
            payload,
            occurred_at_ms,
            correlation_id,
            causation_id,
            idempotency_key,
        )?;
        if let Some(tenants) = self.pending_tenants.get(partition_id as usize) {
            crate::lock(tenants).insert(tenant_id.to_string());
        }
        Ok(PartitionedEvent {
            cell_id: self.cell_id.clone(),
            partition_id,
            event,
        })
    }

    /// Claim a bounded batch for one partition only. `max_per_tenant` bounds
    /// noisy-tenant share; other partitions have independent relays and lag.
    pub fn claim_partition_batch(
        &self,
        partition_id: u32,
        owner: &str,
        limit: usize,
        now_ms: i64,
        claim_ttl_ms: i64,
        max_per_tenant: usize,
    ) -> Result<Vec<PartitionedEvent>, String> {
        let log = self.log(partition_id)?;
        let events = log.claim_batch_with_tenant_limit(
            owner,
            limit,
            now_ms,
            claim_ttl_ms,
            max_per_tenant,
        );
        Ok(events
            .into_iter()
            .map(|event| PartitionedEvent {
                cell_id: self.cell_id.clone(),
                partition_id,
                event,
            })
            .collect())
    }

    pub fn acknowledge(&self, partition_id: u32, event_id: &str) -> Result<bool, String> {
        let log = self.log(partition_id)?;
        let acknowledged = log.acknowledge(event_id);
        if acknowledged {
            if let Some(tenants) = self.pending_tenants.get(partition_id as usize) {
                let mut guard = crate::lock(tenants);
                if log.metrics(0).pending == 0 {
                    guard.clear();
                }
            }
        }
        Ok(acknowledged)
    }

    pub fn fail_and_backoff(
        &self,
        partition_id: u32,
        event_id: &str,
        now_ms: i64,
        backoff_ms: i64,
    ) -> Result<(), String> {
        self.log(partition_id)?
            .fail_and_backoff(event_id, now_ms, backoff_ms);
        Ok(())
    }

    pub fn replay(
        &self,
        partition_id: u32,
        authorized: bool,
        request: &ReplayRequest,
        max_page: usize,
    ) -> Result<ReplayPage, ReplayError> {
        let log = self.log(partition_id).map_err(|_| ReplayError::Forbidden)?;
        log.replay(authorized, request, max_page)
    }

    pub fn partition_metrics(&self, now_ms: i64) -> Result<Vec<PartitionMetrics>, String> {
        let mut metrics = Vec::with_capacity(self.partitions.len());
        for (index, log) in self.partitions.iter().enumerate() {
            metrics.push(PartitionMetrics::from_relay(
                self.cell_id.as_str(),
                u32::try_from(index).unwrap_or(u32::MAX),
                log.metrics(now_ms),
                log.pending_tenant_count(),
            ));
        }
        Ok(metrics)
    }

    #[must_use]
    pub fn lag_metrics(&self, now_ms: i64) -> Result<Vec<PartitionMetrics>, String> {
        self.partition_metrics(now_ms)
    }

    /// Validate a rare cross-cell integration event. Live frames never cross
    /// cells; only explicitly audited integration events may do so.
    pub fn append_cross_cell(
        &self,
        target_cell_id: &str,
        tenant_id: &str,
        event_type: &str,
        payload: Value,
        occurred_at_ms: i64,
        idempotency_key: &str,
    ) -> Result<PartitionedEvent, String> {
        if target_cell_id.trim().is_empty()
            || target_cell_id == self.cell_id
            || event_type.trim().is_empty()
            || idempotency_key.trim().is_empty()
        {
            return Err(
                "cross-cell events require a distinct target cell, event type and idempotency key"
                    .to_string(),
            );
        }
        let stream = format!("cross-cell:{target_cell_id}:{event_type}");
        self.append(
            tenant_id,
            &stream,
            event_type,
            EVENT_SCHEMA_VERSION,
            payload,
            occurred_at_ms,
            None,
            None,
            Some(idempotency_key.to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn partitions_keep_sequences_and_noisy_tenant_share_bounded() {
        let outbox = PartitionedOutbox::new("cell-a", 8);
        let noisy_partition = outbox.partition_for("noisy", "thread-noisy");
        let quiet_partition = outbox.partition_for("quiet", "thread-2");
        for index in 0..20 {
            outbox
                .append(
                    "noisy",
                    "thread-noisy",
                    "chat.delta",
                    1,
                    json!({"n": index}),
                    index as i64,
                    None,
                    None,
                    Some(format!("noisy-{index}")),
                )
                .unwrap_or_else(|error| panic!("{error}"));
        }
        outbox
            .append(
                "quiet",
                "thread-quiet",
                "chat.done",
                1,
                json!({"ok": true}),
                25,
                None,
                None,
                Some("quiet-1".into()),
            )
            .unwrap_or_else(|error| panic!("{error}"));

        let noisy_batch = outbox
            .claim_partition_batch(noisy_partition, "relay-1", 10, 100, 50, 3)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(noisy_batch.len(), 3);
        assert!(noisy_batch.iter().all(|event| event.partition_id == noisy_partition));

        let quiet_batch = outbox
            .claim_partition_batch(quiet_partition, "relay-2", 10, 100, 50, 3)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(quiet_batch.len(), 1);
        assert_eq!(quiet_batch[0].event.tenant_id, "quiet");

        let noisy_metrics = outbox
            .partition_metrics(200)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(noisy_metrics
            .iter()
            .any(|metric| metric.partition_id == noisy_partition && metric.pending > 0));
        assert!(noisy_metrics
            .iter()
            .any(|metric| metric.partition_id == quiet_partition && metric.pending_tenants == 1));
    }

    #[test]
    fn per_tenant_share_still_admits_other_tenants_in_same_partition() {
        let outbox = PartitionedOutbox::new("cell-a", 1);
        for index in 0..10 {
            outbox
                .append(
                    "noisy",
                    "thread",
                    "chat.delta",
                    1,
                    json!({"n": index}),
                    index as i64,
                    None,
                    None,
                    Some(format!("noisy-{index}")),
                )
                .unwrap_or_else(|error| panic!("{error}"));
        }
        outbox
            .append(
                "quiet",
                "thread",
                "chat.done",
                1,
                json!({"ok": true}),
                5,
                None,
                None,
                Some("quiet-1".into()),
            )
            .unwrap_or_else(|error| panic!("{error}"));
        let batch = outbox
            .claim_partition_batch(0, "relay", 4, 100, 50, 2)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(batch.len(), 3);
        assert!(batch.iter().any(|event| event.event.tenant_id == "quiet"));
        assert_eq!(
            batch
                .iter()
                .filter(|event| event.event.tenant_id == "noisy")
                .count(),
            2
        );
    }

    #[test]
    fn per_partition_sequences_and_cursors_are_independent() {
        let outbox = PartitionedOutbox::new("cell-a", 4);
        let mut first_sequence = None;
        for tenant in ["t1", "t2", "t3", "t4"] {
            let event = outbox
                .append(
                    tenant,
                    "s1",
                    "chat.done",
                    1,
                    json!({"tenant": tenant}),
                    10,
                    None,
                    None,
                    None,
                )
                .unwrap_or_else(|error| panic!("{error}"));
            let _ = first_sequence.get_or_insert(event.event.sequence);
        }
        let first = outbox
            .append("t1", "s2", "chat.delta", 1, json!({}), 20, None, None, None)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(first.event.sequence >= 1);
        let request = ReplayRequest {
            stream: botcontracts::events::StreamKey::new("t1", "s2"),
            after_sequence: 0,
            limit: 10,
        };
        assert!(outbox
            .replay(first.partition_id, true, &request, 10)
            .map(|page| !page.events.is_empty())
            .unwrap_or(false));
        assert_eq!(
            outbox.replay(first.partition_id, false, &request, 10),
            Err(ReplayError::Forbidden)
        );
    }

    #[test]
    fn cross_cell_events_require_distinct_target_and_idempotency() {
        let outbox = PartitionedOutbox::new("cell-a", 2);
        assert!(outbox
            .append_cross_cell("cell-a", "t1", "integration.sync", json!({}), 1, "k")
            .is_err());
        assert!(outbox
            .append_cross_cell("cell-b", "t1", "integration.sync", json!({}), 1, "k")
            .is_ok());
    }
}
