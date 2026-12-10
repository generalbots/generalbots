//! Persistence for Google Drive transfers (#3142): one row per job, one row per
//! imported remote item.
//!
//! Two tables, created with the same `CREATE TABLE IF NOT EXISTS` pattern as
//! [`super::db`] so a fresh deployment needs no migration for a feature the
//! external-drive module already owns:
//!
//! * `external_drive_transfers` — the job, its counters, its typed error and
//!   the per-item report the UI polls;
//! * `external_drive_imports` — the idempotency ledger. It is unique on
//!   (branch, provider, remote id, destination bucket), so importing the same
//!   Drive file twice — even after a rename elsewhere — writes one GB object.
//!
//! Every query is bounded by `branch_id`, the same tenant rule as the mirrored
//! listing and the connection rows.

use chrono::{DateTime, Utc};
use diesel::sql_types::{
    BigInt, Bool, Integer, Jsonb, Nullable, Text, Timestamptz, Uuid as DieselUuid,
};
use diesel::{OptionalExtension, RunQueryDsl};
use serde_json::Value;
use uuid::Uuid;

/// Create the transfer tables and indexes when missing.
pub fn ensure_schema(conn: &mut diesel::PgConnection) -> Result<(), String> {
    for stmt in [
        "CREATE TABLE IF NOT EXISTS external_drive_transfers (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            provider TEXT NOT NULL,
            direction TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'running',
            source TEXT NOT NULL DEFAULT '',
            destination TEXT NOT NULL DEFAULT '',
            total_items BIGINT NOT NULL DEFAULT 0,
            processed_items BIGINT NOT NULL DEFAULT 0,
            imported_items BIGINT NOT NULL DEFAULT 0,
            skipped_items BIGINT NOT NULL DEFAULT 0,
            failed_items BIGINT NOT NULL DEFAULT 0,
            bytes BIGINT NOT NULL DEFAULT 0,
            error_code TEXT,
            error_message TEXT,
            conflict JSONB,
            report JSONB NOT NULL DEFAULT '[]'::jsonb,
            schedule TEXT,
            next_run_at TIMESTAMPTZ,
            paused_reason TEXT,
            params JSONB NOT NULL DEFAULT '{}'::jsonb,
            cursor JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_by UUID,
            attempts INTEGER NOT NULL DEFAULT 0,
            max_attempts INTEGER NOT NULL DEFAULT 3,
            dead_letter BOOLEAN NOT NULL DEFAULT FALSE,
            last_run_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
        "CREATE INDEX IF NOT EXISTS idx_external_transfers_branch
            ON external_drive_transfers (branch_id, created_at DESC)",
        // #3142 — idempotent import. The remote id, not the name or path, is
        // the identity of what was already brought over.
        "CREATE TABLE IF NOT EXISTS external_drive_imports (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            branch_id UUID NOT NULL,
            provider TEXT NOT NULL,
            remote_id TEXT NOT NULL,
            destination_bucket TEXT NOT NULL,
            destination_key TEXT NOT NULL,
            size_bytes BIGINT NOT NULL DEFAULT 0,
            imported_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            UNIQUE (branch_id, provider, remote_id, destination_bucket)
        )",
        // #3144 — the version a list row had when it was last written, so a
        // second export can use it as the conflict guard.
        "ALTER TABLE external_drive_imports
            ADD COLUMN IF NOT EXISTS remote_version TEXT",
        // #3145 — the one-way bridge job layer: schedule, control state,
        // retry budget, persisted request parameters and a checkpoint marker.
        "ALTER TABLE external_drive_transfers ADD COLUMN IF NOT EXISTS schedule TEXT",
        "ALTER TABLE external_drive_transfers ADD COLUMN IF NOT EXISTS next_run_at TIMESTAMPTZ",
        "ALTER TABLE external_drive_transfers ADD COLUMN IF NOT EXISTS paused_reason TEXT",
        "ALTER TABLE external_drive_transfers
            ADD COLUMN IF NOT EXISTS params JSONB NOT NULL DEFAULT '{}'::jsonb",
        "ALTER TABLE external_drive_transfers
            ADD COLUMN IF NOT EXISTS cursor JSONB NOT NULL DEFAULT '{}'::jsonb",
        "ALTER TABLE external_drive_transfers ADD COLUMN IF NOT EXISTS created_by UUID",
        "ALTER TABLE external_drive_transfers
            ADD COLUMN IF NOT EXISTS attempts INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE external_drive_transfers
            ADD COLUMN IF NOT EXISTS max_attempts INTEGER NOT NULL DEFAULT 3",
        "ALTER TABLE external_drive_transfers
            ADD COLUMN IF NOT EXISTS dead_letter BOOLEAN NOT NULL DEFAULT FALSE",
        "ALTER TABLE external_drive_transfers ADD COLUMN IF NOT EXISTS last_run_at TIMESTAMPTZ",
        "CREATE INDEX IF NOT EXISTS idx_external_transfers_due
            ON external_drive_transfers (next_run_at) WHERE next_run_at IS NOT NULL",
        // #3145 — every run and every control action leaves one immutable
        // row: actor, action, outcome and counts/destination only. Never a
        // file name, row value or provider payload.
        "CREATE TABLE IF NOT EXISTS external_drive_transfer_audit (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            job_id UUID NOT NULL,
            branch_id UUID NOT NULL,
            provider TEXT NOT NULL DEFAULT '',
            direction TEXT NOT NULL DEFAULT '',
            action TEXT NOT NULL,
            outcome TEXT NOT NULL DEFAULT 'ok',
            actor_user_id UUID,
            destination TEXT,
            counts JSONB NOT NULL DEFAULT '{}'::jsonb,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
        "CREATE INDEX IF NOT EXISTS idx_external_transfer_audit_job
            ON external_drive_transfer_audit (branch_id, job_id, created_at DESC)",
    ] {
        diesel::sql_query(stmt)
            .execute(conn)
            .map_err(|e| format!("external transfer schema: {e}"))?;
    }
    Ok(())
}

/// One transfer job as stored.
#[derive(Debug, Clone, diesel::QueryableByName)]
pub struct TransferJob {
    /// Job id, also the poll key.
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    /// Owning branch.
    #[diesel(sql_type = DieselUuid)]
    pub branch_id: Uuid,
    /// Provider slug.
    #[diesel(sql_type = Text)]
    pub provider: String,
    /// `import` or `export`.
    #[diesel(sql_type = Text)]
    pub direction: String,
    /// `running` | `completed` | `partial` | `conflict` | `failed`.
    #[diesel(sql_type = Text)]
    pub status: String,
    /// Remote id (import) or `bucket:key` (export).
    #[diesel(sql_type = Text)]
    pub source: String,
    /// Destination bucket or Drive folder id.
    #[diesel(sql_type = Text)]
    pub destination: String,
    /// Items the job plans to touch.
    #[diesel(sql_type = BigInt)]
    pub total_items: i64,
    /// Items examined so far.
    #[diesel(sql_type = BigInt)]
    pub processed_items: i64,
    /// Items written.
    #[diesel(sql_type = BigInt)]
    pub imported_items: i64,
    /// Items skipped (duplicate or policy).
    #[diesel(sql_type = BigInt)]
    pub skipped_items: i64,
    /// Items that failed.
    #[diesel(sql_type = BigInt)]
    pub failed_items: i64,
    /// Bytes transferred.
    #[diesel(sql_type = BigInt)]
    pub bytes: i64,
    /// Typed failure code, when the job failed.
    #[diesel(sql_type = Nullable<Text>)]
    pub error_code: Option<String>,
    /// Generic failure message; never provider text.
    #[diesel(sql_type = Nullable<Text>)]
    pub error_message: Option<String>,
    /// Both versions of a conflicting export.
    #[diesel(sql_type = Nullable<Jsonb>)]
    pub conflict: Option<Value>,
    /// Per-item results (ids and status only).
    #[diesel(sql_type = Jsonb)]
    pub report: Value,
    /// Recurring cron expression or `once:<RFC3339>`, when this row is a
    /// schedule template.
    #[diesel(sql_type = Nullable<Text>)]
    pub schedule: Option<String>,
    /// Next time the scheduler should fire this job or template.
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub next_run_at: Option<DateTime<Utc>>,
    /// Why the job is paused (`user`, `connection_revoked`).
    #[diesel(sql_type = Nullable<Text>)]
    pub paused_reason: Option<String>,
    /// The validated request body, replayed by resume and the scheduler.
    #[diesel(sql_type = Jsonb)]
    pub params: Value,
    /// Opaque checkpoint marker (provider cursor / last processed key).
    #[diesel(sql_type = Jsonb)]
    pub cursor: Value,
    /// User who created the job, when known.
    #[diesel(sql_type = Nullable<DieselUuid>)]
    pub created_by: Option<Uuid>,
    /// Attempts started so far.
    #[diesel(sql_type = Integer)]
    pub attempts: i32,
    /// Bounded retry budget.
    #[diesel(sql_type = Integer)]
    pub max_attempts: i32,
    /// True once the retry budget is exhausted.
    #[diesel(sql_type = Bool)]
    pub dead_letter: bool,
    /// When the last attempt started.
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub last_run_at: Option<DateTime<Utc>>,
    /// When the job was created.
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    /// Last progress write.
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

const JOB_COLUMNS: &str = "id, branch_id, provider, direction, status, source, destination, \
     total_items, processed_items, imported_items, skipped_items, failed_items, bytes, \
     error_code, error_message, conflict, report, schedule, next_run_at, paused_reason, \
     params, cursor, created_by, attempts, max_attempts, dead_letter, last_run_at, \
     created_at, updated_at";

/// Insert a running job and return its id.
pub fn create_job(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    direction: &str,
    source: &str,
    destination: &str,
) -> Result<Uuid, String> {
    create_job_ext(
        conn,
        branch_id,
        provider,
        direction,
        source,
        destination,
        None,
        &Value::Object(Default::default()),
        None,
    )
}

/// Insert a job with its schedule, replayable parameters and creator.
///
/// A row with a schedule is a **template**: it stays in `scheduled` state and
/// the scheduler clones a fresh run for each firing, so the template's counters
/// and report are never overwritten.
#[allow(clippy::too_many_arguments)]
pub fn create_job_ext(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    direction: &str,
    source: &str,
    destination: &str,
    schedule: Option<&str>,
    params: &Value,
    created_by: Option<Uuid>,
) -> Result<Uuid, String> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    let status = if schedule.is_some() {
        "scheduled"
    } else {
        "running"
    };
    let row: Row = diesel::sql_query(
        "INSERT INTO external_drive_transfers
            (branch_id, provider, direction, status, source, destination, report,
             schedule, params, created_by, attempts)
         VALUES ($1, $2, $3, $4, $5, $6, '[]'::jsonb, $7, $8, $9,
                 CASE WHEN $7::text IS NULL THEN 1 ELSE 0 END)
         RETURNING id",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(direction)
    .bind::<Text, _>(status)
    .bind::<Text, _>(source)
    .bind::<Text, _>(destination)
    .bind::<Nullable<Text>, _>(schedule)
    .bind::<Jsonb, _>(params)
    .bind::<Nullable<DieselUuid>, _>(created_by)
    .get_result(conn)
    .map_err(|e| format!("create transfer job: {e}"))?;
    let action = if schedule.is_some() {
        "job.scheduled"
    } else {
        "run.started"
    };
    let _ = record_lifecycle_audit(conn, row.id, action, "ok", created_by, &Value::Null);
    Ok(row.id)
}

/// Append an audit row for a lifecycle transition, reading the job row so the
/// provider, direction, destination and counts always match what was stored.
fn record_lifecycle_audit(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
    action: &str,
    outcome: &str,
    actor_user_id: Option<Uuid>,
    metadata: &Value,
) -> Result<(), String> {
    let metadata = if metadata.is_null() {
        Value::Object(Default::default())
    } else {
        metadata.clone()
    };
    diesel::sql_query(
        "INSERT INTO external_drive_transfer_audit
            (job_id, branch_id, provider, direction, action, outcome, actor_user_id,
             destination, counts, metadata)
         SELECT id, branch_id, provider, direction, $2, $3, $4, destination,
                jsonb_build_object(
                    'processed', processed_items, 'imported', imported_items,
                    'skipped', skipped_items, 'failed', failed_items, 'bytes', bytes,
                    'attempt', attempts),
                $5
         FROM external_drive_transfers WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<Text, _>(action)
    .bind::<Text, _>(outcome)
    .bind::<Nullable<DieselUuid>, _>(actor_user_id)
    .bind::<Jsonb, _>(&metadata)
    .execute(conn)
    .map_err(|e| format!("record transfer audit: {e}"))?;
    Ok(())
}

/// Replace the replayable request body of a job.
pub fn set_params(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
    params: &Value,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE external_drive_transfers SET params = $2, updated_at = NOW() WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<Jsonb, _>(params)
    .execute(conn)
    .map_err(|e| format!("set transfer params: {e}"))?;
    Ok(())
}

/// Store the next firing time of a schedule template.
pub fn set_next_run(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
    next_run_at: Option<DateTime<Utc>>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE external_drive_transfers SET next_run_at = $2, updated_at = NOW() WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<Nullable<Timestamptz>, _>(next_run_at)
    .execute(conn)
    .map_err(|e| format!("set transfer next run: {e}"))?;
    Ok(())
}

/// Set the planned item count once the tree is known.
pub fn set_total(conn: &mut diesel::PgConnection, job_id: Uuid, total: i64) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE external_drive_transfers SET total_items = $2, updated_at = NOW() WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<BigInt, _>(total)
    .execute(conn)
    .map_err(|e| format!("set transfer total: {e}"))?;
    Ok(())
}

/// Progress counters for one write. Kept as a struct so the SQL call stays a
/// plain function rather than a many-argument one.
#[derive(Debug, Clone, Copy)]
pub struct Progress<'a> {
    /// Items examined so far.
    pub processed: i64,
    /// Items written.
    pub imported: i64,
    /// Items skipped.
    pub skipped: i64,
    /// Items that failed.
    pub failed: i64,
    /// Bytes transferred.
    pub bytes: i64,
    /// Per-item results.
    pub report: &'a Value,
}

/// Write progress counters and the current report.
pub fn update_progress(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
    progress: Progress<'_>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE external_drive_transfers SET
            processed_items = $2, imported_items = $3, skipped_items = $4,
            failed_items = $5, bytes = $6, report = $7, updated_at = NOW()
         WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<BigInt, _>(progress.processed)
    .bind::<BigInt, _>(progress.imported)
    .bind::<BigInt, _>(progress.skipped)
    .bind::<BigInt, _>(progress.failed)
    .bind::<BigInt, _>(progress.bytes)
    .bind::<Jsonb, _>(progress.report)
    .execute(conn)
    .map_err(|e| format!("update transfer progress: {e}"))?;
    Ok(())
}

/// Close a job with its final status, typed error and optional conflict.
///
/// A control action (pause/cancel) that landed first wins: this never turns a
/// `paused` or `cancelled` row back into a completed one.
pub fn finish_job(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
    status: &str,
    error: Option<(&str, &str)>,
    conflict: Option<&Value>,
    report: &Value,
) -> Result<(), String> {
    let (error_code, error_message) = match error {
        Some((code, message)) => (Some(code), Some(message)),
        None => (None, None),
    };
    let retry = status == "failed" && !matches!(
        error_code,
        Some("invalid_request") | Some("path_refused") | Some("too_large")
    );
    diesel::sql_query(
        "UPDATE external_drive_transfers SET
            status = CASE WHEN $3 IN ('not_connected', 'reconnect_required',
                                      'missing_write_scope')
                          THEN 'paused' ELSE $2 END,
            paused_reason = CASE WHEN $3 IN ('not_connected', 'reconnect_required',
                                             'missing_write_scope')
                                 THEN 'connection_revoked' ELSE paused_reason END,
            error_code = $3, error_message = $4, conflict = $5,
            report = $6,
            dead_letter = CASE
                WHEN $2 = 'failed' AND $7 AND attempts >= max_attempts THEN TRUE
                ELSE dead_letter END,
            next_run_at = CASE
                WHEN $2 = 'failed' AND $7 AND attempts < max_attempts
                    THEN NOW() + (attempts * INTERVAL '60 seconds')
                ELSE NULL END,
            updated_at = NOW()
         WHERE id = $1 AND status NOT IN ('paused', 'cancelled')",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<Text, _>(status)
    .bind::<Nullable<Text>, _>(error_code)
    .bind::<Nullable<Text>, _>(error_message)
    .bind::<Nullable<Jsonb>, _>(conflict)
    .bind::<Jsonb, _>(report)
    .bind::<Bool, _>(retry)
    .execute(conn)
    .map_err(|e| format!("finish transfer job: {e}"))?;
    let _ = record_run_audit(conn, job_id);
    Ok(())
}

/// Write the completion audit row for a run, using the persisted status (so a
/// pause or cancel that won the race is recorded as such).
fn record_run_audit(conn: &mut diesel::PgConnection, job_id: Uuid) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO external_drive_transfer_audit
            (job_id, branch_id, provider, direction, action, outcome, actor_user_id,
             destination, counts)
         SELECT id, branch_id, provider, direction, 'run.' || status, status, NULL,
                destination,
                jsonb_build_object(
                    'processed', processed_items, 'imported', imported_items,
                    'skipped', skipped_items, 'failed', failed_items, 'bytes', bytes,
                    'attempt', attempts)
         FROM external_drive_transfers WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .execute(conn)
    .map_err(|e| format!("record transfer audit: {e}"))?;
    Ok(())
}

/// Load one job inside the caller's branch.
pub fn get_job(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    job_id: Uuid,
) -> Result<Option<TransferJob>, String> {
    diesel::sql_query(format!(
        "SELECT {JOB_COLUMNS} FROM external_drive_transfers
         WHERE branch_id = $1 AND id = $2"
    ))
    .bind::<DieselUuid, _>(branch_id)
    .bind::<DieselUuid, _>(job_id)
    .get_result(conn)
    .optional()
    .map_err(|e| format!("get transfer job: {e}"))
}

/// Recent jobs for one branch, newest first.
pub fn list_jobs(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    limit: i64,
) -> Result<Vec<TransferJob>, String> {
    diesel::sql_query(format!(
        "SELECT {JOB_COLUMNS} FROM external_drive_transfers
         WHERE branch_id = $1 ORDER BY created_at DESC LIMIT $2"
    ))
    .bind::<DieselUuid, _>(branch_id)
    .bind::<BigInt, _>(limit.clamp(1, 100))
    .load(conn)
    .map_err(|e| format!("list transfer jobs: {e}"))
}

/// Jobs whose bounded retry budget is exhausted (`failed` and `dead_letter`).
pub fn list_dead_letter(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    limit: i64,
) -> Result<Vec<TransferJob>, String> {
    diesel::sql_query(format!(
        "SELECT {JOB_COLUMNS} FROM external_drive_transfers
         WHERE branch_id = $1 AND dead_letter = TRUE
         ORDER BY updated_at DESC LIMIT $2"
    ))
    .bind::<DieselUuid, _>(branch_id)
    .bind::<BigInt, _>(limit.clamp(1, 100))
    .load(conn)
    .map_err(|e| format!("list dead-letter jobs: {e}"))
}

/// Schedule templates and failed runs that are due for one scheduler tick.
pub fn list_due(
    conn: &mut diesel::PgConnection,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<TransferJob>, String> {
    diesel::sql_query(format!(
        "SELECT {JOB_COLUMNS} FROM external_drive_transfers
         WHERE next_run_at IS NOT NULL AND next_run_at <= $1
           AND status IN ('scheduled', 'failed', 'partial', 'conflict')
         ORDER BY next_run_at ASC LIMIT $2"
    ))
    .bind::<Timestamptz, _>(now)
    .bind::<BigInt, _>(limit.clamp(1, 100))
    .load(conn)
    .map_err(|e| format!("list due transfer jobs: {e}"))
}

/// Mark one attempt as started and make it the visible running state.
pub fn begin_attempt(conn: &mut diesel::PgConnection, job_id: Uuid) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE external_drive_transfers SET
            status = 'running', attempts = attempts + 1, last_run_at = NOW(),
            dead_letter = FALSE, next_run_at = NULL, paused_reason = NULL,
            error_code = NULL, error_message = NULL, updated_at = NOW()
         WHERE id = $1 AND status NOT IN ('paused', 'cancelled')",
    )
    .bind::<DieselUuid, _>(job_id)
    .execute(conn)
    .map_err(|e| format!("begin transfer attempt: {e}"))?;
    let _ = record_lifecycle_audit(conn, job_id, "run.started", "running", None, &Value::Null);
    Ok(())
}

/// Move a job to a controlled state, returning false when the transition is
/// not allowed for its current status.
pub fn set_control(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    job_id: Uuid,
    from: &[&str],
    to: &str,
    paused_reason: Option<&str>,
) -> Result<bool, String> {
    if from.is_empty() {
        return Ok(false);
    }
    let sql = format!(
        "UPDATE external_drive_transfers SET status = '{to}', paused_reason = $1,
            updated_at = NOW()
         WHERE branch_id = $2 AND id = $3 AND status = ANY($4)"
    );
    // `to` comes from a closed set in [`super::transfer_control`]; the status
    // values compared against are bound as a text array, never interpolated.
    let values: Vec<String> = from.iter().map(|value| value.to_string()).collect();
    let changed = diesel::sql_query(sql)
        .bind::<Nullable<Text>, _>(paused_reason)
        .bind::<DieselUuid, _>(branch_id)
        .bind::<DieselUuid, _>(job_id)
        .bind::<diesel::sql_types::Array<Text>, _>(values)
        .execute(conn)
        .map_err(|e| format!("control transfer job: {e}"))?;
    Ok(changed > 0)
}

/// Pause every runnable job of a provider when the connection is revoked.
pub fn pause_provider_jobs(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    reason: &str,
) -> Result<u64, String> {
    diesel::sql_query(
        "UPDATE external_drive_transfers SET
            status = 'paused', paused_reason = $3, updated_at = NOW()
         WHERE branch_id = $1 AND provider = $2
           AND status IN ('queued', 'running', 'scheduled', 'failed')",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(reason)
    .execute(conn)
    .map_err(|e| format!("pause provider jobs: {e}"))
    .map(|count| count as u64)
}

/// Copy a schedule template into a fresh run row.
pub fn clone_scheduled_run(
    conn: &mut diesel::PgConnection,
    template: &TransferJob,
) -> Result<Uuid, String> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    let row: Row = diesel::sql_query(
        "INSERT INTO external_drive_transfers
            (branch_id, provider, direction, status, source, destination, report,
             params, cursor, created_by, attempts)
         VALUES ($1, $2, $3, 'running', $4, $5, '[]'::jsonb, $6, $7, $8, 1)
         RETURNING id",
    )
    .bind::<DieselUuid, _>(template.branch_id)
    .bind::<Text, _>(&template.provider)
    .bind::<Text, _>(&template.direction)
    .bind::<Text, _>(&template.source)
    .bind::<Text, _>(&template.destination)
    .bind::<Jsonb, _>(&template.params)
    .bind::<Jsonb, _>(&template.cursor)
    .bind::<Nullable<DieselUuid>, _>(template.created_by)
    .get_result(conn)
    .map_err(|e| format!("clone scheduled transfer: {e}"))?;
    Ok(row.id)
}

/// One audit row for an explicit control action.
pub fn record_audit(
    conn: &mut diesel::PgConnection,
    job: &TransferJob,
    action: &str,
    outcome: &str,
    actor_user_id: Option<Uuid>,
    metadata: &Value,
) -> Result<(), String> {
    let counts = serde_json::json!({
        "processed": job.processed_items,
        "imported": job.imported_items,
        "skipped": job.skipped_items,
        "failed": job.failed_items,
        "bytes": job.bytes,
        "attempt": job.attempts,
    });
    diesel::sql_query(
        "INSERT INTO external_drive_transfer_audit
            (job_id, branch_id, provider, direction, action, outcome, actor_user_id,
             destination, counts, metadata)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind::<DieselUuid, _>(job.id)
    .bind::<DieselUuid, _>(job.branch_id)
    .bind::<Text, _>(&job.provider)
    .bind::<Text, _>(&job.direction)
    .bind::<Text, _>(action)
    .bind::<Text, _>(outcome)
    .bind::<Nullable<DieselUuid>, _>(actor_user_id)
    .bind::<Nullable<Text>, _>(Some(job.destination.as_str()))
    .bind::<Jsonb, _>(&counts)
    .bind::<Jsonb, _>(metadata)
    .execute(conn)
    .map_err(|e| format!("record transfer audit: {e}"))?;
    Ok(())
}

/// Audit trail of one job, oldest first.
pub fn list_audit(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    job_id: Uuid,
    limit: i64,
) -> Result<Vec<Value>, String> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        action: String,
        #[diesel(sql_type = Text)]
        outcome: String,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        actor_user_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<Text>)]
        destination: Option<String>,
        #[diesel(sql_type = Jsonb)]
        counts: Value,
        #[diesel(sql_type = Jsonb)]
        metadata: Value,
        #[diesel(sql_type = Timestamptz)]
        created_at: DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, action, outcome, actor_user_id, destination, counts, metadata,
                created_at
         FROM external_drive_transfer_audit
         WHERE branch_id = $1 AND job_id = $2
         ORDER BY created_at ASC LIMIT $3",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<DieselUuid, _>(job_id)
    .bind::<BigInt, _>(limit.clamp(1, 500))
    .load(conn)
    .map_err(|e| format!("list transfer audit: {e}"))?;
    Ok(rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "action": row.action,
                "outcome": row.outcome,
                "actor_user_id": row.actor_user_id,
                "destination": row.destination,
                "counts": row.counts,
                "metadata": row.metadata,
                "created_at": row.created_at,
            })
        })
        .collect())
}

/// True when this remote item was already imported into this bucket.
pub fn already_imported(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    remote_id: &str,
    destination_bucket: &str,
) -> Result<bool, String> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = BigInt)]
        total: i64,
    }
    let row: Row = diesel::sql_query(
        "SELECT COUNT(*) AS total FROM external_drive_imports
         WHERE branch_id = $1 AND provider = $2 AND remote_id = $3
           AND destination_bucket = $4",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(remote_id)
    .bind::<Text, _>(destination_bucket)
    .get_result(conn)
    .map_err(|e| format!("check imported item: {e}"))?;
    Ok(row.total > 0)
}

/// Record one successful import. `Ok(false)` means it was already recorded —
/// a concurrent job won the race, so the caller must treat it as a duplicate.
pub fn record_import(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    remote_id: &str,
    destination_bucket: &str,
    destination_key: &str,
    size_bytes: i64,
) -> Result<bool, String> {
    let inserted = diesel::sql_query(
        "INSERT INTO external_drive_imports
            (branch_id, provider, remote_id, destination_bucket, destination_key, size_bytes)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (branch_id, provider, remote_id, destination_bucket) DO NOTHING",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(remote_id)
    .bind::<Text, _>(destination_bucket)
    .bind::<Text, _>(destination_key)
    .bind::<BigInt, _>(size_bytes)
    .execute(conn)
    .map_err(|e| format!("record imported item: {e}"))?;
    Ok(inserted > 0)
}

/// One list row already written to a provider (#3144).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowImport {
    /// Provider id of the row that was written.
    pub remote_id: String,
    /// Version (`eTag`) it had at that moment.
    pub remote_version: Option<String>,
}

/// Find the provider row previously written for one CSV row.
///
/// The ledger is keyed by the row fingerprint, not the provider id: a CSV row
/// has no id of its own, so the fingerprint is what makes a re-run update the
/// same item instead of appending a duplicate.
pub fn get_row_import(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    fingerprint: &str,
    destination: &str,
) -> Result<Option<RowImport>, String> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        destination_key: String,
        #[diesel(sql_type = Nullable<Text>)]
        remote_version: Option<String>,
    }
    let row: Option<Row> = diesel::sql_query(
        "SELECT destination_key, remote_version FROM external_drive_imports
         WHERE branch_id = $1 AND provider = $2 AND remote_id = $3
           AND destination_bucket = $4",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(fingerprint)
    .bind::<Text, _>(destination)
    .get_result(conn)
    .optional()
    .map_err(|e| format!("lookup row import: {e}"))?;
    Ok(row.map(|row| RowImport {
        remote_id: row.destination_key,
        remote_version: row.remote_version,
    }))
}

/// Record a freshly created provider row. `Ok(false)` means a concurrent job
/// recorded the same fingerprint first, so the caller treats it as a duplicate.
pub fn record_row_import(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    fingerprint: &str,
    destination: &str,
    remote_id: &str,
    remote_version: Option<&str>,
) -> Result<bool, String> {
    let inserted = diesel::sql_query(
        "INSERT INTO external_drive_imports
            (branch_id, provider, remote_id, destination_bucket, destination_key,
             size_bytes, remote_version)
         VALUES ($1, $2, $3, $4, $5, 0, $6)
         ON CONFLICT (branch_id, provider, remote_id, destination_bucket) DO NOTHING",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(fingerprint)
    .bind::<Text, _>(destination)
    .bind::<Text, _>(remote_id)
    .bind::<Nullable<Text>, _>(remote_version)
    .execute(conn)
    .map_err(|e| format!("record row import: {e}"))?;
    Ok(inserted > 0)
}

/// Refresh the version of an existing provider row after an update.
pub fn update_row_import(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    fingerprint: &str,
    destination: &str,
    remote_id: &str,
    remote_version: Option<&str>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE external_drive_imports SET destination_key = $4, remote_version = $5,
                imported_at = NOW()
         WHERE branch_id = $1 AND provider = $2 AND remote_id = $3
           AND destination_bucket = $6",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(fingerprint)
    .bind::<Text, _>(remote_id)
    .bind::<Nullable<Text>, _>(remote_version)
    .bind::<Text, _>(destination)
    .execute(conn)
    .map_err(|e| format!("update row import: {e}"))?;
    Ok(())
}
