//! Durable claims for the ZIP migration worker. All writers lock the scoped job
//! row first. An unconfirmed claim survives interruption and is never replayed.

use chrono::Utc;
use diesel::{prelude::*, sql_types::{Array, Jsonb, Text, Timestamptz, Uuid as DbUuid}};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    bundle::ItemStatus,
    engine::{Job, JobState},
    plan::{DryRunPlan, ItemReport},
    scope::TenantScope,
};

#[derive(Debug)]
pub(super) enum WorkerError {
    Missing,
    Conflict,
    Database(diesel::result::Error),
    Json(serde_json::Error),
}

impl From<diesel::result::Error> for WorkerError {
    fn from(error: diesel::result::Error) -> Self { Self::Database(error) }
}

impl From<serde_json::Error> for WorkerError {
    fn from(error: serde_json::Error) -> Self { Self::Json(error) }
}

type Result<T> = std::result::Result<T, WorkerError>;

#[derive(QueryableByName)]
struct Payload {
    #[diesel(sql_type = Jsonb)]
    payload: Value,
}

pub(super) fn create(
    conn: &mut PgConnection, job: &Job, plan: &DryRunPlan,
) -> Result<()> {
    conn.transaction(|conn| {
        diesel::sql_query(
            "INSERT INTO migration_jobs (id, org_id, branch_id, payload) VALUES ($1,$2,$3,$4)",
        )
        .bind::<DbUuid, _>(job.id)
        .bind::<DbUuid, _>(job.org_id)
        .bind::<DbUuid, _>(job.branch_id)
        .bind::<Jsonb, _>(serde_json::to_value(job)?)
        .execute(conn)?;
        for item in &plan.items {
            let status = match item.status {
                ItemStatus::New => "pending",
                ItemStatus::Duplicate => "skipped",
                _ => "error",
            };
            diesel::sql_query(
                "INSERT INTO migration_items (job_id, surface, source_id, payload)
                 VALUES ($1,$2,$3,$4)",
            )
            .bind::<DbUuid, _>(job.id)
            .bind::<Text, _>(item.kind.as_str())
            .bind::<Text, _>(&item.source_key)
            .bind::<Jsonb, _>(json!({
                "status": status, "fingerprint": &item.fingerprint,
                "bytes": item.bytes, "reason": item.reason_code
            }))
            .execute(conn)?;
        }
        Ok(())
    })
}

pub(super) fn update<T>(
    conn: &mut PgConnection,
    scope: &TenantScope,
    id: Uuid,
    action: impl FnOnce(&mut PgConnection, &mut Job) -> Result<T>,
) -> Result<T> {
    conn.transaction(|conn| {
        let row = diesel::sql_query(
            "SELECT payload FROM migration_jobs
             WHERE id=$1 AND org_id=$2 AND branch_id=$3 FOR UPDATE",
        )
        .bind::<DbUuid, _>(id)
        .bind::<DbUuid, _>(scope.org_id)
        .bind::<DbUuid, _>(scope.branch_id)
        .get_result::<Payload>(conn)
        .optional()?
        .ok_or(WorkerError::Missing)?;
        let mut job: Job = serde_json::from_value(row.payload)?;
        if !job.bundle_run.as_ref().is_some_and(|run| run.bot_id == scope.bot_id) {
            return Err(WorkerError::Missing);
        }
        let result = action(conn, &mut job)?;
        job.updated_at = Utc::now();
        diesel::sql_query("UPDATE migration_jobs SET payload=$2, updated_at=$3 WHERE id=$1")
            .bind::<DbUuid, _>(id)
            .bind::<Jsonb, _>(serde_json::to_value(&job)?)
            .bind::<Timestamptz, _>(job.updated_at)
            .execute(conn)?;
        Ok(result)
    })
}

pub(super) fn has_pending(
    conn: &mut PgConnection, id: Uuid, item: &ItemReport,
) -> Result<bool> {
    let row = diesel::sql_query(
        "SELECT payload FROM migration_items WHERE job_id=$1 AND surface=$2 AND source_id=$3",
    )
    .bind::<DbUuid, _>(id)
    .bind::<Text, _>(item.kind.as_str())
    .bind::<Text, _>(&item.source_key)
    .get_result::<Payload>(conn)
    .optional()?;
    let Some(row) = row else { return Err(WorkerError::Conflict); };
    if row.payload["fingerprint"].as_str() != Some(item.fingerprint.as_str()) {
        return Err(WorkerError::Conflict);
    }
    Ok(row.payload["status"].as_str() == Some("pending"))
}

pub(super) fn finish(
    conn: &mut PgConnection, job: &mut Job, item: &ItemReport,
    status: &str, result: Value,
) -> Result<()> {
    diesel::sql_query(
        "UPDATE migration_items SET payload=payload || $4
         WHERE job_id=$1 AND surface=$2 AND source_id=$3",
    )
    .bind::<DbUuid, _>(job.id)
    .bind::<Text, _>(item.kind.as_str())
    .bind::<Text, _>(&item.source_key)
    .bind::<Jsonb, _>(json!({"status":status, "result":result}))
    .execute(conn)?;
    let at = Utc::now();
    let revision = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO migration_checkpoints (job_id, surface, payload, updated_at)
         VALUES ($1,$2,$3,$4) ON CONFLICT (job_id,surface)
         DO UPDATE SET payload=EXCLUDED.payload, updated_at=EXCLUDED.updated_at",
    )
    .bind::<DbUuid, _>(job.id)
    .bind::<Text, _>(item.kind.as_str())
    .bind::<Jsonb, _>(json!({"cursor":item.source_key, "revision":revision}))
    .bind::<Timestamptz, _>(at)
    .execute(conn)?;
    let run = job.bundle_run.as_mut().ok_or(WorkerError::Conflict)?;
    run.in_flight = None;
    run.checkpoint_revision = revision;
    job.counters.pending = job.counters.pending.saturating_sub(1);
    match status {
        "done" => {
            job.counters.done += 1;
            job.counters.bytes = job.counters.bytes.saturating_add(item.bytes);
        }
        "skipped" => job.counters.skipped += 1,
        _ => job.counters.errors += 1,
    }
    if job.state == JobState::PauseRequested {
        job.state = JobState::Paused;
    }
    Ok(())
}


/// Stage at most ten transactional failures for one retry. A Drive or tool
/// write may have partially reached its destination and stays for review.
pub(super) fn stage_retry(
    conn: &mut PgConnection, job: &mut Job, surfaces: &[String], revision: (Uuid, Uuid),
) -> Result<u64> {
    let run = job.bundle_run.as_mut().ok_or(WorkerError::Conflict)?;
    if revision != (run.checkpoint_revision, run.plan_revision)
        || run.in_flight.is_some()
        || !matches!(job.state, JobState::Paused | JobState::Done)
    {
        return Err(WorkerError::Conflict);
    }
    let count = diesel::sql_query(
        "WITH batch AS (
            SELECT surface,source_id FROM migration_items
            WHERE job_id=$1 AND surface IN ('conversation','memory') AND surface=ANY($2)
              AND payload->>'status'='error' AND payload #>> '{result,reason}'='store-failed'
              AND NOT (payload ? 'retry_staged')
            ORDER BY surface,source_id LIMIT 10
         )
         UPDATE migration_items item
         SET payload=item.payload || jsonb_build_object('status','pending','retry_staged',true)
         FROM batch WHERE item.job_id=$1 AND item.surface=batch.surface AND item.source_id=batch.source_id",
    )
    .bind::<DbUuid, _>(job.id)
    .bind::<Array<Text>, _>(surfaces)
    .execute(conn)? as u64;
    if count == 0 {
        return Err(WorkerError::Conflict);
    }
    job.counters.pending += count;
    job.counters.errors = job.counters.errors.saturating_sub(count);
    job.state = JobState::Paused;
    run.checkpoint_revision = Uuid::new_v4();
    Ok(count)
}
