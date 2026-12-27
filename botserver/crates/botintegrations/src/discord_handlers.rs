//! Discord guild/channel discovery and target selection (#4589).
//!
//! Credentials are always loaded strictly from Vault and never returned.
//! Discovery only works for bot-token connections because webhook URLs target
//! a fixed channel; selecting a channel verifies it is a writable text or
//! announcement channel inside the chosen guild before persisting it.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::providers::discord::{
    connection::DiscordCredentials, resolve_writable_channel, DiscordProvider,
};
use crate::repository as repo;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

#[derive(Debug, Deserialize)]
pub struct DiscordChannelSelection {
    pub guild_id: Option<String>,
    pub channel_id: String,
}

fn validate_id(raw: &str, field: &str) -> Result<String, IntegrationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 32
        || !trimmed.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(IntegrationError::Validation(format!(
            "{field} must be a numeric Discord id"
        )));
    }
    Ok(trimmed.to_string())
}

fn selected_configuration(row: &crate::rows::ConnectionRow) -> Value {
    let config = row.configuration.as_object();
    let read = |key: &str| {
        config
            .and_then(|object| object.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    json!({
        "auth_mode": read("auth_mode"),
        "guild_id": read("guild_id"),
        "channel_id": read("channel_id"),
    })
}

async fn load_discord(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<(crate::rows::ConnectionRow, DiscordCredentials), IntegrationError> {
    let row = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, scope, connection_id)?.ok_or(IntegrationError::NotFound)?
    };
    if !row.provider_slug.eq_ignore_ascii_case("discord") {
        return Err(IntegrationError::Validation(
            "connection is not a Discord destination".to_string(),
        ));
    }
    let envelope = state.vault.load_strict(&row.vault_path).await?;
    let credentials = DiscordCredentials::from_stored(&envelope, &row.configuration).map_err(
        |_| {
            IntegrationError::Validation(
                "Discord stored webhook URL or bot token is invalid".to_string(),
            )
        },
    )?;
    Ok((row, credentials))
}

fn require_bot_token(credentials: &DiscordCredentials) -> Result<&str, IntegrationError> {
    credentials.bot_token.as_deref().ok_or_else(|| {
        IntegrationError::Validation(
            "Discord channel discovery requires a bot token; webhooks post to their fixed channel"
                .to_string(),
        )
    })
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/discord/guilds
pub async fn list_guilds(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let (row, credentials) = load_discord(&state, &scope, connection_uuid).await?;
    let token = require_bot_token(&credentials)?;
    let provider = DiscordProvider::new();
    let guilds = crate::providers::discord::list_guilds(&provider, token)
        .await
        .map_err(IntegrationError::Validation)?;
    let items: Vec<Value> = guilds
        .into_iter()
        .map(|guild| {
            json!({
                "id": guild.id,
                "name": guild.name,
                "icon": guild.icon,
            })
        })
        .collect();
    Ok(Json(json!({
        "connection_id": connection_uuid.to_string(),
        "provider": "discord",
        "selected": selected_configuration(&row),
        "items": items,
    })))
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/discord/guilds/:guild_id/channels
pub async fn list_channels(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id, guild_id)): Path<(String, String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let guild_id = validate_id(&guild_id, "guild_id")?;
    let (_row, credentials) = load_discord(&state, &scope, connection_uuid).await?;
    let token = require_bot_token(&credentials)?;
    let provider = DiscordProvider::new();
    let channels = crate::providers::discord::list_writable_channels(&provider, token, &guild_id)
        .await
        .map_err(IntegrationError::Validation)?;
    let items: Vec<Value> = channels
        .into_iter()
        .map(|channel| {
            json!({
                "id": channel.id,
                "name": channel.name,
                "type": channel.channel_type,
                "guild_id": channel.guild_id,
                "parent_id": channel.parent_id,
                "position": channel.position,
                "topic": channel.topic,
            })
        })
        .collect();
    Ok(Json(json!({
        "connection_id": connection_uuid.to_string(),
        "provider": "discord",
        "guild_id": guild_id,
        "items": items,
    })))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/discord/channel
pub async fn select_channel(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(body): Json<DiscordChannelSelection>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let channel_id = validate_id(&body.channel_id, "channel_id")?;
    let requested_guild = match body.guild_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_id(raw, "guild_id")?),
        _ => None,
    };
    let (_row, credentials) = load_discord(&state, &scope, connection_uuid).await?;
    let token = require_bot_token(&credentials)?;
    let provider = DiscordProvider::new();
    let channel = resolve_writable_channel(
        &provider,
        token,
        requested_guild.as_deref(),
        &channel_id,
    )
    .await
    .map_err(IntegrationError::Validation)?;
    if let (Some(configured), Some(actual)) = (
        credentials.guild_id.as_deref(),
        channel.guild_id.as_deref(),
    ) {
        if configured != actual {
            return Err(IntegrationError::Validation(
                "Discord channel does not belong to the selected guild".to_string(),
            ));
        }
    }
    let resolved_guild = requested_guild
        .clone()
        .or_else(|| channel.guild_id.clone());
    {
        let mut conn = state.pool.get()?;
        repo::set_configuration_flag(
            &mut conn,
            &scope,
            connection_uuid,
            "channel_id",
            &json!(channel_id.clone()),
        )?;
        if let Some(guild_id) = resolved_guild.as_ref() {
            repo::set_configuration_flag(
                &mut conn,
                &scope,
                connection_uuid,
                "guild_id",
                &json!(guild_id),
            )?;
        }
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "discord.channel_selected",
            "ok",
            "low",
            &json!({
                "provider": "discord",
                "channel_id": channel_id.clone(),
                "guild_id": resolved_guild.clone(),
            }),
        );
    }
    let record = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?
            .into_record()
    };
    let channel_json = json!({
        "id": channel.id,
        "name": channel.name,
        "type": channel.channel_type,
    });
    let selected = json!({
        "auth_mode": "bot",
        "channel_id": channel_id.clone(),
        "guild_id": resolved_guild.clone(),
    });
    Ok(Json(json!({
        "connection": record,
        "channel": channel_json,
        "channel_id": channel_id,
        "guild_id": resolved_guild,
        "selected": selected,
    })))
}

/// Keeps the non-secret `auth_mode` marker aligned when a Discord rotation
/// switches between webhook and bot-token credentials.
pub(crate) async fn sync_auth_mode(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
    secrets: &Value,
) -> Result<(), IntegrationError> {
    let Some(mode) = crate::providers::discord::auth_mode_for_envelope(secrets) else {
        return Ok(());
    };
    let mut conn = state.pool.get()?;
    let previous_mode = repo::get(&mut conn, scope, connection_id)?
        .and_then(|row| {
            row.configuration
                .get("auth_mode")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default();
    if mode == "webhook" && previous_mode == "bot" {
        repo::set_configuration_flag(&mut conn, scope, connection_id, "channel_id", &Value::Null)?;
        repo::set_configuration_flag(&mut conn, scope, connection_id, "guild_id", &Value::Null)?;
    }
    repo::set_configuration_flag(
        &mut conn,
        scope,
        connection_id,
        "auth_mode",
        &json!(mode),
    )?;
    Ok(())
}
