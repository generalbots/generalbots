//! Per-connection Wise statement capability toggle (#4393).
//!
//! Disabling the statement capability is a rollback gate only: it changes one
//! flag in `integration_connections.configuration` and never deletes or
//! rewrites Vault credentials, consent scopes, verified statement evidence,
//! imported transactions, receipt traces or billing payment allocations.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::banking::{ensure_schema, load_consent, public_consent_view};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::repository;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

#[derive(Debug, Deserialize)]
pub struct WiseCapabilityRequest {
    pub enabled: bool,
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/wise/capability
pub async fn set_capability(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<WiseCapabilityRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = chrono::Utc::now().timestamp();
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    let row = repository::get(&mut conn, &scope, connection_uuid)?
        .ok_or(IntegrationError::NotFound)?;
    if !row.provider_slug.eq_ignore_ascii_case("wise") {
        return Err(IntegrationError::Validation(
            "Wise statement capability is only available for the Wise provider".to_string(),
        ));
    }
    let updated = repository::set_configuration_flag(
        &mut conn,
        &scope,
        connection_uuid,
        crate::banking_capability::WISE_STATEMENT_CAPABILITY_CONFIG_KEY,
        &json!(request.enabled),
    )?;
    if !updated {
        return Err(IntegrationError::NotFound);
    }
    let updated_row = repository::get(&mut conn, &scope, connection_uuid)?
        .ok_or(IntegrationError::NotFound)?;
    let capability = crate::banking::statement_capability_for_configuration(
        &updated_row.provider_slug,
        &updated_row.configuration,
    );
    let configured_status = if request.enabled { "enabled" } else { "disabled" };
    let effective_status = capability.as_str();
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_uuid),
        "banking.wise_statement_capability",
        "ok",
        "medium",
        &json!({
            "provider": "wise",
            "status": effective_status,
            "outcome_detail": configured_status,
            "reason": if capability.is_enabled() {
                "statement_capability_enabled"
            } else {
                "statement_capability_disabled"
            },
        }),
    );
    let consent = load_consent(&mut conn, &scope, connection_uuid)?;
    Ok(Json(json!({
        "success": true,
        "provider": "wise",
        "outcome": if capability.is_enabled() {
            "capability_enabled"
        } else {
            "capability_disabled"
        },
        "configured_enabled": request.enabled,
        "statement_capability": effective_status,
        "statement_capability_enabled": capability.is_enabled(),
        "banking_consent": consent
            .as_ref()
            .map(|value| public_consent_view(value, now)),
    })))
}
