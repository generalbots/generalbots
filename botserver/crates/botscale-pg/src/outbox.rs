//! PostgreSQL transactional outbox and replay adapter (#4559).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use serde_json::Value;

use botcontracts::events::{
    EventEnvelope, ReplayError, ReplayPage, ReplayRequest, StreamKey, EVENT_SCHEMA_VERSION,
};
use botscale::outbox::RelayMetrics;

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
            .map_err(|error| format!("scale event payload json: {error}"))?;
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

const EVENT_COLUMNS: &str = "event_id, event_type, schema_version, tenant_id, stream_id, sequence, \
     occurred_at_ms, causation_id, correlation_id, idempotency_key, payload::text AS payload";

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
#[allow(dead_code)]
struct IdRow {
    #[diesel(sql_type = Text)]
    event_id: String,
}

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
    #[diesel(sql_type = Nullable<BigInt>)]
    oldest_age_ms: Option<i64>,
}

#[derive(Clone)]
pub struct PgOutboxLog {
    pool: PgPool,
}

impl PgOutboxLog {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Append one event atomically with a unique stream sequence. Existing
    /// event_id/idempotency keys are idempotent and return the stored event.
    pub fn append(&self, event: &EventEnvelope) -> Result<EventEnvelope, String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        match append_on_connection(&mut conn, event) {
            Ok(stored) => {
                commit(&mut conn)?;
                Ok(stored)
            }
            Err(error) => {
                rollback(&mut conn);
                Err(error)
            }
        }
    }

    /// Relay claim batch using `FOR UPDATE SKIP LOCKED` and recoverable claim
    /// expiry, so a crashed relay's events are recovered after the lease.
    pub fn claim_batch(
        &self,
        owner: &str,
        limit: usize,
        claim_ttl_ms: i64,
    ) -> Result<Vec<EventEnvelope>, String> {
        let mut conn = pool_get(&self.pool)?;
        let ttl = claim_ttl_ms.max(1);
        let rows = diesel::sql_query(
            "WITH claimed AS ( \
                 SELECT event_id FROM scale_event_log \
                 WHERE published_at IS NULL \
                   AND (claim_expires_at IS NULL OR claim_expires_at < NOW() OR claim_owner = $1) \
                   AND (next_attempt_at IS NULL OR next_attempt_at <= NOW()) \
                 ORDER BY occurred_at_ms ASC \
                 FOR UPDATE SKIP LOCKED LIMIT $2 \
             ) \
             UPDATE scale_event_log e \
             SET claim_owner = $1, \
                 claim_expires_at = NOW() + ($3::bigint * INTERVAL '1 millisecond'), \
                 attempts = e.attempts + 1 \
             FROM claimed \
             WHERE e.event_id = claimed.event_id \
             RETURNING e.event_id, e.event_type, e.schema_version, e.tenant_id, e.stream_id, \
                       e.sequence, e.occurred_at_ms, e.causation_id, e.correlation_id, \
                       e.idempotency_key, e.payload::text AS payload",
        )
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(limit.max(1)).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(ttl)
        .load::<EventRow>(&mut conn)
        .map_err(|error| format!("scale outbox claim failed: {error}"))?;
        rows.into_iter().map(EventRow::into_event).collect()
    }

    pub fn acknowledge(&self, event_id: &str) -> Result<bool, String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_event_log \
             SET published_at = NOW(), claim_owner = NULL, claim_expires_at = NULL, \
                 next_attempt_at = NULL \
             WHERE event_id = $1",
        )
        .bind::<Text, _>(event_id)
        .execute(&mut conn)
        .map_err(|error| format!("scale outbox acknowledge failed: {error}"))?;
        Ok(updated > 0)
    }

    pub fn fail_and_backoff(
        &self,
        event_id: &str,
        backoff_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "UPDATE scale_event_log \
             SET claim_owner = NULL, claim_expires_at = NULL, \
                 next_attempt_at = NOW() + ($2::bigint * INTERVAL '1 millisecond') \
             WHERE event_id = $1",
        )
        .bind::<Text, _>(event_id)
        .bind::<BigInt, _>(backoff_ms.max(0))
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|error| format!("scale outbox backoff failed: {error}"))
    }

    /// Authorized replay by stream and last acknowledged sequence. Retention
    /// gaps return CursorExpired before any event content is disclosed.
    pub fn replay(
        &self,
        authorized: bool,
        request: &ReplayRequest,
        max_page: usize,
    ) -> Result<ReplayPage, ReplayError> {
        if !authorized || !request.stream.valid() {
            return Err(ReplayError::Forbidden);
        }
        if request.limit == 0 {
            return Err(ReplayError::InvalidLimit);
        }
        let bounded = request.bounded(max_page);
        let mut conn = pool_get(&self.pool).map_err(|_| ReplayError::Forbidden)?;
        let oldest = diesel::sql_query(
            "SELECT COALESCE(MIN(sequence), 0)::bigint AS oldest \
             FROM scale_event_log WHERE tenant_id = $1 AND stream_id = $2",
        )
        .bind::<Text, _>(&bounded.stream.tenant_id)
        .bind::<Text, _>(&bounded.stream.stream_id)
        .get_result::<OldestRow>(&mut conn)
        .map_err(|_| ReplayError::Forbidden)?
        .oldest;
        let oldest_available = u64::try_from(oldest).unwrap_or(0);
        if oldest_available > 0
            && bounded.after_sequence.saturating_add(1) < oldest_available
        {
            return Err(ReplayError::CursorExpired { oldest_available });
        }
        let limit_i64 = i64::try_from(bounded.limit).unwrap_or(i64::MAX);
        let rows = diesel::sql_query(format!(
            "SELECT {EVENT_COLUMNS} FROM scale_event_log \
             WHERE tenant_id = $1 AND stream_id = $2 AND sequence > $3 \
             ORDER BY sequence ASC LIMIT $4"
        ))
        .bind::<Text, _>(&bounded.stream.tenant_id)
        .bind::<Text, _>(&bounded.stream.stream_id)
        .bind::<BigInt, _>(i64::try_from(bounded.after_sequence).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(limit_i64)
        .load::<EventRow>(&mut conn)
        .map_err(|_| ReplayError::Forbidden)?;
        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            events.push(row.into_event().map_err(|_| ReplayError::Forbidden)?);
        }
        let next_sequence = events
            .last()
            .map(|event| event.sequence)
            .unwrap_or(bounded.after_sequence);
        let has_more = bounded.limit < usize::try_from(limit_i64).unwrap_or(usize::MAX)
            && self
                .has_more(&mut conn, &bounded.stream, next_sequence)
                .unwrap_or(false);
        Ok(ReplayPage {
            stream: bounded.stream,
            after_sequence: bounded.after_sequence,
            events,
            next_sequence,
            has_more,
            snapshot_required: false,
        })
    }

    fn has_more(
        &self,
        conn: &mut PgConnection,
        stream: &StreamKey,
        after_sequence: u64,
    ) -> Result<bool, String> {
        #[derive(QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct ExistsRow {
            #[diesel(sql_type = BigInt)]
            found: i64,
        }
        let row = diesel::sql_query(
            "SELECT COUNT(*)::bigint AS found FROM scale_event_log \
             WHERE tenant_id = $1 AND stream_id = $2 AND sequence > $3",
        )
        .bind::<Text, _>(&stream.tenant_id)
        .bind::<Text, _>(&stream.stream_id)
        .bind::<BigInt, _>(i64::try_from(after_sequence).unwrap_or(i64::MAX))
        .get_result::<ExistsRow>(conn)
        .map_err(|error| format!("scale outbox exists failed: {error}"))?;
        Ok(row.found > 0)
    }

    pub fn metrics(&self) -> Result<RelayMetrics, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(
            "SELECT \
               COUNT(*) FILTER (WHERE published_at IS NULL)::bigint AS pending, \
               COUNT(*) FILTER (WHERE published_at IS NOT NULL)::bigint AS published, \
               COALESCE(SUM(attempts), 0)::bigint AS total_attempts, \
               MAX(CASE WHEN published_at IS NULL THEN \
                   (EXTRACT(EPOCH FROM (NOW() - to_timestamp(occurred_at_ms / 1000.0))) * 1000)::bigint \
               END) AS oldest_age_ms \
             FROM scale_event_log",
        )
        .get_result::<MetricRow>(&mut conn)
        .map_err(|error| format!("scale outbox metrics failed: {error}"))?;
        Ok(RelayMetrics {
            pending: usize::try_from(row.pending).unwrap_or(0),
            published: usize::try_from(row.published).unwrap_or(0),
            total_attempts: u64::try_from(row.total_attempts).unwrap_or(0),
            oldest_pending_age_ms: row.oldest_age_ms,
        })
    }
}

/// Append inside an existing PostgreSQL transaction. The caller owns
/// BEGIN/COMMIT/ROLLBACK so business rows and this event commit together.
pub fn append_on_connection(
    conn: &mut PgConnection,
    event: &EventEnvelope,
) -> Result<EventEnvelope, String> {
    event.validate()?;
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1)::bigint)")
        .bind::<Text, _>(format!("{}:{}", event.tenant_id, event.stream_id))
        .execute(conn)
        .map_err(|error| format!("scale outbox lock failed: {error}"))?;
    let idem = event.idempotency_key.clone().unwrap_or_default();
    let existing = diesel::sql_query(format!(
        "SELECT {EVENT_COLUMNS} FROM scale_event_log \
         WHERE event_id = $1 OR (tenant_id = $2 AND stream_id = $3 \
             AND idempotency_key IS NOT NULL AND idempotency_key = $4) \
         LIMIT 1"
    ))
    .bind::<Text, _>(&event.event_id)
    .bind::<Text, _>(&event.tenant_id)
    .bind::<Text, _>(&event.stream_id)
    .bind::<Text, _>(&idem)
    .get_result::<EventRow>(conn);
    match existing {
        Ok(row) => return row.into_event(),
        Err(diesel::result::Error::NotFound) => {}
        Err(error) => return Err(format!("scale outbox idempotency lookup failed: {error}")),
    }
    let next_seq = diesel::sql_query(
        "SELECT (COALESCE(MAX(sequence), 0) + 1)::bigint AS next_seq \
         FROM scale_event_log WHERE tenant_id = $1 AND stream_id = $2",
    )
    .bind::<Text, _>(&event.tenant_id)
    .bind::<Text, _>(&event.stream_id)
    .get_result::<SeqRow>(conn)
    .map_err(|error| format!("scale outbox sequence failed: {error}"))?
    .next_seq;
    let inserted = diesel::sql_query(
        "INSERT INTO scale_event_log \
         (event_id, event_type, schema_version, tenant_id, stream_id, sequence, \
          occurred_at_ms, causation_id, correlation_id, idempotency_key, payload) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::jsonb) \
         RETURNING event_id, event_type, schema_version, tenant_id, stream_id, sequence, \
                   occurred_at_ms, causation_id, correlation_id, idempotency_key, \
                   payload::text AS payload",
    )
    .bind::<Text, _>(&event.event_id)
    .bind::<Text, _>(&event.event_type)
    .bind::<Integer, _>(i32::try_from(event.schema_version).unwrap_or(1))
    .bind::<Text, _>(&event.tenant_id)
    .bind::<Text, _>(&event.stream_id)
    .bind::<BigInt, _>(next_seq)
    .bind::<BigInt, _>(event.occurred_at_ms)
    .bind::<Nullable<Text>, _>(event.causation_id.clone())
    .bind::<Nullable<Text>, _>(event.correlation_id.clone())
    .bind::<Nullable<Text>, _>(if idem.is_empty() {
        None
    } else {
        event.idempotency_key.clone()
    })
    .bind::<Text, _>(event.payload.to_string())
    .get_result::<EventRow>(conn)
    .map_err(|error| format!("scale outbox insert failed: {error}"))?;
    inserted.into_event()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_row_and_event_conversion_are_typed() {
        let row = EventRow {
            event_id: "e1".to_string(),
            event_type: "chat.done".to_string(),
            schema_version: 1,
            tenant_id: "t1".to_string(),
            stream_id: "s1".to_string(),
            sequence: 2,
            occurred_at_ms: 100,
            causation_id: None,
            correlation_id: None,
            idempotency_key: Some("k".to_string()),
            payload: "{\"ok\":true}".to_string(),
        };
        let event = row.into_event().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(event.sequence, 2);
        let _id = IdRow {
            event_id: "e1".to_string(),
        };
        let _oldest = OldestRow { oldest: 0 };
    }
}
