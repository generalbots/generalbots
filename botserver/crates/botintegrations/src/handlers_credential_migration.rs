//! API handlers for legacy credential migration dry-run/apply and rollback
//! (#4540). Route registration lives in `botintegrations/src/routes.rs`.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::credential_migration::{import_legacy_credentials, rollback_legacy_import};
use crate::error::IntegrationError;
use crate::request::parse_bot_id;
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

#[derive(Debug, Deserialize)]
pub struct MigrationRequest {
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Deserialize)]
pub struct RollbackRequest {
    pub item_ids: Vec<Uuid>,
    #[serde(default)]
    pub dry_run: bool,
}

fn encode<T: serde::Serialize>(value: &T) -> Result<Value, IntegrationError> {
    serde_json::to_value(value)
        .map_err(|error| IntegrationError::Storage(format!("migration encode failed: {error}")))
}

/// POST /api/bots/:bot_id/integration-connections/credentials/import
pub async fn migrate_legacy(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
    Json(body): Json<MigrationRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    if !user.is_admin() {
        return Err(IntegrationError::UnauthorizedScope);
    }
    let report = import_legacy_credentials(
        &state.pool,
        &state.vault,
        scope.org_id,
        user.user_id,
        user.email.as_deref(),
        body.dry_run,
    )
    .await?;
    Ok(Json(encode(&report)?))
}

/// POST /api/bots/:bot_id/integration-connections/credentials/rollback
pub async fn rollback(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
    Json(body): Json<RollbackRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    if !user.is_admin() {
        return Err(IntegrationError::UnauthorizedScope);
    }
    let mut conn = state.pool.get()?;
    let report = rollback_legacy_import(
        &mut conn,
        scope.org_id,
        &body.item_ids,
        user.user_id,
        user.email.as_deref(),
        body.dry_run,
    )?;
    Ok(Json(encode(&report)?))
}
