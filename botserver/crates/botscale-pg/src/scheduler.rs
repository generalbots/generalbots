//! PostgreSQL leased, fenced job scheduler adapter (#4562/#4570).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use serde_json::Value;

use botcontracts::jobs::{JobRecord, JobState, Lease};

use crate::{begin, commit, pool_get, rollback, PgPool};

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct JobRow {
    #[diesel(sql_type = Text)]
    job_id: String,
    #[diesel(sql_type = Text)]
    tenant_id: String,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Text)]
    occurrence_key: String,
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = BigInt)]
    generation: i64,
    #[diesel(sql_type = Nullable<Text>)]
    lease_owner: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    lease_expires_at_ms: Option<i64>,
    #[diesel(sql_type = Integer)]
    attempts: i32,
    #[diesel(sql_type = Integer)]
    max_attempts: i32,
    #[diesel(sql_type = BigInt)]
    next_attempt_at_ms: i64,
    #[diesel(sql_type = Text)]
    idempotency_key: String,
    #[diesel(sql_type = Nullable<Text>)]
    outcome: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    result_ref: Option<String>,
    #[diesel(sql_type = Text)]
    payload: String,
}

const JOB_COLUMNS: &str = "job_id, tenant_id, role, occurrence_key, state, generation, \
     lease_owner, lease_expires_at_ms, attempts, max_attempts, next_attempt_at_ms, \
     idempotency_key, outcome, result_ref, payload::text AS payload";

fn parse_state(value: &str) -> JobState {
    match value {
        "running" => JobState::Running,
        "completed" => JobState::Completed,
        "failed" => JobState::Failed,
        "cancelled" => JobState::Cancelled,
        "outcome_unknown" => JobState::OutcomeUnknown,
        _ => JobState::Queued,
    }
}

fn state_text(state: JobState) -> &'static str {
    match state {
        JobState::Queued => "queued",
        JobState::Running => "running",
        JobState::Completed => "completed",
        JobState::Failed => "failed",
        JobState::Cancelled => "cancelled",
        JobState::OutcomeUnknown => "outcome_unknown",
    }
}

impl JobRow {
    fn into_claimed(self) -> Result<ClaimedJob, String> {
        let payload: Value = serde_json::from_str(&self.payload)
            .map_err(|error| format!("scale job payload json: {error}"))?;
        let generation = u64::try_from(self.generation).map_err(|_| "negative generation".to_string())?;
        let lease = match (self.lease_owner, self.lease_expires_at_ms) {
            (Some(owner), Some(expires_at_ms)) => Some(Lease {
                owner,
                generation,
                expires_at_ms,
            }),
            _ => None,
        };
        Ok(ClaimedJob {
            job: JobRecord {
                job_id: self.job_id,
                tenant_id: self.tenant_id,
                role: self.role,
                occurrence_key: self.occurrence_key,
                state: parse_state(&self.state),
                generation,
                lease,
                attempts: u32::try_from(self.attempts).unwrap_or(0),
                max_attempts: u32::try_from(self.max_attempts).unwrap_or(1),
                next_attempt_at_ms: self.next_attempt_at_ms,
                idempotency_key: self.idempotency_key,
                outcome: self.outcome,
                result_ref: self.result_ref,
            },
            payload,
        })
    }
}

#[derive(Debug, Clone)]
pub struct ClaimedJob {
    pub job: JobRecord,
    pub payload: Value,
}

#[derive(Clone)]
pub struct PgSchedulerStore {
    pool: PgPool,
}

impl PgSchedulerStore {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn enqueue(&self, job: &JobRecord, payload: Value) -> Result<String, String> {
        let mut conn = pool_get(&self.pool)?;
        let existing = diesel::sql_query(
            "INSERT INTO scale_jobs \
             (job_id, tenant_id, role, occurrence_key, state, generation, attempts, \
              max_attempts, next_attempt_at_ms, idempotency_key, payload) \
             VALUES ($1, $2, $3, $4, $5, 0, $6, $7, $8, $9, $10::jsonb) \
             ON CONFLICT (occurrence_key) DO NOTHING \
             RETURNING job_id",
        )
        .bind::<Text, _>(&job.job_id)
        .bind::<Text, _>(&job.tenant_id)
        .bind::<Text, _>(&job.role)
        .bind::<Text, _>(&job.occurrence_key)
        .bind::<Text, _>(state_text(job.state))
        .bind::<Integer, _>(i32::try_from(job.attempts).unwrap_or(0))
        .bind::<Integer, _>(i32::try_from(job.max_attempts).unwrap_or(1))
        .bind::<BigInt, _>(job.next_attempt_at_ms)
        .bind::<Text, _>(&job.idempotency_key)
        .bind::<Text, _>(payload.to_string())
        .get_result::<IdRow>(&mut conn);
        match existing {
            Ok(row) => Ok(row.job_id),
            Err(diesel::result::Error::NotFound) => diesel::sql_query(
                "SELECT job_id FROM scale_jobs WHERE occurrence_key = $1 LIMIT 1",
            )
            .bind::<Text, _>(&job.occurrence_key)
            .get_result::<IdRow>(&mut conn)
            .map(|row| row.job_id)
            .map_err(|error| format!("scale scheduler enqueue conflict lookup: {error}")),
            Err(error) => Err(format!("scale scheduler enqueue failed: {error}")),
        }
    }

    /// Atomically claim one due job with `FOR UPDATE SKIP LOCKED`, increment
    /// the monotonic generation fence and append an attempt record.
    pub fn claim(
        &self,
        owner: &str,
        role: &str,
        now_ms: i64,
        lease_ms: i64,
    ) -> Result<Option<ClaimedJob>, String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let lease_until = now_ms.saturating_add(lease_ms.max(1));
        let row = diesel::sql_query(format!(
            "WITH candidate(candidate_id) AS ( \
                 SELECT job_id FROM scale_jobs \
                 WHERE role = $2 AND state IN ('queued', 'failed') \
                   AND COALESCE(payload->>'coordinator_only', 'false') <> 'true' \
                   AND next_attempt_at_ms <= $3 AND attempts < max_attempts \
                 ORDER BY attempts ASC, created_at ASC \
                 FOR UPDATE SKIP LOCKED LIMIT 1 \
             ) \
             UPDATE scale_jobs j \
             SET state = 'running', generation = j.generation + 1, attempts = j.attempts + 1, \
                 lease_owner = $1, lease_expires_at_ms = $4, updated_at = NOW() \
             FROM candidate WHERE j.job_id = candidate.candidate_id \
             RETURNING {JOB_COLUMNS}"
        ))
        .bind::<Text, _>(owner)
        .bind::<Text, _>(role)
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(lease_until)
        .get_result::<JobRow>(&mut conn);
        let row = match row {
            Ok(row) => row,
            Err(diesel::result::Error::NotFound) => {
                commit(&mut conn)?;
                return Ok(None);
            }
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("scale scheduler claim failed: {error}"));
            }
        };
        let claimed = match row.into_claimed() {
            Ok(claimed) => claimed,
            Err(error) => {
                rollback(&mut conn);
                return Err(error);
            }
        };
        if let Err(error) = diesel::sql_query(
            "INSERT INTO scale_job_attempts \
             (job_id, owner, generation, started_at_ms, status) \
             VALUES ($1, $2, $3, $4, 'running')",
        )
        .bind::<Text, _>(&claimed.job.job_id)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(claimed.job.generation).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        {
            rollback(&mut conn);
            return Err(format!("scale scheduler attempt insert failed: {error}"));
        }
        commit(&mut conn)?;
        Ok(Some(claimed))
    }

    /// Claim one due job for a specific host. Used by authenticated host
    /// agents so a host never leases another machine's command.
    pub fn claim_for_host(
        &self,
        owner: &str,
        role: &str,
        host_id: &str,
        now_ms: i64,
        lease_ms: i64,
    ) -> Result<Option<ClaimedJob>, String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let lease_until = now_ms.saturating_add(lease_ms.max(1));
        let row = diesel::sql_query(format!(
            "WITH candidate(candidate_id) AS ( \
                 SELECT job_id FROM scale_jobs \
                 WHERE role = $2 AND state IN ('queued', 'failed') \
                   AND payload->>'host_id' = $3 \
                   AND next_attempt_at_ms <= $4 AND attempts < max_attempts \
                 ORDER BY attempts ASC, created_at ASC \
                 FOR UPDATE SKIP LOCKED LIMIT 1 \
             ) \
             UPDATE scale_jobs j \
             SET state = 'running', generation = j.generation + 1, attempts = j.attempts + 1, \
                 lease_owner = $1, lease_expires_at_ms = $5, updated_at = NOW() \
             FROM candidate WHERE j.job_id = candidate.candidate_id \
             RETURNING {JOB_COLUMNS}"
        ))
        .bind::<Text, _>(owner)
        .bind::<Text, _>(role)
        .bind::<Text, _>(host_id)
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(lease_until)
        .get_result::<JobRow>(&mut conn);
        let row = match row {
            Ok(row) => row,
            Err(diesel::result::Error::NotFound) => {
                commit(&mut conn)?;
                return Ok(None);
            }
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("scale scheduler host claim failed: {error}"));
            }
        };
        let claimed = match row.into_claimed() {
            Ok(claimed) => claimed,
            Err(error) => {
                rollback(&mut conn);
                return Err(error);
            }
        };
        if let Err(error) = diesel::sql_query(
            "INSERT INTO scale_job_attempts \
             (job_id, owner, generation, started_at_ms, status) \
             VALUES ($1, $2, $3, $4, 'running')",
        )
        .bind::<Text, _>(&claimed.job.job_id)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(claimed.job.generation).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        {
            rollback(&mut conn);
            return Err(format!("scale scheduler host attempt insert failed: {error}"));
        }
        commit(&mut conn)?;
        Ok(Some(claimed))
    }

    /// Claim a specific enqueued occurrence by its deterministic key. Unlike
    /// `claim`, this never steals an unrelated due job; it is what makes a
    /// scheduled tick run on at most one replica. Returns `Ok(None)` when the
    /// occurrence was already claimed/completed or is not yet due.
    pub fn claim_occurrence(
        &self,
        occurrence_key: &str,
        owner: &str,
        role: &str,
        now_ms: i64,
        lease_ms: i64,
    ) -> Result<Option<ClaimedJob>, String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let lease_until = now_ms.saturating_add(lease_ms.max(1));
        let row = diesel::sql_query(format!(
            "WITH candidate(candidate_id) AS ( \
                 SELECT job_id FROM scale_jobs \
                 WHERE occurrence_key = $2 AND role = $3 \
                   AND state IN ('queued', 'failed') \
                   AND next_attempt_at_ms <= $4 AND attempts < max_attempts \
                 FOR UPDATE SKIP LOCKED LIMIT 1 \
             ) \
             UPDATE scale_jobs j \
             SET state = 'running', generation = j.generation + 1, attempts = j.attempts + 1, \
                 lease_owner = $1, lease_expires_at_ms = $5, updated_at = NOW() \
             FROM candidate WHERE j.job_id = candidate.candidate_id \
             RETURNING {JOB_COLUMNS}"
        ))
        .bind::<Text, _>(owner)
        .bind::<Text, _>(occurrence_key)
        .bind::<Text, _>(role)
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(lease_until)
        .get_result::<JobRow>(&mut conn);
        let row = match row {
            Ok(row) => row,
            Err(diesel::result::Error::NotFound) => {
                commit(&mut conn)?;
                return Ok(None);
            }
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("scale scheduler occurrence claim failed: {error}"));
            }
        };
        let claimed = match row.into_claimed() {
            Ok(claimed) => claimed,
            Err(error) => {
                rollback(&mut conn);
                return Err(error);
            }
        };
        if let Err(error) = diesel::sql_query(
            "INSERT INTO scale_job_attempts \
             (job_id, owner, generation, started_at_ms, status) \
             VALUES ($1, $2, $3, $4, 'running')",
        )
        .bind::<Text, _>(&claimed.job.job_id)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(claimed.job.generation).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        {
            rollback(&mut conn);
            return Err(format!("scale scheduler occurrence attempt insert failed: {error}"));
        }
        commit(&mut conn)?;
        Ok(Some(claimed))
    }

    pub fn renew(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        new_deadline_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_jobs \
             SET lease_expires_at_ms = $4, updated_at = NOW() \
             WHERE job_id = $1 AND state = 'running' AND lease_owner = $2 \
               AND generation = $3 AND lease_expires_at_ms < $4",
        )
        .bind::<Text, _>(job_id)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(0))
        .bind::<BigInt, _>(new_deadline_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale scheduler renew failed: {error}"))?;
        if updated == 1 {
            Ok(())
        } else {
            Err("stale lease owner, generation or non-advancing deadline".to_string())
        }
    }

    pub fn complete(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        result_ref: Option<String>,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let updated = diesel::sql_query(
            "UPDATE scale_jobs \
             SET state = 'completed', lease_owner = NULL, lease_expires_at_ms = NULL, \
                 result_ref = $4, updated_at = NOW() \
             WHERE job_id = $1 AND state = 'running' AND lease_owner = $2 AND generation = $3",
        )
        .bind::<Text, _>(job_id)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(0))
        .bind::<Nullable<Text>, _>(result_ref)
        .execute(&mut conn);
        match updated {
            Ok(1) => {}
            Ok(_) => {
                rollback(&mut conn);
                return Err("stale fence on completion".to_string());
            }
            Err(error) => {
                rollback(&mut conn);
                return Err(format!("scale scheduler complete failed: {error}"));
            }
        }
        if let Err(error) = diesel::sql_query(
            "UPDATE scale_job_attempts SET finished_at_ms = $3, status = 'completed' \
             WHERE job_id = $1 AND generation = $2 AND status = 'running'",
        )
        .bind::<Text, _>(job_id)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(0))
        .bind::<BigInt, _>(now_ms())
        .execute(&mut conn)
        {
            rollback(&mut conn);
            return Err(format!("scale scheduler complete attempt failed: {error}"));
        }
        commit(&mut conn)
    }

    pub fn fail(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        retryable: bool,
        now_ms: i64,
        backoff_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_jobs \
             SET state = CASE WHEN $4 AND attempts < max_attempts THEN 'queued' ELSE 'failed' END, \
                 lease_owner = NULL, lease_expires_at_ms = NULL, \
                 next_attempt_at_ms = CASE WHEN $4 AND attempts < max_attempts \
                     THEN $5::bigint + $6::bigint ELSE next_attempt_at_ms END, \
                 outcome = CASE WHEN $4 AND attempts < max_attempts THEN outcome ELSE 'terminal failure' END, \
                 updated_at = NOW() \
             WHERE job_id = $1 AND state = 'running' AND lease_owner = $2 AND generation = $3",
        )
        .bind::<Text, _>(job_id)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(0))
        .bind::<diesel::sql_types::Bool, _>(retryable)
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(backoff_ms.max(0))
        .execute(&mut conn)
        .map_err(|error| format!("scale scheduler fail failed: {error}"))?;
        if updated == 0 {
            return Err("stale fence on failure".to_string());
        }
        let _ = diesel::sql_query(
            "UPDATE scale_job_attempts SET finished_at_ms = $3, status = 'failed' \
             WHERE job_id = $1 AND generation = $2 AND status = 'running'",
        )
        .bind::<Text, _>(job_id)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn);
        Ok(())
    }

    pub fn mark_outcome_unknown(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        reason: &str,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        let updated = diesel::sql_query(
            "UPDATE scale_jobs \
             SET state = 'outcome_unknown', lease_owner = NULL, lease_expires_at_ms = NULL, \
                 outcome = $4, updated_at = NOW() \
             WHERE job_id = $1 AND state = 'running' AND lease_owner = $2 AND generation = $3",
        )
        .bind::<Text, _>(job_id)
        .bind::<Text, _>(owner)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(0))
        .bind::<Text, _>(reason)
        .execute(&mut conn)
        .map_err(|error| format!("scale scheduler outcome_unknown failed: {error}"))?;
        if updated == 0 {
            return Err("stale fence on outcome_unknown".to_string());
        }
        let _ = diesel::sql_query(
            "UPDATE scale_job_attempts SET finished_at_ms = $3, status = 'outcome_unknown' \
             WHERE job_id = $1 AND generation = $2 AND status = 'running'",
        )
        .bind::<Text, _>(job_id)
        .bind::<BigInt, _>(i64::try_from(generation).unwrap_or(0))
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn);
        Ok(())
    }

    /// Persist the durable output record for a completed job. Kept additive
    /// so jobs remain claimable/fenced even if result retention is pruned.
    pub fn record_result(
        &self,
        job_id: &str,
        role: &str,
        result_ref: &str,
        output: &Value,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "INSERT INTO scale_job_results \
             (job_id, role, result_ref, output, completed_at_ms) \
             VALUES ($1, $2, $3, $4::jsonb, $5) \
             ON CONFLICT (job_id) DO UPDATE SET \
               role = EXCLUDED.role, result_ref = EXCLUDED.result_ref, \
               output = EXCLUDED.output, completed_at_ms = EXCLUDED.completed_at_ms",
        )
        .bind::<Text, _>(job_id)
        .bind::<Text, _>(role)
        .bind::<Text, _>(result_ref)
        .bind::<Text, _>(output.to_string())
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|error| format!("scale scheduler result insert failed: {error}"))
    }

    #[must_use]
    pub fn job(&self, job_id: &str) -> Result<Option<ClaimedJob>, String> {
        let mut conn = pool_get(&self.pool)?;
        let result = diesel::sql_query(format!(
            "SELECT {JOB_COLUMNS} FROM scale_jobs WHERE job_id = $1"
        ))
        .bind::<Text, _>(job_id)
        .get_result::<JobRow>(&mut conn);
        match result {
            Ok(row) => Ok(Some(row.into_claimed()?)),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(error) => Err(format!("scale scheduler job lookup failed: {error}")),
        }
    }
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct IdRow {
    #[diesel(sql_type = Text)]
    job_id: String,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_text_round_trips_every_job_state() {
        for state in [
            JobState::Queued,
            JobState::Running,
            JobState::Completed,
            JobState::Failed,
            JobState::Cancelled,
            JobState::OutcomeUnknown,
        ] {
            assert_eq!(parse_state(state_text(state)), state);
        }
    }
}
