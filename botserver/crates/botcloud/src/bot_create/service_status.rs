//! Context, status and listing reads for additional-bot creation.

use super::placement::{discover_templates, RECOMMENDED_TEMPLATE};
use super::provision::spawn_reconcile_stale;
use super::quota::plan_summary;
use super::quota_db::{find_contract, quota_snapshot};
use super::scope::{maps_internal, open_url_for, resolve_scope};
use super::service_db::{db_error, load_job, JobRow, JOB_COLUMNS};
use super::storage::BotStorage;
use super::types::*;
use crate::SaasService;
use axum::http::HeaderMap;
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};
use std::sync::Arc;
use uuid::Uuid;

pub(super) fn workspace_name_for(
    conn: &mut PgConnection,
    workspace_id: Option<Uuid>,
) -> Option<String> {
    let workspace_id = workspace_id?;
    #[derive(QueryableByName)]
    struct NameRow {
        #[diesel(sql_type = Text)]
        name: String,
    }
    diesel::sql_query("SELECT name FROM cloud_workspaces WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(workspace_id)
        .get_result::<NameRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.name)
}

pub(super) fn job_to_creation(
    job: &JobRow,
    workspace_name: Option<String>,
    open_url: Option<String>,
) -> BotCreation {
    BotCreation {
        creation_id: job.id,
        status: job.status.clone(),
        bot_id: job.bot_id,
        bot_name: job.bot_name.clone(),
        bot_slug: job.bot_slug.clone(),
        workspace_id: job.workspace_id,
        workspace_name,
        template: job.template.clone(),
        error_code: job.error_code.clone(),
        reserved_slot: job.reserved_slot,
        retryable: job.is_retryable(),
        open_url,
        created_at: job.created_at,
        ready_at: job.ready_at,
    }
}

pub(super) fn job_to_response(
    job: &JobRow,
    workspace_name: Option<String>,
    open_url: Option<String>,
    replayed: bool,
) -> CreateBotResponse {
    CreateBotResponse {
        creation_id: job.id,
        status: job.status.clone(),
        bot_id: job.bot_id,
        bot_name: job.bot_name.clone(),
        bot_slug: job.bot_slug.clone(),
        workspace_id: job.workspace_id,
        workspace_name,
        template: job.template.clone(),
        open_url,
        replayed,
        retryable: job.is_retryable(),
    }
}

pub async fn load_creation_context(
    service: &Arc<SaasService>,
    headers: &HeaderMap,
) -> Result<CreationContext, BotCreateError> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| maps_internal("db pool", error.to_string()))?;
    let scope = resolve_scope(service, headers, &mut conn, None).await?;
    let contract = find_contract(&mut conn, scope.org.id, scope.branch.id)?;
    let snapshot = quota_snapshot(&mut conn, scope.org.id, contract.as_ref(), None)?;
    let templates = discover_templates(&service.config.templates_dir);
    Ok(CreationContext {
        seller: scope.seller,
        organization: scope.org,
        branch: BranchSummary {
            id: scope.branch.id,
            name: scope.branch.name,
            slug: scope.branch.slug,
        },
        workspace: scope.workspace,
        capability: scope.capability,
        plan: plan_summary(&snapshot.plan_id),
        allowance: snapshot.allowance,
        recommended_template: RECOMMENDED_TEMPLATE.to_string(),
        templates,
        comparison: snapshot.comparison,
        creation_id: Uuid::new_v4(),
    })
}

pub async fn get_creation(
    service: &Arc<SaasService>,
    storage: Arc<dyn BotStorage>,
    headers: &HeaderMap,
    creation_id: Uuid,
) -> Result<BotCreation, BotCreateError> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| maps_internal("db pool", error.to_string()))?;
    let scope = resolve_scope(service, headers, &mut conn, None).await?;
    let job = load_job(&mut conn, creation_id)?.ok_or(BotCreateError::NotFound)?;
    let platform_admin = scope.capability.role == "platform_admin";
    if job.org_id != scope.org.id || (!platform_admin && job.branch_id != scope.branch.id) {
        return Err(BotCreateError::NotFound);
    }
    let workspace_name = workspace_name_for(&mut conn, job.workspace_id);
    let open_url = if job.status == STATUS_READY {
        open_url_for(&mut conn, job.branch_id, &job.bot_slug)
    } else {
        None
    };
    let creation = job_to_creation(&job, workspace_name, open_url);
    drop(conn);
    if job.status == STATUS_PENDING {
        spawn_reconcile_stale(service.pool(), storage, scope.org.id);
    }
    Ok(creation)
}

pub async fn list_creations(
    service: &Arc<SaasService>,
    storage: Arc<dyn BotStorage>,
    headers: &HeaderMap,
) -> Result<Vec<BotCreation>, BotCreateError> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| maps_internal("db pool", error.to_string()))?;
    let scope = resolve_scope(service, headers, &mut conn, None).await?;
    let sql = format!(
        "SELECT {JOB_COLUMNS} FROM cloud_bot_provisions WHERE org_id = $1 \
         ORDER BY created_at DESC LIMIT 50"
    );
    let jobs = diesel::sql_query(sql.as_str())
        .bind::<SqlUuid, _>(scope.org.id)
        .load::<JobRow>(&mut conn)
        .map_err(|error| db_error("list jobs", error))?;
    let mut creations = Vec::with_capacity(jobs.len());
    for job in &jobs {
        let workspace_name = workspace_name_for(&mut conn, job.workspace_id);
        let open_url = if job.status == STATUS_READY {
            open_url_for(&mut conn, job.branch_id, &job.bot_slug)
        } else {
            None
        };
        creations.push(job_to_creation(job, workspace_name, open_url));
    }
    drop(conn);
    spawn_reconcile_stale(service.pool(), storage, scope.org.id);
    Ok(creations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_response_sets_retryable_only_for_failed_jobs() {
        let now = chrono::Utc::now();
        let job = JobRow {
            id: Uuid::new_v4(),
            org_id: Uuid::new_v4(),
            branch_id: Uuid::new_v4(),
            subscription_id: None,
            requested_by: None,
            bot_id: Uuid::new_v4(),
            bot_name: "zephyr".to_string(),
            bot_slug: "zephyr".to_string(),
            workspace_id: None,
            template: Some("core/default.gbai".to_string()),
            fingerprint: "f".repeat(64),
            status: STATUS_FAILED.to_string(),
            error_code: Some("storage_failed".to_string()),
            reserved_slot: false,
            attempts: 1,
            last_attempt_at: Some(now),
            ready_at: None,
            created_at: now,
            updated_at: now,
        };
        let creation = job_to_creation(&job, Some("Workspace".to_string()), None);
        assert!(creation.retryable);
        assert_eq!(creation.creation_id, job.id);
        let response = job_to_response(&job, Some("Workspace".to_string()), None, true);
        assert!(response.replayed);
        assert!(response.retryable);
    }
}
