//! Additional-bot creation transaction and acceptance service (#4232).

use super::name::{collision_suggestions, normalize_bot_address, request_fingerprint};
use super::placement::{validate_template_availability, BotDriveLayout};
use super::provision::{run_provisioning_job, spawn_reconcile_stale};
use super::quota_db::{
    advisory_lock_contract, bot_insert_error, collision_taken_near, find_contract, quota_snapshot,
    slug_in_use,
};
use super::scope::{maps_internal, open_url_for, resolve_scope, Scope};
use super::service_db::{db_error, load_job, JobRow};
use super::service_status::job_to_response;
use super::storage::BotStorage;
use super::types::*;
use crate::SaasService;
use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AcceptedCreation {
    pub response: CreateBotResponse,
    pub status: StatusCode,
}

enum TxOutcome {
    Created(JobRow),
    RetryPending(JobRow),
    Replayed(JobRow),
    RetryCleanupRequired(JobRow),
}

fn run_tx<T, F>(conn: &mut PgConnection, body: F) -> Result<T, BotCreateError>
where
    F: FnOnce(&mut PgConnection) -> Result<T, BotCreateError>,
{
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map_err(|error| db_error("BEGIN", error))?;
    match body(conn) {
        Ok(value) => {
            if let Err(error) = diesel::sql_query("COMMIT").execute(conn) {
                let _ = diesel::sql_query("ROLLBACK").execute(conn);
                return Err(db_error("COMMIT", error));
            }
            Ok(value)
        }
        Err(error) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            Err(error)
        }
    }
}

fn retry_released_job(
    conn: &mut PgConnection,
    scope: &Scope,
    job: &JobRow,
    contract: Option<&super::quota_db::ContractRow>,
) -> Result<TxOutcome, BotCreateError> {
    let snapshot = quota_snapshot(conn, scope.org.id, scope.branch.id, contract, Some(job.id))?;
    if snapshot.allowance.at_limit {
        return Err(BotCreateError::QuotaExceeded {
            allowance: snapshot.allowance,
            comparison: snapshot.comparison,
        });
    }
    if slug_in_use(conn, &job.bot_slug, Some(job.bot_id), Some(job.id))? {
        let taken = collision_taken_near(conn, &job.bot_slug)?;
        return Err(BotCreateError::NameCollision {
            name: job.bot_slug.clone(),
            suggestions: collision_suggestions(&job.bot_slug, &taken, 5),
        });
    }
    let reactivated = diesel::sql_query(
        "UPDATE bots SET is_active = true, is_public = false, \
                is_default_for_branch = false, updated_at = NOW() \
         WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND slug = $4 \
           AND is_default_for_branch = false",
    )
    .bind::<SqlUuid, _>(job.bot_id)
    .bind::<SqlUuid, _>(scope.org.id)
    .bind::<SqlUuid, _>(scope.branch.id)
    .bind::<Text, _>(&job.bot_slug)
    .execute(conn)
    .map_err(|error| db_error("reactivate bot", error))?;
    if reactivated == 0 {
        crate::integration::create_workspace_bot_with_id_inner(
            conn,
            job.bot_id,
            scope.org.id,
            scope.branch.id,
            scope.branch.tenant_id,
            &job.bot_name,
            &job.bot_slug,
        )
        .map_err(|error| bot_insert_error(error, &job.bot_slug))?;
    }
    diesel::sql_query(
        "UPDATE cloud_bot_provisions \
         SET status = 'pending', error_code = NULL, reserved_slot = true, \
             last_attempt_at = NULL, updated_at = NOW() \
         WHERE id = $1",
    )
    .bind::<SqlUuid, _>(job.id)
    .execute(conn)
    .map_err(|error| db_error("requeue job", error))?;
    let updated = load_job(conn, job.id)?.ok_or(BotCreateError::Internal)?;
    Ok(TxOutcome::RetryPending(updated))
}

fn accept_tx(
    conn: &mut PgConnection,
    scope: &Scope,
    request: &BotCreateRequest,
    normalized_name: &str,
    template_id: &str,
    fingerprint: &str,
) -> Result<TxOutcome, BotCreateError> {
    // Serialize with every other bot creation path (signup, drive monitor,
    // Vibe, sample data, bot tree) using the same organization/resource lock
    // as the centralized entitlement helper.
    botbilling::entitlements::lock_org_entitlement_tx(
        conn,
        scope.org.id,
        botbilling::entitlements::EntitlementResource::Bots,
    )
    .map_err(|error| {
        tracing::error!("bot_create: entitlement lock: {error}");
        BotCreateError::Internal
    })?;
    let contract = find_contract(conn, scope.org.id, scope.branch.id)?;
    advisory_lock_contract(conn, contract.as_ref().map(|row| row.id), scope.branch.id)?;

    scope.recheck_creation_grant(conn)?;
    if let Some(job) = load_job(conn, request.creation_id)? {
        if job.org_id != scope.org.id
            || job.branch_id != scope.branch.id
            || job.workspace_id != scope.workspace.id
            || job.fingerprint != fingerprint
            || job.bot_slug != normalized_name
            || job.template.as_deref() != Some(template_id)
        {
            return Err(BotCreateError::CreationConflict);
        }
        if job.status == STATUS_PENDING || job.status == STATUS_READY {
            return Ok(TxOutcome::Replayed(job));
        }
        if job.reserved_slot {
            return Ok(TxOutcome::RetryCleanupRequired(job));
        }
        return retry_released_job(conn, scope, &job, contract.as_ref());
    }

    let snapshot = quota_snapshot(conn, scope.org.id, scope.branch.id, contract.as_ref(), Some(request.creation_id))?;
    if snapshot.allowance.at_limit {
        return Err(BotCreateError::QuotaExceeded {
            allowance: snapshot.allowance,
            comparison: snapshot.comparison,
        });
    }
    if slug_in_use(conn, normalized_name, None, Some(request.creation_id))? {
        let taken = collision_taken_near(conn, normalized_name)?;
        return Err(BotCreateError::NameCollision {
            name: normalized_name.to_string(),
            suggestions: collision_suggestions(normalized_name, &taken, 5),
        });
    }

    let bot_id = Uuid::new_v4();
    crate::integration::create_workspace_bot_with_id_inner(
        conn,
        bot_id,
        scope.org.id,
        scope.branch.id,
        scope.branch.tenant_id,
        normalized_name,
        normalized_name,
    )
    .map_err(|error| bot_insert_error(error, normalized_name))?;

    let insert = diesel::sql_query(
        "INSERT INTO cloud_bot_provisions \
         (id, org_id, branch_id, subscription_id, requested_by, bot_id, bot_name, bot_slug, \
          workspace_id, template, fingerprint, status, reserved_slot, attempts, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'pending', true, 0, NOW(), NOW())",
    )
    .bind::<SqlUuid, _>(request.creation_id)
    .bind::<SqlUuid, _>(scope.org.id)
    .bind::<SqlUuid, _>(scope.branch.id)
    .bind::<Nullable<SqlUuid>, _>(snapshot.contract_id)
    .bind::<Nullable<SqlUuid>, _>(scope.requested_by)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(normalized_name)
    .bind::<Text, _>(normalized_name)
    .bind::<Nullable<SqlUuid>, _>(scope.workspace.id)
    .bind::<Nullable<Text>, _>(Some(template_id))
    .bind::<Text, _>(fingerprint)
    .execute(conn);
    if let Err(error) = insert {
        let text = error.to_string().to_lowercase();
        if text.contains("duplicate key") || text.contains("unique") {
            return Err(BotCreateError::CreationConflict);
        }
        return Err(db_error("insert job", error));
    }
    let job = load_job(conn, request.creation_id)?.ok_or(BotCreateError::Internal)?;
    Ok(TxOutcome::Created(job))
}

fn mark_cleanup_pending(conn: &mut PgConnection, creation_id: Uuid) {
    let result = diesel::sql_query(
        "UPDATE cloud_bot_provisions \
         SET status = 'failed', error_code = 'cleanup_failed', reserved_slot = true, updated_at = NOW() \
         WHERE id = $1",
    )
    .bind::<SqlUuid, _>(creation_id)
    .execute(conn);
    if let Err(error) = result {
        tracing::error!("bot_create: mark cleanup pending {creation_id}: {error}");
    }
}

pub async fn accept_bot_creation(
    service: &Arc<SaasService>,
    storage: Arc<dyn BotStorage>,
    headers: &HeaderMap,
    request: BotCreateRequest,
) -> Result<AcceptedCreation, BotCreateError> {
    if request.creation_id.is_nil() {
        return Err(BotCreateError::InvalidCreationId);
    }
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| maps_internal("db pool", error.to_string()))?;
    let scope = resolve_scope(service, headers, &mut conn, request.workspace_id).await?;
    if !scope.capability.can_create {
        return Err(BotCreateError::OwnerRequired {
            role: scope.capability.role.clone(),
        });
    }
    let normalized_name = normalize_bot_address(&request.bot_name)?;
    let template = validate_template_availability(
        &service.config.templates_dir,
        request.template.as_deref(),
    )?;
    let template_id = template.id.clone();
    BotDriveLayout::new(&scope.org.slug, &scope.branch.slug, &normalized_name)?;
    let fingerprint = request_fingerprint(
        scope.org.id,
        scope.branch.id,
        scope.workspace.id,
        &normalized_name,
        &normalized_name,
        &template_id,
    );

    let mut outcome = run_tx(&mut conn, |conn| {
        accept_tx(
            conn,
            &scope,
            &request,
            &normalized_name,
            &template_id,
            &fingerprint,
        )
    })?;

    if let TxOutcome::RetryCleanupRequired(job) = &outcome {
        let cleanup_layout =
            BotDriveLayout::new(&scope.org.slug, &scope.branch.slug, &job.bot_slug)?;
        match storage.cleanup_bot(&cleanup_layout) {
            Ok(()) => {
                diesel::sql_query(
                    "UPDATE cloud_bot_provisions \
                     SET reserved_slot = false, updated_at = NOW() \
                     WHERE id = $1 AND status = 'failed'",
                )
                .bind::<SqlUuid, _>(job.id)
                .execute(&mut conn)
                .map_err(|error| db_error("release cleanup reservation", error))?;
                outcome = run_tx(&mut conn, |conn| {
                    accept_tx(
                        conn,
                        &scope,
                        &request,
                        &normalized_name,
                        &template_id,
                        &fingerprint,
                    )
                })?;
                if matches!(&outcome, TxOutcome::RetryCleanupRequired(_)) {
                    mark_cleanup_pending(&mut conn, request.creation_id);
                    return Err(BotCreateError::CleanupPending);
                }
            }
            Err(error) => {
                tracing::warn!("bot_create: cleanup failed for {}: {error:?}", job.id);
                mark_cleanup_pending(&mut conn, job.id);
                return Err(BotCreateError::CleanupPending);
            }
        }
    }

    let (job, replayed, spawn) = match outcome {
        TxOutcome::Created(job) | TxOutcome::RetryPending(job) => (job, false, true),
        TxOutcome::Replayed(job) => (job, true, false),
        TxOutcome::RetryCleanupRequired(job) => (job, true, false),
    };
    let workspace_name = Some(scope.workspace.name.clone());
    let open_url = if job.status == STATUS_READY {
        open_url_for(&mut conn, job.branch_id, &job.bot_slug)
    } else {
        None
    };
    let response = job_to_response(&job, workspace_name, open_url, replayed);
    let status = if spawn {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    drop(conn);
    if spawn {
        let pool = service.pool().clone();
        let storage = storage.clone();
        let job_id = request.creation_id;
        tokio::spawn(async move {
            if let Err(error) = run_provisioning_job(&pool, storage.as_ref(), job_id).await {
                tracing::warn!("bot_create: provisioning task {job_id}: {error:?}");
            }
        });
    } else if job.status == STATUS_PENDING {
        spawn_reconcile_stale(service.pool(), storage, scope.org.id);
    }
    Ok(AcceptedCreation { response, status })
}
