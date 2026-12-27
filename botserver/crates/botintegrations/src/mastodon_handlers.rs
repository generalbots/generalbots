//! Mastodon account verification endpoint (#4587).
//!
//! Verifies stored Mastodon credentials against the connection's pinned
//! instance and returns only sanitized account metadata. The access token is
//! loaded strictly from Vault and is never returned, logged or echoed.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::{json, Value};

use crate::error::IntegrationError;
use crate::providers::mastodon;
use crate::repository as repo;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

/// GET /api/bots/:bot_id/integration-connections/:connection_id/mastodon/account
pub async fn get_account(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let row = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, &scope, connection_uuid)?.ok_or(IntegrationError::NotFound)?
    };
    if !row.provider_slug.eq_ignore_ascii_case("mastodon") {
        return Err(IntegrationError::Validation(
            "connection is not a Mastodon destination".to_string(),
        ));
    }
    let envelope = state.vault.load_strict(&row.vault_path).await?;
    let account = mastodon::connection::fetch_account(&envelope, &row.configuration).await?;
    Ok(Json(json!({
        "connection_id": connection_uuid.to_string(),
        "provider": "mastodon",
        "instance": account.instance,
        "verified": true,
        "account": {
            "id": account.id,
            "username": account.username,
            "acct": account.acct,
            "display_name": account.display_name,
            "url": account.url,
        },
    })))
}
