//! Telegram channel/group discovery and target selection (#4582).
//!
//! Credentials are always loaded strictly from Vault and never returned.
//! Discovery lists channels and groups where the bot can post; selecting a
//! chat verifies the chat kind and bot posting rights (`getChat` +
//! `getChatMember`) before persisting `chat_id` in connection configuration.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::providers::telegram::{
    connection::TelegramCredentials, list_chats as discover_chats, resolve_chat, TelegramProvider,
};
use crate::repository as repo;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

#[derive(Debug, Deserialize)]
pub struct TelegramChatSelection {
    pub chat_id: String,
}

fn selected_configuration(row: &crate::rows::ConnectionRow) -> Value {
    let config = row.configuration.as_object();
    let read = |key: &str| {
        config
            .and_then(|object| object.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let chat_id = read("chat_id").or_else(|| read("channel_id"));
    json!({ "chat_id": chat_id })
}

async fn load_telegram(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<(crate::rows::ConnectionRow, TelegramCredentials), IntegrationError> {
    let row = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, scope, connection_id)?.ok_or(IntegrationError::NotFound)?
    };
    if !row.provider_slug.eq_ignore_ascii_case("telegram") {
        return Err(IntegrationError::Validation(
            "connection is not a Telegram destination".to_string(),
        ));
    }
    let envelope = state.vault.load_strict(&row.vault_path).await?;
    let credentials = TelegramCredentials::from_stored(&envelope, &row.configuration).map_err(
        |_| {
            IntegrationError::Validation(
                "Telegram stored bot token or chat id is invalid".to_string(),
            )
        },
    )?;
    Ok((row, credentials))
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/telegram/chats
pub async fn list_chats(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let (row, credentials) = load_telegram(&state, &scope, connection_uuid).await?;
    let provider = TelegramProvider::new();
    let chats = discover_chats(&provider, &credentials.bot_token)
        .await
        .map_err(IntegrationError::Validation)?;
    let items: Vec<Value> = chats
        .into_iter()
        .map(|chat| {
            json!({
                "id": chat.id.to_string(),
                "type": chat.chat_type,
                "title": chat.title,
                "username": chat.username,
            })
        })
        .collect();
    Ok(Json(json!({
        "connection_id": connection_uuid.to_string(),
        "provider": "telegram",
        "selected": selected_configuration(&row),
        "items": items,
    })))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/telegram/chat
pub async fn select_chat(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(body): Json<TelegramChatSelection>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let requested_chat = body.chat_id.trim();
    if requested_chat.is_empty() {
        return Err(IntegrationError::Validation(
            "chat_id is required; select a channel or group".to_string(),
        ));
    }
    let (_row, credentials) = load_telegram(&state, &scope, connection_uuid).await?;
    let provider = TelegramProvider::new();
    let chat = resolve_chat(&provider, &credentials.bot_token, requested_chat)
        .await
        .map_err(IntegrationError::Validation)?;
    let resolved_chat_id = chat.id.to_string();
    {
        let mut conn = state.pool.get()?;
        repo::set_configuration_flag(
            &mut conn,
            &scope,
            connection_uuid,
            "chat_id",
            &json!(resolved_chat_id.clone()),
        )?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "telegram.chat_selected",
            "ok",
            "low",
            &json!({
                "provider": "telegram",
                "chat_id": resolved_chat_id.clone(),
                "chat_type": chat.chat_type.clone(),
            }),
        );
    }
    let record = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?
            .into_record()
    };
    let chat_json = json!({
        "id": resolved_chat_id.clone(),
        "type": chat.chat_type,
        "title": chat.title,
        "username": chat.username,
    });
    let selected = json!({ "chat_id": resolved_chat_id.clone() });
    Ok(Json(json!({
        "connection": record,
        "chat": chat_json,
        "chat_id": resolved_chat_id,
        "selected": selected,
    })))
}
