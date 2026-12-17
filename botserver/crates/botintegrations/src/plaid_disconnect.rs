//! Plaid disconnect/reconnect account-grant enforcement (#4391).

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::Value;

use crate::error::IntegrationError;
use crate::plaid_http::load_plaid_row;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

/// POST .../banking/plaid/disconnect
///
/// Disconnect removes the Plaid Item at the provider before revoking the local
/// grant and clearing Vault. Reauthorizing later with fewer account grants
/// keeps excluded accounts out of every future refresh.
pub async fn disconnect(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let row = load_plaid_row(&state, &scope, connection_uuid).await?;
    let provider_removed = crate::plaid_http::revoke_plaid_item(
        &state,
        &row.vault_path,
        &row.configuration,
        connection_uuid,
    )
    .await;
    let mut response = crate::banking_consent_flow::revoke(
        State(state.clone()),
        user,
        Path((bot_id, connection_id)),
    )
    .await?
    .0;
    if let Some(object) = response.as_object_mut() {
        object.insert("provider_item_removed".to_string(), Value::Bool(provider_removed));
        if !provider_removed {
            object.insert(
                "provider_revocation_pending".to_string(),
                Value::Bool(true),
            );
            object.insert(
                "provider_revocation".to_string(),
                Value::String("local grant revoked; provider revocation pending".to_string()),
            );
        }
    }
    Ok(Json(response))
}
