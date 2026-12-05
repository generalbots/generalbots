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
use diesel::sql_types::{BigInt, Jsonb, Nullable, Text, Timestamptz, Uuid as DieselUuid};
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
    /// When the job was created.
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    /// Last progress write.
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

const JOB_COLUMNS: &str = "id, branch_id, provider, direction, status, source, destination, \
     total_items, processed_items, imported_items, skipped_items, failed_items, bytes, \
     error_code, error_message, conflict, report, created_at, updated_at";

/// Insert a running job and return its id.
pub fn create_job(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    provider: &str,
    direction: &str,
    source: &str,
    destination: &str,
) -> Result<Uuid, String> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    let row: Row = diesel::sql_query(
        "INSERT INTO external_drive_transfers
            (branch_id, provider, direction, status, source, destination, report)
         VALUES ($1, $2, $3, 'running', $4, $5, '[]'::jsonb)
         RETURNING id",
    )
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(provider)
    .bind::<Text, _>(direction)
    .bind::<Text, _>(source)
    .bind::<Text, _>(destination)
    .get_result(conn)
    .map_err(|e| format!("create transfer job: {e}"))?;
    Ok(row.id)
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
    diesel::sql_query(
        "UPDATE external_drive_transfers SET
            status = $2, error_code = $3, error_message = $4, conflict = $5,
            report = $6, updated_at = NOW()
         WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<Text, _>(status)
    .bind::<Nullable<Text>, _>(error_code)
    .bind::<Nullable<Text>, _>(error_message)
    .bind::<Nullable<Jsonb>, _>(conflict)
    .bind::<Jsonb, _>(report)
    .execute(conn)
    .map_err(|e| format!("finish transfer job: {e}"))?;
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
