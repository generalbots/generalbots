//! Connection setup status and permission review (#3523).
//!
//! The endpoint is read-only unless the operator explicitly marks the
//! permission review: that writes one sanitized audit event and nothing else.
//! A cancelled authorization never reaches here, so the catalog stays
//! unchanged. A resumed OAuth grant reuses its connection row (see
//! `oauth::callback`), which keeps the setup history under one id.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::Value;
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::repository as repo;
use crate::scope::{resolve_scope, ConnectionScope};
use crate::setup::{self, JobFacts, SetupStatus};
use crate::state::IntegrationState;

use crate::request::{parse_bot_id, parse_connection_id};

fn job_facts(job: &botdrive::external::transfer_store::TransferJob) -> JobFacts {
    JobFacts {
        id: job.id,
        status: job.status.clone(),
        destination: job.destination.clone(),
        total: job.total_items,
        imported: job.imported_items,
        skipped: job.skipped_items,
        failed: job.failed_items,
        dry_run: job
            .params
            .get("dry_run")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        updated_at: job.updated_at,
    }
}

fn load_status(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<Value, IntegrationError> {
    let (record, events, jobs) = {
        let mut conn = state.pool.get()?;
        let row = repo::get(&mut conn, scope, connection_id)?.ok_or(IntegrationError::NotFound)?;
        let record = row.into_record();
        let events = repo::list_events(&mut conn, scope, connection_id)?;
        let jobs = match botdrive::external::transfer_store::list_jobs(
            &mut conn,
            scope.branch_id,
            100,
        ) {
            Ok(jobs) => jobs,
            Err(error) => {
                log::warn!("setup: transfer history unavailable for {connection_id}: {error}");
                Vec::new()
            }
        };
        (record, events, jobs)
    };

    let provider = setup::transfer_provider(&record.provider_slug);
    let job = provider.and_then(|provider| {
        jobs.iter()
            .find(|job| job.direction == "import" && job.provider == provider)
            .map(job_facts)
    });
    let status: SetupStatus = setup::derive(&record, &events, job.as_ref());
    serde_json::to_value(status)
        .map_err(|error| IntegrationError::Storage(format!("setup encode failed: {error}")))
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/setup
pub async fn status(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    load_status(&state, &scope, connection_uuid).map(Json)
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/setup
///
/// Marks the permission review. It is an acknowledgement, not an access
/// grant: the connection's stored scopes and Vault entry are not modified.
pub async fn review_permissions(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;

    let provider = {
        let mut conn = state.pool.get()?;
        let row = repo::get(&mut conn, &scope, connection_uuid)?.ok_or(IntegrationError::NotFound)?;
        let provider = row.provider_slug.clone();
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            setup::PERMISSIONS_REVIEWED_EVENT,
            "ok",
            "low",
            &serde_json::json!({
                "provider": &provider,
                "scope_count": row.granted_scopes.as_array().map(Vec::len).unwrap_or(0),
            }),
        );
        provider
    };
    log::info!(
        "setup: permissions reviewed for connection {connection_uuid} ({provider}) by {}",
        scope.owner_user_id()
    );
    load_status(&state, &scope, connection_uuid).map(Json)
}
