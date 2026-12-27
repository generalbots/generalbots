//! Worker route for queued Discord publishing receipts (#4589).
//!
//! The HTTP enqueue route stores a queued receipt without touching Vault. This
//! authenticated route loads the active Discord connection's Vault envelope,
//! runs due Discord receipts through the shared worker, and appends the
//! terminal per-destination receipt on success or explicit failure.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde_json::{json, Value};

use crate::error::IntegrationError;
use crate::providers::discord::publish::DiscordPublishAdapter;
use crate::providers::discord::{DiscordCredentials, DiscordProvider};
use crate::publishing::{
    append_receipt, load_entries, process_due_entries, PublishAdapter, PublishOutbox,
    PublishStatus,
};
use crate::repository;
use crate::request::parse_bot_id;
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

/// POST /api/bots/:bot_id/publishing/outbox/process
pub async fn process_discord_outbox(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = Utc::now();
    let entries = {
        let mut conn = state.pool.get()?;
        load_entries(&mut conn, &scope, None)?
    };
    let mut outbox = PublishOutbox::new();
    for entry in entries {
        if entry.receipt.destination.as_str() == "discord"
            && entry.receipt.status == PublishStatus::Queued
        {
            outbox.hydrate(entry);
        }
    }
    let due = outbox.due(now);
    if due.is_empty() {
        return Ok(Json(json!({ "processed": [], "items": [] })));
    }
    let row = {
        let mut conn = state.pool.get()?;
        repository::find_active_by_provider(&mut conn, &scope, "discord")?
    }
    .ok_or_else(|| {
        IntegrationError::Validation(
            "connect Discord in Integrations before processing its publishing outbox".to_string(),
        )
    })?;
    let envelope = state.vault.load_strict(&row.vault_path).await?;
    let credentials = DiscordCredentials::from_stored(&envelope, &row.configuration)
        .map_err(|_| {
            IntegrationError::Validation(
                "Discord stored webhook URL or bot token is invalid".to_string(),
            )
        })?;
    let adapter = Arc::new(DiscordPublishAdapter::with_provider(
        DiscordProvider::new(),
        credentials,
    ));
    let mut adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    adapters.insert("discord".to_string(), adapter);
    let processed = process_due_entries(&mut outbox, &adapters, now).await;
    let mut items = Vec::new();
    if !processed.is_empty() {
        let mut conn = state.pool.get()?;
        for id in &processed {
            if let Some(entry) = outbox.get(*id) {
                append_receipt(&mut conn, &scope, entry)?;
                items.push(entry.receipt.clone());
            }
        }
    }
    Ok(Json(json!({
        "processed": processed,
        "items": items,
    })))
}
