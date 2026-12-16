//! Idempotent provisioning/cleanup execution for additional bots (#4232).

use super::placement::BotDriveLayout;
use super::service_db::{db_error, load_job, JobRow};
use super::storage::{BotStorage, StorageError};
use super::types::*;
use crate::DbPool;
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, QueryableByName)]
struct JobPathRow {
    #[diesel(sql_type = Text)]
    org_slug: String,
    #[diesel(sql_type = Text)]
    branch_slug: String,
}

#[derive(Debug, QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

fn storage_failure_code(error: &StorageError) -> &'static str {
    match error {
        StorageError::AlreadyExists => "route_conflict",
        StorageError::TemplateUnavailable => "template_unavailable",
        StorageError::CommandFailed(_) => "storage_failed",
    }
}

fn load_job_layout(conn: &mut PgConnection, job: &JobRow) -> Result<BotDriveLayout, BotCreateError> {
    let path = diesel::sql_query(
        "SELECT o.slug AS org_slug, b.slug AS branch_slug \
         FROM branches b JOIN organizations o ON o.org_id = b.org_id \
         WHERE b.id = $1 LIMIT 1",
    )
    .bind::<SqlUuid, _>(job.branch_id)
    .get_result::<JobPathRow>(conn)
    .optional()
    .map_err(|error| db_error("load job layout", error))?
    .ok_or(BotCreateError::Internal)?;
    BotDriveLayout::new(&path.org_slug, &path.branch_slug, &job.bot_slug)
}

fn mark_ready(conn: &mut PgConnection, job_id: Uuid) -> Result<(), BotCreateError> {
    diesel::sql_query(
        "UPDATE cloud_bot_provisions \
         SET status = 'ready', error_code = NULL, ready_at = NOW(), updated_at = NOW() \
         WHERE id = $1",
    )
    .bind::<SqlUuid, _>(job_id)
    .execute(conn)
    .map_err(|error| db_error("mark ready", error))?;
    Ok(())
}

/// Releases a slot before any Drive write happened (or after a successful
/// cleanup): remove the non-default bot row and mark the job failed.
fn fail_and_release(
    conn: &mut PgConnection,
    job: &JobRow,
    error_code: &str,
) -> Result<(), BotCreateError> {
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map_err(|error| db_error("fail tx begin", error))?;
    let result = (|| -> Result<(), BotCreateError> {
        diesel::sql_query(
            "DELETE FROM bots WHERE id = $1 AND slug = $2 AND is_default_for_branch = false",
        )
        .bind::<SqlUuid, _>(job.bot_id)
        .bind::<Text, _>(&job.bot_slug)
        .execute(conn)
        .map_err(|error| db_error("delete failed bot row", error))?;
        diesel::sql_query(
            "UPDATE cloud_bot_provisions \
             SET status = 'failed', error_code = $2, reserved_slot = false, updated_at = NOW() \
             WHERE id = $1",
        )
        .bind::<SqlUuid, _>(job.id)
        .bind::<Text, _>(error_code)
        .execute(conn)
        .map_err(|error| db_error("mark failed", error))?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            diesel::sql_query("COMMIT")
                .execute(conn)
                .map_err(|error| db_error("fail tx commit", error))?;
            Ok(())
        }
        Err(error) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            Err(error)
        }
    }
}

/// Marks a failure whose cleanup could not be confirmed. The reservation stays
/// held so a sibling cannot consume the last slot before the orphan data is gone.
fn fail_keep_reservation(
    conn: &mut PgConnection,
    job: &JobRow,
    error_code: &str,
) -> Result<(), BotCreateError> {
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map_err(|error| db_error("fail keep tx begin", error))?;
    let result = (|| -> Result<(), BotCreateError> {
        diesel::sql_query(
            "UPDATE bots SET is_active = false, updated_at = NOW() \
             WHERE id = $1 AND is_default_for_branch = false",
        )
        .bind::<SqlUuid, _>(job.bot_id)
        .execute(conn)
        .map_err(|error| db_error("deactivate failed bot", error))?;
        diesel::sql_query(
            "UPDATE cloud_bot_provisions \
             SET status = 'failed', error_code = $2, reserved_slot = true, updated_at = NOW() \
             WHERE id = $1",
        )
        .bind::<SqlUuid, _>(job.id)
        .bind::<Text, _>(error_code)
        .execute(conn)
        .map_err(|error| db_error("mark failed keeping slot", error))?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            diesel::sql_query("COMMIT")
                .execute(conn)
                .map_err(|error| db_error("fail keep tx commit", error))?;
            Ok(())
        }
        Err(error) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            Err(error)
        }
    }
}

pub(super) async fn run_provisioning_job(
    pool: &DbPool,
    storage: &dyn BotStorage,
    job_id: Uuid,
) -> Result<(), BotCreateError> {
    let mut conn = pool
        .get()
        .map_err(|error| {
            tracing::error!("bot_create: provisioning db pool: {error}");
            BotCreateError::Internal
        })?;
    let claimed = diesel::sql_query(
        "UPDATE cloud_bot_provisions \
         SET attempts = attempts + 1, last_attempt_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND status = 'pending' \
           AND (last_attempt_at IS NULL OR last_attempt_at < NOW() - INTERVAL '90 seconds')",
    )
    .bind::<SqlUuid, _>(job_id)
    .execute(&mut conn)
    .map_err(|error| db_error("claim job", error))?;
    if claimed == 0 {
        return Ok(());
    }
    let job = load_job(&mut conn, job_id)?.ok_or(BotCreateError::NotFound)?;
    if job.status != STATUS_PENDING {
        return Ok(());
    }
    let layout = match load_job_layout(&mut conn, &job) {
        Ok(layout) => layout,
        Err(error) => {
            tracing::error!("bot_create: layout for {job_id}: {error:?}");
            let _ = fail_and_release(&mut conn, &job, "invalid_storage_path");
            return Ok(());
        }
    };
    let template = match storage.resolve_template(job.template.as_deref()) {
        Ok(template) => template,
        Err(error) => {
            tracing::warn!("bot_create: template unavailable for {job_id}: {error:?}");
            let _ = fail_and_release(&mut conn, &job, "template_unavailable");
            return Ok(());
        }
    };

    match storage.prefix_exists(&layout) {
        Ok(true) => {
            tracing::warn!("bot_create: route already has Drive files for {job_id}");
            let _ = fail_and_release(&mut conn, &job, "route_conflict");
            return Err(BotCreateError::NameCollision {
                name: job.bot_slug.clone(),
                suggestions: Vec::new(),
            });
        }
        Ok(false) => {}
        Err(error) => {
            tracing::warn!("bot_create: prefix preflight failed for {job_id}: {error:?}");
            let _ = fail_and_release(&mut conn, &job, "storage_unavailable");
            return Ok(());
        }
    }

    match storage.provision_bot(&layout, &template, &job.bot_name, job.id) {
        Ok(()) => {
            mark_ready(&mut conn, job.id)?;
            Ok(())
        }
        Err(StorageError::AlreadyExists) => {
            let _ = fail_and_release(&mut conn, &job, "route_conflict");
            Err(BotCreateError::NameCollision {
                name: job.bot_slug.clone(),
                suggestions: Vec::new(),
            })
        }
        Err(error) => {
            let code = storage_failure_code(&error);
            tracing::warn!("bot_create: provision failed for {job_id}: {error:?}");
            match storage.cleanup_bot(&layout) {
                Ok(()) => {
                    fail_and_release(&mut conn, &job, code)?;
                }
                Err(cleanup_error) => {
                    tracing::warn!(
                        "bot_create: cleanup after failure also failed for {job_id}: {cleanup_error:?}"
                    );
                    fail_keep_reservation(&mut conn, &job, "cleanup_failed")?;
                }
            }
            Ok(())
        }
    }
}

/// Reconciles interrupted/pending jobs for one organization by spawning a
/// claimable provisioning task. The claim UPDATE guarantees a single runner.
pub(super) fn spawn_reconcile_stale(pool: &DbPool, storage: Arc<dyn BotStorage>, org_id: Uuid) {
    let ids = match pool.get() {
        Ok(mut conn) => {
            let rows = diesel::sql_query(
                "SELECT id FROM cloud_bot_provisions \
                 WHERE org_id = $1 AND status = 'pending' \
                   AND (last_attempt_at IS NULL OR last_attempt_at < NOW() - INTERVAL '90 seconds') \
                 ORDER BY created_at ASC LIMIT 10",
            )
            .bind::<SqlUuid, _>(org_id)
            .load::<IdRow>(&mut conn);
            match rows {
                Ok(rows) => rows.into_iter().map(|row| row.id).collect::<Vec<_>>(),
                Err(error) => {
                    tracing::warn!("bot_create: stale job lookup failed: {error}");
                    Vec::new()
                }
            }
        }
        Err(error) => {
            tracing::warn!("bot_create: reconcile db pool failed: {error}");
            Vec::new()
        }
    };
    if ids.is_empty() {
        return;
    }
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    for job_id in ids {
        let pool = pool.clone();
        let storage = storage.clone();
        handle.spawn(async move {
            if let Err(error) = run_provisioning_job(&pool, storage.as_ref(), job_id).await {
                tracing::warn!("bot_create: reconcile job {job_id}: {error:?}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_failures_map_to_stable_error_codes() {
        assert_eq!(
            storage_failure_code(&StorageError::AlreadyExists),
            "route_conflict"
        );
        assert_eq!(
            storage_failure_code(&StorageError::TemplateUnavailable),
            "template_unavailable"
        );
        assert_eq!(
            storage_failure_code(&StorageError::CommandFailed("x")),
            "storage_failed"
        );
    }
}
