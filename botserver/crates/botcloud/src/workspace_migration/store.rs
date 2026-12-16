//! Persistence and audit export for workspace migrations.

use super::engine::WorkspaceMigrationJob;
use super::model::*;
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::Value;
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
struct JsonRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    payload: String,
}

#[derive(diesel::QueryableByName)]
struct JobIdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct WorkspaceBranchRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
}

/// Confirms the workspace named in the path belongs to the path organization.
pub fn workspace_branch_for_org(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    workspace_id: Uuid,
) -> QueryResult<Option<Uuid>> {
    diesel::sql_query(
        "SELECT cw.branch_id AS branch_id \
         FROM cloud_workspaces cw \
         JOIN branches b ON b.id = cw.branch_id \
         WHERE cw.id = $1 AND b.org_id = $2 AND cw.org_id = $2 \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(workspace_id)
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<WorkspaceBranchRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.branch_id))
}

/// Saves the full job payload and appends any new audit events idempotently.
pub fn save_job(pool: &crate::DbPool, job: &WorkspaceMigrationJob) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let payload = serde_json::to_value(job).map_err(|error| format!("encode job: {error}"))?;
    let phase = phase_name(job.phase).to_string();
    diesel::sql_query(
        "INSERT INTO cloud_workspace_migrations \
         (id, org_id, branch_id, workspace_id, plan_revision, phase, paused, payload, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) \
         ON CONFLICT (id) DO UPDATE SET plan_revision = EXCLUDED.plan_revision, \
           phase = EXCLUDED.phase, paused = EXCLUDED.paused, payload = EXCLUDED.payload, \
           updated_at = EXCLUDED.updated_at \
         WHERE cloud_workspace_migrations.org_id = EXCLUDED.org_id \
           AND cloud_workspace_migrations.branch_id = EXCLUDED.branch_id \
           AND cloud_workspace_migrations.workspace_id = EXCLUDED.workspace_id",
    )
    .bind::<diesel::sql_types::Uuid, _>(job.id)
    .bind::<diesel::sql_types::Uuid, _>(job.source.org_id)
    .bind::<diesel::sql_types::Uuid, _>(job.source.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(job.source.workspace_id)
    .bind::<diesel::sql_types::Text, _>(&job.review.plan_revision)
    .bind::<diesel::sql_types::Text, _>(&phase)
    .bind::<diesel::sql_types::Bool, _>(job.paused)
    .bind::<diesel::sql_types::Jsonb, _>(&payload)
    .bind::<diesel::sql_types::Timestamptz, _>(job.created_at)
    .bind::<diesel::sql_types::Timestamptz, _>(job.updated_at)
    .execute(&mut conn)
    .map_err(|error| format!("save migration job: {error}"))?;
    persist_audit(&mut conn, job)?;
    persist_manifest_snapshots(&mut conn, job)?;
    Ok(())
}

fn phase_name(phase: MigrationPhase) -> &'static str {
    match phase {
        MigrationPhase::Draft => "draft",
        MigrationPhase::Approved => "approved",
        MigrationPhase::Rehearsing => "rehearsing",
        MigrationPhase::RehearsalFailed => "rehearsal_failed",
        MigrationPhase::Rehearsed => "rehearsed",
        MigrationPhase::ReadyForCutover => "ready_for_cutover",
        MigrationPhase::CutoverLive => "cutover_live",
        MigrationPhase::Accepted => "accepted",
        MigrationPhase::RolledBack => "rolled_back",
        MigrationPhase::Decommissioned => "decommissioned",
    }
}

fn persist_audit(conn: &mut diesel::PgConnection, job: &WorkspaceMigrationJob) -> Result<(), String> {
    for event in &job.audit {
        let payload = serde_json::to_value(event).map_err(|error| format!("encode audit: {error}"))?;
        diesel::sql_query(
            "INSERT INTO cloud_workspace_migration_events \
             (id, job_id, actor_id, action, payload, created_at) \
             VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(event.id)
        .bind::<diesel::sql_types::Uuid, _>(event.job_id)
        .bind::<diesel::sql_types::Uuid, _>(event.actor_id)
        .bind::<diesel::sql_types::Text, _>(&event.action)
        .bind::<diesel::sql_types::Jsonb, _>(&payload)
        .bind::<diesel::sql_types::Timestamptz, _>(event.created_at)
        .execute(&mut *conn)
        .map_err(|error| format!("save migration audit: {error}"))?;
    }
    Ok(())
}

fn persist_manifest_snapshots(
    conn: &mut diesel::PgConnection,
    job: &WorkspaceMigrationJob,
) -> Result<(), String> {
    let manifest = serde_json::to_value(&job.manifest)
        .map_err(|error| format!("encode manifest: {error}"))?;
    diesel::sql_query(
        "INSERT INTO cloud_workspace_migration_manifests \
         (job_id, sha256, manifest, created_at) VALUES ($1,$2,$3,$4) \
         ON CONFLICT (job_id, sha256) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(job.id)
    .bind::<diesel::sql_types::Text, _>(&job.manifest.sha256)
    .bind::<diesel::sql_types::Jsonb, _>(&manifest)
    .bind::<diesel::sql_types::Timestamptz, _>(job.created_at)
    .execute(&mut *conn)
    .map_err(|error| format!("save migration manifest: {error}"))?;
    for checkpoint in job.checkpoints.values() {
        save_checkpoint(&mut *conn, job.id, checkpoint)?;
    }
    Ok(())
}

/// Idempotent checkpoint upsert: one row per job/step/input digest.
pub fn save_checkpoint(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
    checkpoint: &StepCheckpoint,
) -> Result<(), String> {
    let payload = serde_json::to_value(checkpoint)
        .map_err(|error| format!("encode checkpoint: {error}"))?;
    diesel::sql_query(
        "INSERT INTO cloud_workspace_migration_checkpoints \
         (job_id, step, input_digest, status, result_digest, items_completed, payload, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) \
         ON CONFLICT (job_id, step, input_digest) DO UPDATE SET \
           status = EXCLUDED.status, result_digest = EXCLUDED.result_digest, \
           items_completed = EXCLUDED.items_completed, payload = EXCLUDED.payload, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind::<diesel::sql_types::Uuid, _>(job_id)
    .bind::<diesel::sql_types::Text, _>(checkpoint.step.as_str())
    .bind::<diesel::sql_types::Text, _>(&checkpoint.input_digest)
    .bind::<diesel::sql_types::Text, _>(format!("{:?}", checkpoint.status).to_lowercase())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(checkpoint.result_digest.clone())
    .bind::<diesel::sql_types::BigInt, _>(checkpoint.items_completed as i64)
    .bind::<diesel::sql_types::Jsonb, _>(&payload)
    .bind::<diesel::sql_types::Timestamptz, _>(checkpoint.updated_at)
    .execute(&mut *conn)
    .map_err(|error| format!("save migration checkpoint: {error}"))?;
    Ok(())
}

/// Loads one job only inside the exact org/branch/workspace scope.
pub fn load_job(
    pool: &crate::DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<Option<WorkspaceMigrationJob>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let row = diesel::sql_query(
        "SELECT payload::text AS payload FROM cloud_workspace_migrations \
         WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND workspace_id = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(job_id)
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(workspace_id)
    .get_result::<JsonRow>(&mut conn)
    .optional()
    .map_err(|error| format!("load migration job: {error}"))?;
    match row {
        Some(row) => {
            let job = serde_json::from_str::<WorkspaceMigrationJob>(&row.payload)
                .map_err(|error| format!("decode migration job: {error}"))?;
            Ok(Some(job))
        }
        None => Ok(None),
    }
}

/// Lists job ids for a workspace, newest first.
pub fn list_job_ids(
    pool: &crate::DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<Uuid>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let rows = diesel::sql_query(
        "SELECT id FROM cloud_workspace_migrations \
         WHERE org_id = $1 AND branch_id = $2 AND workspace_id = $3 \
         ORDER BY created_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(workspace_id)
    .load::<JobIdRow>(&mut conn)
    .map_err(|error| format!("list migration jobs: {error}"))?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// Reads durable audit events for export.
pub fn load_audit_events(
    pool: &crate::DbPool,
    job_id: Uuid,
) -> Result<Vec<AuditEvent>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let rows = diesel::sql_query(
        "SELECT payload::text AS payload FROM cloud_workspace_migration_events \
         WHERE job_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(job_id)
    .load::<JsonRow>(&mut conn)
    .map_err(|error| format!("load migration audit: {error}"))?;
    let mut events = Vec::new();
    for row in rows {
        let event = serde_json::from_str::<AuditEvent>(&row.payload)
            .map_err(|error| format!("decode migration audit: {error}"))?;
        events.push(event);
    }
    Ok(events)
}

/// Persists a single audit event without rewriting the job payload.
pub fn append_event(
    pool: &crate::DbPool,
    event: &AuditEvent,
    detail: Option<&Value>,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let payload = match detail {
        Some(value) => value.clone(),
        None => serde_json::to_value(event).map_err(|error| format!("encode event: {error}"))?,
    };
    diesel::sql_query(
        "INSERT INTO cloud_workspace_migration_events \
         (id, job_id, actor_id, action, payload, created_at) \
         VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(event.id)
    .bind::<diesel::sql_types::Uuid, _>(event.job_id)
    .bind::<diesel::sql_types::Uuid, _>(event.actor_id)
    .bind::<diesel::sql_types::Text, _>(&event.action)
    .bind::<diesel::sql_types::Jsonb, _>(&payload)
    .bind::<diesel::sql_types::Timestamptz, _>(event.created_at)
    .execute(&mut conn)
    .map_err(|error| format!("append migration audit: {error}"))?;
    Ok(())
}
