//! PostgreSQL per-cell/partitioned durable event outbox (#4617).
//!
//! Sequence allocation is per `(cell, partition, tenant, stream)` and relay
//! claims are bounded per partition with a per-tenant share. No global stream
//! lock or cell-wide relay batch is used.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use serde_json::Value;

use botcontracts::events::{
    EventEnvelope, ReplayError, ReplayPage, ReplayRequest, StreamKey, EVENT_SCHEMA_VERSION,
};
use botscale::partitioned_outbox::PartitionMetrics;

use crate::{begin, commit, pool_get, rollback, PgPool};

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct EventRow {
    #[diesel(sql_type = Text)]
    event_id: String,
    #[diesel(sql_type = Text)]
    event_type: String,
    #[diesel(sql_type = Integer)]
    schema_version: i32,
    #[diesel(sql_type = Text)]
    tenant_id: String,
    #[diesel(sql_type = Text)]
    stream_id: String,
    #[diesel(sql_type = BigInt)]
    sequence: i64,
    #[diesel(sql_type = BigInt)]
    occurred_at_ms: i64,
    #[diesel(sql_type = Nullable<Text>)]
    causation_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    correlation_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    idempotency_key: Option<String>,
    #[diesel(sql_type = Text)]
    payload: String,
}

impl EventRow {
    fn into_event(self) -> Result<EventEnvelope, String> {
        let payload: Value = serde_json::from_str(&self.payload)
            .map_err(|error| format!("partitioned event payload json: {error}"))?;
        Ok(EventEnvelope {
            event_id: self.event_id,
            event_type: self.event_type,
            schema_version: u32::try_from(self.schema_version).unwrap_or(EVENT_SCHEMA_VERSION),
            tenant_id: self.tenant_id,
            stream_id: self.stream_id,
            sequence: u64::try_from(self.sequence).map_err(|_| "negative sequence".to_string())?,
            occurred_at_ms: self.occurred_at_ms,
            causation_id: self.causation_id,
            correlation_id: self.correlation_id,
            idempotency_key: self.idempotency_key,
            payload,
        })
    }
}

const EVENT_COLUMNS: &str = "event_id, event_type, schema_version, tenant_id, stream_id, \
    sequence, occurred_at_ms, causation_id, correlation_id, idempotency_key, payload::text AS payload";

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct SeqRow {
    #[diesel(sql_type = BigInt)]
    next_seq: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct OldestRow {
    #[diesel(sql_type = BigInt)]
    oldest: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct MetricRow {
    #[diesel(sql_type = BigInt)]
    pending: i64,
    #[diesel(sql_type = BigInt)]
    published: i64,
    #[diesel(sql_type = BigInt)]
    total_attempts: i64,
    #[diesel(sql_type = BigInt)]
    oldest_age_ms: i64,
    #[diesel(sql_type = BigInt)]
    pending_tenants: i64,
}

#[derive(Clone)]
pub struct PgPartitionedOutbox {
    pool: PgPool,
}

impl PgPartitionedOutbox {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Append one event to a cell/partition stream, allocating a shard-local
    /// sequence and deduplicating idempotency keys within the partition.
    pub fn append(
        &self,
        cell_id: &str,
        partition_id: u32,
        event: &EventEnvelope,
    ) -> Result<EventEnvelope, String> {
        if cell_id.trim().is_empty() {
            return Err("cell id is required".to_string());
        }
        let mut validation = event.clone();
        if validation.sequence == 0 {
            validation.sequence = 1;
        }
        validation.validate()?;
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let idem = event.idempotency_key.clone().unwrap_or_default();
        let existing = diesel::sql_query(format!(
            "SELECT {EVENT_COLUMNS} FROM scale_partitioned_event_log \
             WHERE cell_id = $1 AND partition_id = $2 \
               AND (event_id = $3 OR (tenant_id = $4 AND stream_id = $5 \
                    AND idempotency_key IS NOT NULL AND idempotency_key = $6)) \
             LIMIT 1"
        ))
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(i32::try_from(partition_id).unwrap_or(i32::MAX))
        .bind::<Text, _>(&event.event_id)
        .bind::<Text, _>(&event.tenant_id)
        .bind::<Text, _>(&event.stream_id)
        .bind::<Text, _>(idem.as_str())
        .get_result::<EventRow>(&mut conn);
        match existing {
            Ok(row) => {
                commit(&mut conn)?;
                return row.into_event();
            }
            Err(diesel::result::Error::NotFound) => {}
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("partitioned outbox idempotency lookup failed: {error}"));
            }
        }
        let partition_i32 = i32::try_from(partition_id).unwrap_or(i32::MAX);
        let next_seq = diesel::sql_query(
            "INSERT INTO scale_partition_sequences \
             (cell_id, partition_id, tenant_id, stream_id, next_sequence) \
             VALUES ($1, $2, $3, $4, 2) \
             ON CONFLICT (cell_id, partition_id, tenant_id, stream_id) DO UPDATE SET \
               next_sequence = scale_partition_sequences.next_sequence + 1 \
             RETURNING next_sequence - 1 AS next_seq",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(partition_i32)
        .bind::<Text, _>(&event.tenant_id)
        .bind::<Text, _>(&event.stream_id)
        .get_result::<SeqRow>(&mut conn);
        let next_seq = match next_seq {
            Ok(row) => row.next_seq,
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("partitioned outbox sequence failed: {error}"));
            }
        };
        let idem_bind = if idem.is_empty() {
            None
        } else {
            event.idempotency_key.clone()
        };
        let inserted = diesel::sql_query(
            "INSERT INTO scale_partitioned_event_log \
             (cell_id, partition_id, event_id, event_type, schema_version, tenant_id, stream_id, \
              sequence, occurred_at_ms, causation_id, correlation_id, idempotency_key, payload) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13::jsonb) \
             RETURNING event_id, event_type, schema_version, tenant_id, stream_id, sequence, \
                       occurred_at_ms, causation_id, correlation_id, idempotency_key, \
                       payload::text AS payload",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(partition_i32)
        .bind::<Text, _>(&event.event_id)
        .bind::<Text, _>(&event.event_type)
        .bind::<Integer, _>(i32::try_from(event.schema_version).unwrap_or(1))
        .bind::<Text, _>(&event.tenant_id)
        .bind::<Text, _>(&event.stream_id)
        .bind::<BigInt, _>(next_seq)
        .bind::<BigInt, _>(event.occurred_at_ms)
        .bind::<Nullable<Text>, _>(event.causation_id.clone())
        .bind::<Nullable<Text>, _>(event.correlation_id.clone())
        .bind::<Nullable<Text>, _>(idem_bind)
        .bind::<Text, _>(event.payload.to_string())
        .get_result::<EventRow>(&mut conn);
        match inserted {
            Ok(row) => {
                let stored = row.into_event()?;
                commit(&mut conn)?;
                Ok(stored)
            }
            Err(error) => {
                rollback(&mut conn);
                Err(format!("partitioned outbox insert failed: {error}"))
            }
        }
    }

    /// Claim a bounded batch from one partition, capping the per-tenant share
    /// QA window so a noisy tenant cannot fill the whole batch.
    pub fn claim_partition_batch(
        &self,
        cell_id: &str,
        partition_id: u32,
        owner: &str,
        limit: usize,
        claim_ttl_ms: i64,
        max_per_tenant: usize,
    ) -> Result<Vec<EventEnvelope>, String> {
        let mut conn = pool_get(&self.pool)?;
        let partition_i32 = i32::try_from(partition_id).unwrap_or(i32::MAX);
        let rows = diesel::sql_query(
            "WITH ranked AS ( \
                 SELECT event_id, \
                        row_number() OVER ( \
                            PARTITION BY tenant_id ORDER BY occurred_at_ms ASC, event_id ASC \
                        ) AS tenant_rank \
                 FROM scale_partitioned_event_log \
                 WHERE cell_id = $1 AND partition_id = $2 AND published_at IS NULL \
                   AND (claim_expires_at IS NULL OR claim_expires_at < NOW() OR claim_owner = $3) \
                   AND (next_attempt_at IS NULL OR next_attempt_at <= NOW()) \
             ), candidate AS ( \
                 SELECT e.event_id FROM scale_partitioned_event_log e \
                 JOIN ranked r ON r.event_id = e.event_id \
                 WHERE e.cell_id = $1 AND e.partition_id = $2 AND r.tenant_rank <= $6 \
                 ORDER BY e.occurred_at_ms ASC, e.event_id ASC \
                 FOR UPDATE OF e SKIP LOCKED LIMIT $4 \
             ) \
             UPDATE scale_partitioned_event_log e \
             SET claim_owner = $3, \
                 claim_expires_at = NOW() + ($5::bigint * INTERVAL '1 millisecond'), \
                 attempts = e.attempts + 1 \
             FROM candidate \
             WHERE e.cell_id = $1 AND e.partition_id = $2 AND e.event_id = candidate.event_id \
             RETURNING e.event_id, e.event_type, e.schema_version, e.tenant_id, e.stream_id, \
                       e.sequence, e.occurred_at_ms, e.causation_id, e.correlation_id, \
                       e.idempotency_key, e.payload::text AS payload",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(partition_i32)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(limit.max(1)).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(claim_ttl_ms.max(1))
        .bind::<BigInt, _>(i64::try_from(max_per_tenant.max(1)).unwrap_or(i64::MAX))
        .load::<EventRow>(&mut conn)
        .map_err(|error| format!("partitioned outbox claim failed: {error}"))?;
        rows.into_iter().map(EventRow::into_event).collect()
    }

    pub fn acknowledge(
        &self,
        cell_id: &str,
        partition_id: u32,
        event_id: &str,
    ) -> Result<bool, String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_partitioned_event_log \
             SET published_at = NOW(), claim_owner = NULL, claim_expires_at = NULL, \
                 next_attempt_at = NULL \
             WHERE cell_id = $1 AND partition_id = $2 AND event_id = $3",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(i32::try_from(partition_id).unwrap_or(i32::MAX))
        .bind::<Text, _>(event_id)
        .execute(&mut conn)
        .map_err(|error| format!("partitioned outbox acknowledge failed: {error}"))?;
        Ok(updated > 0)
    }

    pub fn fail_and_backoff(
        &self,
        cell_id: &str,
        partition_id: u32,
        event_id: &str,
        backoff_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "UPDATE scale_partitioned_event_log \
             SET claim_owner = NULL, claim_expires_at = NULL, \
                 next_attempt_at = NOW() + ($4::bigint * INTERVAL '1 millisecond') \
             WHERE cell_id = $1 AND partition_id = $2 AND event_id = $3",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(i32::try_from(partition_id).unwrap_or(i32::MAX))
        .bind::<Text, _>(event_id)
        .bind::<BigInt, _>(backoff_ms.max(0))
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|error| format!("partitioned outbox backoff failed: {error}"))
    }

    pub fn replay(
        &self,
        cell_id: &str,
        partition_id: u32,
        authorized: bool,
        request: &ReplayRequest,
        max_page: usize,
    ) -> Result<ReplayPage, ReplayError> {
        if !authorized || !request.stream.valid() || request.limit == 0 {
            return Err(ReplayError::Forbidden);
        }
        let bounded = request.bounded(max_page);
        let partition_i32 = i32::try_from(partition_id).unwrap_or(i32::MAX);
        let mut conn = pool_get(&self.pool).map_err(|_| ReplayError::Forbidden)?;
        let oldest = diesel::sql_query(
            "SELECT COALESCE(MIN(sequence), 0)::bigint AS oldest \
             FROM scale_partitioned_event_log \
             WHERE cell_id = $1 AND partition_id = $2 AND tenant_id = $3 AND stream_id = $4",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(partition_i32)
        .bind::<Text, _>(&bounded.stream.tenant_id)
        .bind::<Text, _>(&bounded.stream.stream_id)
        .get_result::<OldestRow>(&mut conn)
        .map_err(|_| ReplayError::Forbidden)?
        .oldest;
        if oldest > 0 && bounded.after_sequence.saturating_add(1) < oldest as u64 {
            return Err(ReplayError::CursorExpired {
                oldest_available: oldest as u64,
            });
        }
        let rows = diesel::sql_query(format!(
            "SELECT {EVENT_COLUMNS} FROM scale_partitioned_event_log \
             WHERE cell_id = $1 AND partition_id = $2 AND tenant_id = $3 AND stream_id = $4 \
               AND sequence > $5 \
             ORDER BY sequence ASC LIMIT $6"
        ))
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(partition_i32)
        .bind::<Text, _>(&bounded.stream.tenant_id)
        .bind::<Text, _>(&bounded.stream.stream_id)
        .bind::<BigInt, _>(i64::try_from(bounded.after_sequence).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(i64::try_from(bounded.limit).unwrap_or(i64::MAX))
        .load::<EventRow>(&mut conn)
        .map_err(|_| ReplayError::Forbidden)?;
        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            events.push(row.into_event().map_err(|_| ReplayError::Forbidden)?);
        }
        let has_more = events.len() >= bounded.limit
            && events
                .last()
                .map(|event| event.sequence > bounded.after_sequence)
                .unwrap_or(false);
        let next_sequence = events
            .last()
            .map(|event| event.sequence)
            .unwrap_or(bounded.after_sequence);
        Ok(ReplayPage {
            stream: bounded.stream,
            after_sequence: bounded.after_sequence,
            events,
            next_sequence,
            has_more,
            snapshot_required: false,
        })
    }

    pub fn metrics(
        &self,
        cell_id: &str,
        partition_id: u32,
        now_ms: i64,
    ) -> Result<PartitionMetrics, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(
            "SELECT \
               COUNT(*) FILTER (WHERE published_at IS NULL)::bigint AS pending, \
               COUNT(*) FILTER (WHERE published_at IS NOT NULL)::bigint AS published, \
               COALESCE(SUM(attempts), 0)::bigint AS total_attempts, \
               COALESCE(MAX(CASE WHEN published_at IS NULL \
                   THEN GREATEST($3::bigint - occurred_at_ms, 0) END), 0)::bigint AS oldest_age_ms, \
               COUNT(DISTINCT tenant_id) FILTER (WHERE published_at IS NULL)::bigint AS pending_tenants \
             FROM scale_partitioned_event_log \
             WHERE cell_id = $1 AND partition_id = $2",
        )
        .bind::<Text, _>(cell_id)
        .bind::<Integer, _>(i32::try_from(partition_id).unwrap_or(i32::MAX))
        .bind::<BigInt, _>(now_ms)
        .get_result::<MetricRow>(&mut conn)
        .map_err(|error| format!("partitioned outbox metrics failed: {error}"))?;
        Ok(PartitionMetrics {
            cell_id: cell_id.to_string(),
            partition_id,
            pending: usize::try_from(row.pending).unwrap_or(0),
            published: usize::try_from(row.published).unwrap_or(0),
            total_attempts: u64::try_from(row.total_attempts).unwrap_or(0),
            oldest_pending_age_ms: Some(row.oldest_age_ms),
            pending_tenants: usize::try_from(row.pending_tenants).unwrap_or(0),
        })
    }

    pub fn replay_cursor(
        &self,
        cell_id: &str,
        partition_id: u32,
        stream: &StreamKey,
        after_sequence: u64,
        limit: usize,
        authorized: bool,
    ) -> Result<ReplayPage, ReplayError> {
        self.replay(
            cell_id,
            partition_id,
            authorized,
            &ReplayRequest {
                stream: stream.clone(),
                after_sequence,
                limit,
            },
            1_000,
        )
    }
}
