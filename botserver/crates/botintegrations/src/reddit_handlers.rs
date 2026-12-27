//! Reddit subreddit discovery and selection handlers (#4588).
//!
//! Credentials are loaded strictly from the connection's Vault envelope and
//! never returned. Subreddit discovery lists subscribed subreddits; selection
//! verifies the subreddit exists and the account is not banned before
//! persisting the non-secret target in connection configuration.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::providers::reddit::{
    normalize_subreddit_name, oauth_transport, selected_configuration, RedditClient,
    RedditCredentials,
};
use crate::repository as repo;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

#[derive(Debug, Deserialize)]
pub struct RedditSubredditSelection {
    pub subreddit: String,
}

async fn load_reddit(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<(crate::rows::ConnectionRow, RedditCredentials), IntegrationError> {
    let row = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, scope, connection_id)?.ok_or(IntegrationError::NotFound)?
    };
    if !row.provider_slug.eq_ignore_ascii_case("reddit") {
        return Err(IntegrationError::Validation(
            "connection is not a Reddit destination".to_string(),
        ));
    }
    let envelope = state.vault.load_strict(&row.vault_path).await?;
    let credentials = RedditCredentials::from_stored(&envelope, &row.configuration).map_err(
        |_| {
            IntegrationError::Validation(
                "Reddit stored OAuth token or selected subreddit is invalid".to_string(),
            )
        },
    )?;
    Ok((row, credentials))
}

fn map_provider_error(error: String) -> IntegrationError {
    if error.starts_with("invalid_request:") {
        return IntegrationError::Validation(
            error.trim_start_matches("invalid_request:").trim().to_string(),
        );
    }
    if error.starts_with("not_found:") {
        return IntegrationError::Validation(
            "Reddit subreddit was not found; select another subreddit".to_string(),
        );
    }
    if error.starts_with("authentication_failed:") || error.starts_with("permission_denied:") {
        return IntegrationError::Validation(
            "Reddit rejected the stored OAuth token; reconnect Reddit in Integrations".to_string(),
        );
    }
    if error.starts_with("rate_limited:") {
        return IntegrationError::Validation(
            "Reddit rate limited subreddit discovery; try again shortly".to_string(),
        );
    }
    IntegrationError::ProviderUnavailable
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddits
pub async fn list_subreddits(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let (row, credentials) = load_reddit(&state, &scope, connection_uuid).await?;
    let client = RedditClient::new(oauth_transport());
    let items = client
        .list_subscribed_subreddits(&credentials, 100)
        .await
        .map_err(map_provider_error)?;
    let items: Vec<Value> = items
        .into_iter()
        .map(|item| {
            json!({
                "id": item.id,
                "name": item.name,
                "title": item.title,
                "subreddit_type": item.subreddit_type,
                "subscribers": item.subscribers,
                "public_description": item.public_description,
            })
        })
        .collect();
    Ok(Json(json!({
        "connection_id": connection_uuid.to_string(),
        "provider": "reddit",
        "selected": selected_configuration(&row.configuration),
        "items": items,
    })))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddit
pub async fn select_subreddit(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(body): Json<RedditSubredditSelection>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let subreddit = normalize_subreddit_name(&body.subreddit)
        .map_err(IntegrationError::Validation)?;
    let (_row, credentials) = load_reddit(&state, &scope, connection_uuid).await?;
    let client = RedditClient::new(oauth_transport());
    let about = client
        .get_subreddit_about(&credentials, &subreddit)
        .await
        .map_err(map_provider_error)?;
    if about.user_is_banned.unwrap_or(false) {
        return Err(IntegrationError::Validation(format!(
            "Reddit account is banned from r/{}",
            about.display_name
        )));
    }
    {
        let mut conn = state.pool.get()?;
        repo::set_configuration_flag(
            &mut conn,
            &scope,
            connection_uuid,
            "subreddit",
            &json!(subreddit.clone()),
        )?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "reddit.subreddit_selected",
            "ok",
            "low",
            &json!({
                "provider": "reddit",
                "outcome_detail": format!("selected r/{subreddit}"),
            }),
        );
    }
    let record = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?
            .into_record()
    };
    Ok(Json(json!({
        "connection": record,
        "subreddit": {
            "name": about.display_name,
            "title": about.title,
            "subreddit_type": about.subreddit_type,
            "submission_type": about.submission_type,
            "allow_images": about.allow_images,
            "over18": about.over18,
        },
        "selected": {
            "subreddit": subreddit,
        },
    })))
}
