//! PostgreSQL persistence for organization migration jobs.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::engine::{Checkpoint, Job, JobState, MigrationItem, MigrationReport, Surface};

/// Stores job payloads against tenant and branch keys.
pub struct MigrationStore;

impl MigrationStore {
    pub fn create_job(conn: &mut diesel::PgConnection, job: &Job) -> Result<(), String> {
        use diesel::sql_types::{Jsonb, Uuid as DieselUuid};
        use diesel::RunQueryDsl;
        let payload =
            serde_json::to_value(job).map_err(|error| format!("serialize job: {error}"))?;
        diesel::sql_query(
            "INSERT INTO migration_jobs (id, org_id, branch_id, payload) VALUES ($1, $2, $3, $4)",
        )
        .bind::<DieselUuid, _>(job.id)
        .bind::<DieselUuid, _>(job.org_id)
        .bind::<DieselUuid, _>(job.branch_id)
        .bind::<Jsonb, _>(payload)
        .execute(conn)
        .map_err(|error| format!("create migration job: {error}"))?;
        Ok(())
    }

    /// Tenant scoped fetch; an unknown job and a foreign job both return None.
    pub fn get_job(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<Job>, String> {
        use diesel::sql_types::{Jsonb, Uuid as DieselUuid};
        use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
        #[derive(QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct Payload {
            #[diesel(sql_type = Jsonb)]
            payload: serde_json::Value,
        }
        let row = diesel::sql_query(
            "SELECT payload FROM migration_jobs WHERE id = $1 AND org_id = $2 AND branch_id = $3",
        )
        .bind::<DieselUuid, _>(job_id)
        .bind::<DieselUuid, _>(org_id)
        .bind::<DieselUuid, _>(branch_id)
        .get_result::<Payload>(conn)
        .optional()
        .map_err(|error| format!("read migration job: {error}"))?;
        row.map(|record| {
            serde_json::from_value(record.payload)
                .map_err(|error| format!("decode migration job: {error}"))
        })
        .transpose()
    }

    /// Return a stable, bounded page of jobs in the caller's branch.
    pub fn list_jobs(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Job>, String> {
        use diesel::sql_types::{BigInt, Jsonb, Uuid as DieselUuid};
        use diesel::{QueryableByName, RunQueryDsl};

        #[derive(QueryableByName)]
        struct Payload {
            #[diesel(sql_type = Jsonb)]
            payload: serde_json::Value,
        }

        diesel::sql_query(
            "SELECT payload FROM migration_jobs WHERE org_id = $1 AND branch_id = $2
             ORDER BY created_at DESC, id DESC LIMIT $3 OFFSET $4",
        )
        .bind::<DieselUuid, _>(org_id)
        .bind::<DieselUuid, _>(branch_id)
        .bind::<BigInt, _>(limit.clamp(1, 200))
        .bind::<BigInt, _>(offset.max(0))
        .load::<Payload>(conn)
        .map_err(|error| format!("list migration jobs: {error}"))?
        .into_iter()
        .map(|record| {
            serde_json::from_value(record.payload)
                .map_err(|error| format!("decode migration job: {error}"))
        })
        .collect()
    }

    pub fn transition(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        job_id: Uuid,
        next: JobState,
        at: DateTime<Utc>,
    ) -> Result<Job, String> {
        use diesel::sql_types::{Jsonb, Uuid as DieselUuid};
        use diesel::RunQueryDsl;
        let mut job = Self::get_job(conn, org_id, branch_id, job_id)?
            .ok_or_else(|| "migration job not found".to_string())?;
        let previous =
            serde_json::to_value(&job).map_err(|error| format!("serialize job: {error}"))?;
        job.transition(next, at).map_err(str::to_string)?;
        let payload =
            serde_json::to_value(&job).map_err(|error| format!("serialize job: {error}"))?;
        let rows = diesel::sql_query("UPDATE migration_jobs SET payload = $4, updated_at = $5 WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND payload = $6")
            .bind::<DieselUuid, _>(job_id).bind::<DieselUuid, _>(org_id).bind::<DieselUuid, _>(branch_id)
            .bind::<Jsonb, _>(payload).bind::<diesel::sql_types::Timestamptz, _>(at)
            .bind::<Jsonb, _>(previous)
            .execute(conn).map_err(|error| format!("update migration job: {error}"))?;
        if rows == 0 {
            return Err("migration job changed; reload before retrying".into());
        }
        Ok(job)
    }

    pub fn save_item(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        item: &MigrationItem,
    ) -> Result<(), String> {
        use diesel::sql_types::{Jsonb, Text, Uuid as DieselUuid};
        use diesel::RunQueryDsl;
        let payload =
            serde_json::to_value(item).map_err(|error| format!("serialize item: {error}"))?;
        let result = diesel::sql_query("INSERT INTO migration_items (job_id, surface, source_id, payload) SELECT $1, $2, $3, $4 WHERE EXISTS (SELECT 1 FROM migration_jobs WHERE id=$1 AND org_id=$5 AND branch_id=$6) ON CONFLICT (job_id, surface, source_id) DO UPDATE SET payload=EXCLUDED.payload")
            .bind::<DieselUuid, _>(item.job_id).bind::<Text, _>(surface_key(item.surface)).bind::<Text, _>(&item.source_id)
            .bind::<Jsonb, _>(payload).bind::<DieselUuid, _>(org_id).bind::<DieselUuid, _>(branch_id)
            .execute(conn).map_err(|error| format!("save migration item: {error}"))?;
        if result == 0 {
            return Err("migration job not found".into());
        }
        Ok(())
    }

    pub fn save_checkpoint(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        checkpoint: &Checkpoint,
    ) -> Result<(), String> {
        use diesel::sql_types::{Jsonb, Text, Uuid as DieselUuid};
        use diesel::RunQueryDsl;
        let payload = serde_json::to_value(checkpoint)
            .map_err(|error| format!("serialize checkpoint: {error}"))?;
        let rows = diesel::sql_query("INSERT INTO migration_checkpoints (job_id, surface, payload, updated_at) SELECT $1, $2, $3, $4 WHERE EXISTS (SELECT 1 FROM migration_jobs WHERE id=$1 AND org_id=$5 AND branch_id=$6) ON CONFLICT (job_id, surface) DO UPDATE SET payload=EXCLUDED.payload, updated_at=EXCLUDED.updated_at")
            .bind::<DieselUuid, _>(checkpoint.job_id).bind::<Text, _>(surface_key(checkpoint.surface)).bind::<Jsonb, _>(payload)
            .bind::<diesel::sql_types::Timestamptz, _>(checkpoint.updated_at).bind::<DieselUuid, _>(org_id).bind::<DieselUuid, _>(branch_id)
            .execute(conn).map_err(|error| format!("save migration checkpoint: {error}"))?;
        if rows == 0 {
            return Err("migration job not found".into());
        }
        Ok(())
    }

    /// One database snapshot ties the ledger counts and checkpoint timestamps
    /// to the same authorized job. Only reviewed baselines can permit resume.
    pub(super) fn resume_preview(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        job_id: Uuid,
        bot_id: Uuid,
    ) -> Result<Option<serde_json::Value>, String> {
        use diesel::sql_types::{Jsonb, Uuid as DieselUuid};
        use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};

        #[derive(QueryableByName)]
        struct Projection {
            #[diesel(sql_type = Jsonb)]
            payload: serde_json::Value,
        }

        diesel::sql_query(
            "WITH scoped AS (
                SELECT id, updated_at, payload FROM migration_jobs
                WHERE id = $1 AND org_id = $2 AND branch_id = $3
                  AND (NOT (payload ? 'bundle_run') OR payload #>> '{bundle_run,bot_id}' = $4::uuid::text)
             ), plan AS (
                SELECT
                    (SELECT r.snapshot_id FROM migration_runs r JOIN scoped j ON j.id = r.job_id
                     WHERE r.kind = 'inventory' AND r.org_id = $2 AND r.branch_id = $3
                     ORDER BY r.created_at DESC, r.id DESC LIMIT 1) AS inventory_snapshot,
                    (SELECT i.payload->>'version' FROM migration_identity_map i
                     JOIN scoped j ON j.id = i.job_id WHERE i.source_id = '__meta__') AS map_version
             ), last_dry_run AS (
                SELECT r.snapshot_id, r.map_version::text AS map_version
                FROM migration_runs r JOIN scoped j ON j.id = r.job_id
                WHERE r.kind = 'dry-run' AND r.org_id = $2 AND r.branch_id = $3
                ORDER BY r.created_at DESC, r.id DESC LIMIT 1
             ), ledger AS (
                SELECT i.surface,
                       COUNT(*) FILTER (WHERE i.payload->>'status' = 'done') AS confirmed,
                       COUNT(*) FILTER (WHERE i.payload->>'status' = 'error') AS unresolved,
                       COUNT(*) FILTER (
                           WHERE i.payload->>'status' = 'pending' AND NOT (i.payload ? 'retry_staged')
                       ) AS untouched,
                       COUNT(*) FILTER (
                           WHERE i.payload->>'status' = 'pending' AND i.payload ? 'retry_staged'
                       ) AS queued_retries,
                       COUNT(*) FILTER (WHERE i.payload->>'status' = 'skipped') AS skipped,
                       COUNT(*) FILTER (
                           WHERE i.surface IN ('conversation','memory')
                             AND i.payload->>'status'='error'
                             AND i.payload #>> '{result,reason}'='store-failed'
                             AND NOT (i.payload ? 'retry_staged')
                       ) AS retryable,
                       COUNT(*) AS total
                FROM migration_items i JOIN scoped j ON j.id = i.job_id
                WHERE i.surface <> 'xrm_table'
                GROUP BY i.surface
             ), checkpoints AS (
                SELECT c.surface, c.updated_at FROM migration_checkpoints c
                JOIN scoped j ON j.id = c.job_id
             )
             SELECT jsonb_build_object(
                'job_id', j.id,
                'revision', COALESCE(j.payload #>> '{bundle_run,checkpoint_revision}', j.updated_at::text),
                'plan_revision', j.payload #>> '{bundle_run,plan_revision}',
                'bundle_worker', j.payload ? 'bundle_run',
                'can_continue', j.payload->>'state' = 'paused'
                    AND j.payload #>> '{bundle_run,plan_revision}' IS NOT NULL
                    AND j.payload #>> '{bundle_run,in_flight}' IS NULL,
                'dry_run_stale', CASE
                    WHEN d.snapshot_id IS NOT NULL AND d.map_version IS NOT NULL
                    THEN p.inventory_snapshot IS DISTINCT FROM d.snapshot_id
                      OR p.map_version IS DISTINCT FROM d.map_version
                    ELSE NULL END,
                'newly_discovered', NULL,
                'retryable', COALESCE((SELECT SUM(retryable) FROM ledger), 0),
                'surfaces', COALESCE((
                    SELECT jsonb_agg(jsonb_build_object(
                        'surface', COALESCE(l.surface, c.surface),
                        'total', l.total, 'done', l.confirmed + l.skipped, 'failed', l.unresolved,
                        'state', j.payload->>'state',
                        'checkpoint_at', c.updated_at,
                        'confirmed', l.confirmed,
                        'unresolved', l.unresolved,
                        'untouched', l.untouched,
                        'queued_retries', l.queued_retries,
                        'skipped', l.skipped,
                        'unknown', l.total - l.confirmed - l.unresolved - l.untouched
                            - l.queued_retries - l.skipped
                    ) ORDER BY COALESCE(l.surface, c.surface))
                    FROM ledger l FULL OUTER JOIN checkpoints c USING (surface)
                ), '[]'::jsonb)
             ) AS payload FROM scoped j CROSS JOIN plan p LEFT JOIN last_dry_run d ON TRUE",
        )
        .bind::<DieselUuid, _>(job_id)
        .bind::<DieselUuid, _>(org_id)
        .bind::<DieselUuid, _>(branch_id)
        .bind::<DieselUuid, _>(bot_id)
        .get_result::<Projection>(conn)
        .optional()
        .map(|row| row.map(|record| record.payload))
        .map_err(|error| format!("read migration resume projection: {error}"))
    }

    /// Retrieve the saved report only when the job belongs to the caller's branch.
    pub fn get_report(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<MigrationReport>, String> {
        use diesel::sql_types::{Jsonb, Uuid as DieselUuid};
        use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};

        #[derive(QueryableByName)]
        struct Payload {
            #[diesel(sql_type = Jsonb)]
            payload: serde_json::Value,
        }

        let row = diesel::sql_query(
            "SELECT r.payload FROM migration_reports r
             JOIN migration_jobs j ON j.id = r.job_id
             WHERE j.id = $1 AND j.org_id = $2 AND j.branch_id = $3",
        )
        .bind::<DieselUuid, _>(job_id)
        .bind::<DieselUuid, _>(org_id)
        .bind::<DieselUuid, _>(branch_id)
        .get_result::<Payload>(conn)
        .optional()
        .map_err(|error| format!("read migration report: {error}"))?;
        row.map(|record| {
            serde_json::from_value(record.payload)
                .map_err(|error| format!("decode migration report: {error}"))
        })
        .transpose()
    }

    pub fn save_report(
        conn: &mut diesel::PgConnection,
        org_id: Uuid,
        branch_id: Uuid,
        report: &MigrationReport,
    ) -> Result<(), String> {
        use diesel::sql_types::{Jsonb, Uuid as DieselUuid};
        use diesel::RunQueryDsl;
        let payload =
            serde_json::to_value(report).map_err(|error| format!("serialize report: {error}"))?;
        let rows = diesel::sql_query("INSERT INTO migration_reports (job_id, payload) SELECT $1, $4 WHERE EXISTS (SELECT 1 FROM migration_jobs WHERE id=$1 AND org_id=$2 AND branch_id=$3) ON CONFLICT (job_id) DO UPDATE SET payload=EXCLUDED.payload, updated_at=now()")
            .bind::<DieselUuid, _>(report.job_id).bind::<DieselUuid, _>(org_id).bind::<DieselUuid, _>(branch_id).bind::<Jsonb, _>(payload)
            .execute(conn).map_err(|error| format!("save migration report: {error}"))?;
        if rows == 0 {
            return Err("migration job not found".into());
        }
        Ok(())
    }
}

fn surface_key(surface: Surface) -> &'static str {
    match surface {
        Surface::Identity => "identity",
        Surface::Mail => "mail",
        Surface::File => "file",
        Surface::Calendar => "calendar",
        Surface::Contact => "contact",
        Surface::KnowledgeBase => "kb",
        Surface::Settings => "settings",
    }
}
