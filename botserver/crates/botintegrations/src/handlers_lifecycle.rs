use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::Value;

use crate::credential_ref;
use crate::credential_store::{self, VaultAuditEvent};
use crate::error::IntegrationError;
use crate::models;
use crate::repository as repo;
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

use crate::request::{parse_bot_id, parse_connection_id, split_rotation_secrets};

use super::handlers_connections::record_outcome;

fn encode_record(record: models::ConnectionRecord) -> Result<Value, IntegrationError> {
    serde_json::to_value(record)
        .map_err(|error| IntegrationError::Storage(format!("record encode failed: {error}")))
}

fn audit_credential_use(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    row: &crate::rows::ConnectionRow,
    user: &AuthenticatedUser,
    via: &str,
) {
    let Some(item_id) = credential_ref::vault_item_id_from_configuration(&row.configuration)
    else {
        return;
    };
    credential_store::audit_vault_event(
        conn,
        VaultAuditEvent {
            org_id: scope.org_id,
            item_id: Some(item_id),
            actor_user_id: Some(user.user_id),
            actor_email: user.email.as_deref(),
            action: "integration_accessed",
            allowed: true,
            reason: None,
            metadata: serde_json::json!({
                "connection_id": row.id.to_string(),
                "provider": row.provider_slug.clone(),
                "via": via,
            }),
        },
    );
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/test
///
/// Credential-envelope test: credentials are loaded strictly from Vault and the
/// stored configuration shape is validated. No outbound network call is
/// performed, so a passing result is recorded as `ready` — never as a verified
/// import. Provider access is proven by the first sync preview (#3523); the
/// setup pane keeps those two claims separate.
pub async fn test_connection(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;

    let row = {
        let mut conn = state.pool.get()?;
        repo::get_with_access(
            &mut conn, &scope, connection_uuid, user.is_admin(), repo::CredentialAccess::Reveal,
        )?
        .ok_or(IntegrationError::NotFound)?
    };

    match state.vault.load_strict(&row.vault_path).await {
        Err(error @ IntegrationError::VaultUnavailable) => {
            let mut conn = state.pool.get()?;
            if let Err(mark_error) =
                repo::mark_tested(&mut conn, &scope, connection_uuid, "unavailable")
            {
                log::error!("failed to mark test outcome for {connection_uuid}: {mark_error:?}");
            }
            record_outcome(
                &mut conn,
                &scope,
                Some(connection_uuid),
                "connection.tested",
                "failed",
                "medium",
                &serde_json::json!({
                    "provider": row.provider_slug,
                    "display_name": row.display_name,
                    "outcome_detail": "credential store unavailable"
                }),
            );
            Err(error)
        }
        Err(other) => Err(other),
        Ok(credentials) => {
            let shape_ok = credentials
                .as_object()
                .map(|entries| !entries.is_empty())
                .unwrap_or(false)
                && row.configuration.is_object();
            let provider_error = if shape_ok {
                match row.provider_slug.trim().to_ascii_lowercase().as_str() {
                    "bluesky" => crate::providers::bluesky::connection::verify_session(&credentials).await.err(),
                    "discord" => crate::providers::discord::connection::verify_connection(&credentials, &row.configuration).await.err(),
                    "threads" => crate::providers::threads::connection::verify_connection(&credentials, &row.configuration).await.err(),
                    "mastodon" => crate::providers::mastodon::connection::verify_connection(&credentials, &row.configuration).await.err(),
                    "google_business_profile" => crate::providers::google_business_profile::connection::verify_connection(&credentials, &row.configuration).await.err(),
                    "linkedin_organic" => crate::providers::linkedin_organic::connection::verify_connection(&credentials, &row.configuration).await.err(),
                    "telegram" => crate::providers::telegram::connection::verify_connection(&credentials, &row.configuration).await.err(),
                    "reddit" => crate::providers::reddit::connection::verify_connection(&credentials, &row.configuration).await.err(),
                    "brevo" => crate::providers::brevo::connection::verify_connection(&credentials).await.err(),
                    _ => None,
                }
            } else {
                None
            };
            let mut conn = state.pool.get()?;
            audit_credential_use(&mut conn, &scope, &row, &user, "test");
            if let Some(error) = provider_error {
                if let Err(mark_error) =
                    repo::mark_tested(&mut conn, &scope, connection_uuid, "failed")
                {
                    log::error!("failed to mark test outcome for {connection_uuid}: {mark_error:?}");
                }
                record_outcome(
                    &mut conn,
                    &scope,
                    Some(connection_uuid),
                    "connection.tested",
                    "failed",
                    "medium",
                    &serde_json::json!({
                        "provider": row.provider_slug,
                        "display_name": row.display_name,
                        "test_status": "failed",
                        "outcome_detail": "provider session rejected"
                    }),
                );
                return Err(error);
            }
            let test_status = if shape_ok { "ready" } else { "failed" };
            if let Err(mark_error) =
                repo::mark_tested(&mut conn, &scope, connection_uuid, test_status)
            {
                log::error!("failed to mark test outcome for {connection_uuid}: {mark_error:?}");
            }
            if shape_ok {
                record_outcome(
                    &mut conn,
                    &scope,
                    Some(connection_uuid),
                    "connection.tested",
                    "ok",
                    "low",
                    &serde_json::json!({
                        "provider": row.provider_slug,
                        "display_name": row.display_name,
                        "test_status": "ready",
                        "outcome_detail": "credential envelope validated; the first sync proves provider access"
                    }),
                );
                Ok(Json(serde_json::json!({
                    "id": connection_uuid.to_string(),
                    "outcome": "ready",
                    "detail": "credentials present and configuration shape valid; the first sync verifies provider access",
                })))
            } else {
                record_outcome(
                    &mut conn,
                    &scope,
                    Some(connection_uuid),
                    "connection.tested",
                    "failed",
                    "low",
                    &serde_json::json!({
                        "provider": row.provider_slug,
                        "display_name": row.display_name,
                        "outcome_detail": "invalid credential or configuration shape"
                    }),
                );
                Err(IntegrationError::Validation(
                    "stored credential envelope or configuration has an invalid shape".to_string(),
                ))
            }
        }
    }
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/sync
///
/// Verifies that the stored credential envelope is still available and
/// records a sync outcome for the connection. Provider-specific file imports
/// remain in the Files/Jobs surfaces; this confirms the connection is ready
/// for the next sync without claiming an import occurred.
pub async fn sync_connection(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let row = {
        let mut conn = state.pool.get()?;
        repo::get_with_access(
            &mut conn, &scope, connection_uuid, user.is_admin(), repo::CredentialAccess::Reveal,
        )?
        .ok_or(IntegrationError::NotFound)?
    };
    let credentials = state.vault.load_strict(&row.vault_path).await?;
    let shape_ok = credentials
        .as_object()
        .map(|entries| !entries.is_empty())
        .unwrap_or(false)
        && row.configuration.is_object();
    if !shape_ok {
        return Err(IntegrationError::Validation(
            "stored credential envelope or configuration has an invalid shape".to_string(),
        ));
    }
    let mut conn = state.pool.get()?;
    audit_credential_use(&mut conn, &scope, &row, &user, "sync");
    if let Err(mark_error) = repo::mark_tested(&mut conn, &scope, connection_uuid, "ready") {
        log::error!("failed to mark sync outcome for {connection_uuid}: {mark_error:?}");
    }
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_uuid),
        "connection.synced",
        "ok",
        "low",
        &serde_json::json!({
            "provider": row.provider_slug,
            "display_name": row.display_name,
            "outcome_detail": "credential envelope verified; connection is ready for its next sync"
        }),
    );
    Ok(Json(serde_json::json!({
        "id": connection_uuid.to_string(),
        "outcome": "synced",
        "status": "ready",
        "synced_at": chrono::Utc::now().to_rfc3339(),
        "detail": "Credentials verified; the connection is ready for its next sync.",
    })))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/rotate
pub async fn rotate(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let mut secrets = split_rotation_secrets(&body)?;

    let row = {
        let mut conn = state.pool.get()?;
        repo::get_with_access(
            &mut conn, &scope, connection_uuid, user.is_admin(), repo::CredentialAccess::Manage,
        )?
        .ok_or(IntegrationError::NotFound)?
    };

    if row.provider_slug.eq_ignore_ascii_case("bluesky")
        || row.provider_slug.eq_ignore_ascii_case("discord")
        || row.provider_slug.eq_ignore_ascii_case("threads")
        || row.provider_slug.eq_ignore_ascii_case("mastodon")
        || row.provider_slug.eq_ignore_ascii_case("linkedin_organic")
        || row.provider_slug.eq_ignore_ascii_case("google_business_profile")
        || row.provider_slug.eq_ignore_ascii_case("telegram")
        || row.provider_slug.eq_ignore_ascii_case("reddit")
        || row.provider_slug.eq_ignore_ascii_case("sendpulse")
        || row.provider_slug.eq_ignore_ascii_case("brevo")
    {
        let existing = state.vault.load_strict(&row.vault_path).await?;
        crate::request::merge_provider_rotation(&row.provider_slug, &mut secrets, &existing)?;
    }

    let vault_item_id = credential_ref::vault_item_id_from_configuration(&row.configuration);
    let vault_ref = vault_item_id.map(credential_ref::vault_ref_for_item);

    if let Some(item_id) = vault_item_id {
        // #4540 rotate the Vault-owned item in place. Every connection sharing
        // the item picks up the new version on its next read.
        state.vault.store_at(&row.vault_path, &secrets).await?;
        if row.provider_slug.eq_ignore_ascii_case("discord") {
            crate::discord_handlers::sync_auth_mode(&state, &scope, connection_uuid, &secrets)
                .await?;
        }
        let version = {
            let mut conn = state.pool.get()?;
            let version = credential_store::rotate_referenced_vault_item(
                &mut conn,
                scope.org_id,
                item_id,
                user.user_id,
                user.email.as_deref(),
                serde_json::json!({
                    "via": "integration_connection",
                    "connection_id": connection_uuid.to_string(),
                    "provider": row.provider_slug.clone(),
                }),
            )?
            .ok_or(IntegrationError::NotFound)?;
            repo::set_credential_version(&mut conn, &scope, connection_uuid, version)?;
            record_outcome(
                &mut conn,
                &scope,
                Some(connection_uuid),
                "connection.rotated",
                "ok",
                "medium",
                &serde_json::json!({
                    "provider": row.provider_slug.clone(),
                    "display_name": row.display_name.clone(),
                    "credential_version": version,
                    "vault_ref": vault_ref,
                }),
            );
            version
        };
        let mut conn = state.pool.get()?;
        let stored =
            repo::get_with_access(
                &mut conn, &scope, connection_uuid, user.is_admin(), repo::CredentialAccess::Reveal,
            )?
            .ok_or(IntegrationError::NotFound)?;
        let mut value = encode_record(stored.into_record())?;
        if let Some(object) = value.as_object_mut() {
            object.insert("credential_version".to_string(), Value::from(version));
        }
        return Ok(Json(value));
    }

    // Legacy connection without a Vault item reference keeps its historical
    // per-connection path behavior until it is migrated.
    state.vault.store(&scope, connection_uuid, &secrets).await?;
    if row.provider_slug.eq_ignore_ascii_case("discord") {
        crate::discord_handlers::sync_auth_mode(&state, &scope, connection_uuid, &secrets).await?;
    }

    let version = {
        let mut conn = state.pool.get()?;
        let version = repo::increment_credential_version(&mut conn, &scope, connection_uuid)?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "connection.rotated",
            "ok",
            "medium",
            &serde_json::json!({
                "provider": row.provider_slug,
                "display_name": row.display_name,
                "credential_version": version
            }),
        );
        version
    };

    let mut conn = state.pool.get()?;
    let stored =
        repo::get_with_access(
            &mut conn, &scope, connection_uuid, user.is_admin(), repo::CredentialAccess::Reveal,
        )?
        .ok_or(IntegrationError::NotFound)?;
    let mut value = encode_record(stored.into_record())?;
    if let Some(object) = value.as_object_mut() {
        object.insert("credential_version".to_string(), Value::from(version));
    }
    Ok(Json(value))
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/events
pub async fn list_events(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let mut conn = state.pool.get()?;
    if repo::get_with_access(&mut conn, &scope, connection_uuid, user.is_admin(), repo::CredentialAccess::Reveal)?.is_none() {
        return Err(IntegrationError::NotFound);
    }
    let events = repo::list_events(&mut conn, &scope, connection_uuid)?;
    let mut items = events
        .into_iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<Value>, _>>()
        .map_err(|error| IntegrationError::Storage(format!("event encode failed: {error}")))?;
    // #4390 — include sanitized receipt-trace events linked to this consented
    // connection so the existing connection history also explains receipts.
    crate::receipt_history::append_receipt_trace_events(&mut conn, &scope, connection_uuid, &mut items);
    Ok(Json(serde_json::json!({ "items": items })))
}

/// Agent type names for the three Vibe LLM slots. Each agent type resolves
/// its own provider (Settings → Vibe), so a branch can route Reasoning,
/// Agentic and Fast runs to different providers.
pub const VIBE_AGENT_TYPES: [&str; 3] = ["reasoning", "agentic", "fast"];

#[derive(Debug, Deserialize)]
pub struct UseForVibeRequest {
    /// One of `reasoning` | `agentic` | `fast` (defaults to `agentic`).
    agent: Option<String>,
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/use-for-vibe
///
/// Assigns an LLM integration connection to one of the three Vibe agent
/// slots (`reasoning` | `agentic` | `fast`, default `agentic`) for its bot.
/// Resolves the provider defaults (endpoint + model) from the catalog table,
/// loads the API key strictly from Vault, then persists the resolved
/// `vibe-llm-{agent}-*` config keys through `ConfigManager` — sensitive keys
/// land in the per-bot Vault path, the rest in `bot_configuration`. The Vibe
/// agent loop reads these keys with no further integration lookups.
pub async fn use_for_vibe(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    body: Option<Json<UseForVibeRequest>>,
) -> Result<Json<Value>, IntegrationError> {
    let agent = body
        .and_then(|Json(req)| req.agent)
        .unwrap_or_else(|| "agentic".to_string());
    if !VIBE_AGENT_TYPES.contains(&agent.as_str()) {
        return Err(IntegrationError::Validation(format!(
            "agent must be one of {}",
            VIBE_AGENT_TYPES.join(", ")
        )));
    }
    let prefix = format!("vibe-llm-{agent}-");

    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;

    let row = {
        let mut conn = state.pool.get()?;
        repo::get_with_access(
            &mut conn, &scope, connection_uuid, user.is_admin(), repo::CredentialAccess::Reveal,
        )?
        .ok_or(IntegrationError::NotFound)?
    };

    // OpenAI-compatible endpoints are configured by the operator (base URL +
    // model live in the connection configuration) rather than defaulted.
    let openai_compatible = row.provider_slug == crate::llm_providers::OPENAI_COMPATIBLE_SLUG;

    // Resolve the default endpoint/model, allowing per-connection overrides
    // from the stored configuration (used by OpenAI-compatible providers).
    let config_obj = row.configuration.as_object();
    let override_url = config_obj
        .and_then(|o| {
            o.get("endpoint")
                .or_else(|| o.get("base_url"))
                .or_else(|| o.get("url"))
        })
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let override_model = config_obj
        .and_then(|o| o.get("model"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let (default_url, default_model) = if openai_compatible {
        (
            override_url.map(str::to_string),
            override_model.map(str::to_string),
        )
    } else {
        let (url, model) = crate::llm_providers::llm_provider_defaults(&row.provider_slug)
            .ok_or_else(|| {
                IntegrationError::Validation(format!(
                    "connection is not an LLM provider: {}",
                    row.provider_slug
                ))
            })?;
        (
            Some(override_url.unwrap_or(url).to_string()),
            Some(override_model.unwrap_or(model).to_string()),
        )
    };

    if default_url.as_deref().unwrap_or("").trim().is_empty()
        || default_model.as_deref().unwrap_or("").trim().is_empty()
    {
        return Err(IntegrationError::Validation(
            "OpenAI-compatible connection requires an endpoint and a model".to_string(),
        ));
    }
    let default_url = default_url.unwrap_or_else(String::new);
    let default_model = default_model.unwrap_or_else(String::new);

    // #1654/#1656 — subscription providers are per-user accounts. They are
    // never copied into the bot's shared Vibe config: require a linked account
    // and persist only provider + model; the account token is resolved per run.
    let subscription = crate::llm_providers::is_subscription_provider(&row.provider_slug);
    if subscription && !subscription_account_linked(&state.pool, user.user_id, &row.provider_slug) {
        return Err(IntegrationError::Validation(format!(
            "Connect your {} account in Settings \u{2192} AI accounts first.",
            if row.provider_slug == crate::llm_providers::CLAUDE_CODE_SLUG {
                "Claude Code"
            } else if row.provider_slug == crate::llm_providers::CODEX_CLI_SLUG {
                "Codex"
            } else if row.provider_slug == crate::llm_providers::ANTIGRAVITY_SLUG {
                "Antigravity"
            } else {
                "ChatGPT plan"
            }
        )));
    }

    // Keyless providers (free gateway models) carry no Vault secret; the
    // connection may be stored without any secrets envelope at all.
    let api_key = if crate::llm_providers::llm_provider_keyless(&row.provider_slug) {
        String::new()
    } else {
        let credentials = state.vault.load_strict(&row.vault_path).await?;
        credentials
            .as_object()
            .and_then(|entries| {
                // Accept either the canonical `api_key` field or a generic `key`.
                entries
                    .get("api_key")
                    .or_else(|| entries.get("key"))
                    .and_then(|v| v.as_str())
            })
            .filter(|k| !k.is_empty())
            .ok_or_else(|| {
                IntegrationError::Validation("connection has no stored API key".to_string())
            })?
            .to_string()
    };

    let config = botcore::config::ConfigManager::new(state.pool.clone());
    let write = |key: &str, value: &str| {
        config.set_config(&bot_uuid, key, value).map_err(|e| {
            botlog::safe_error!("use_for_vibe: cannot persist {key} for {bot_uuid}: {e}");
            IntegrationError::Storage(format!("cannot persist {key}"))
        })
    };
    write(&format!("{prefix}provider"), &row.provider_slug)?;
    write(&format!("{prefix}model"), &default_model)?;
    if !subscription {
        write(&format!("{prefix}url"), &default_url)?;
        write(&format!("{prefix}key"), &api_key)?;
    }

    let mut conn = state.pool.get()?;
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_uuid),
        "connection.used_for_vibe",
        "ok",
        "low",
        &serde_json::json!({
            "provider": row.provider_slug,
            "agent": agent,
            "model": default_model,
            "subscription": subscription,
        }),
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "agent": agent,
        "provider": row.provider_slug,
        "model": default_model,
        "url": if subscription { "" } else { &default_url },
    })))
}

/// Reads `user_llm_accounts` directly: botintegrations must not depend on the
/// botserver binary crate, and the table is the shared contract.
fn subscription_account_linked(
    pool: &botcore::shared::utils::DbPool,
    user_id: uuid::Uuid,
    provider: &str,
) -> bool {
    use diesel::prelude::*;
    use diesel::sql_types::{Bool, Text, Uuid as DieselUuid};

    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Bool)]
        linked: bool,
    }
    let Ok(mut conn) = pool.get() else {
        return false;
    };
    diesel::sql_query(
        "SELECT EXISTS (SELECT 1 FROM user_llm_accounts \
         WHERE user_id = $1 AND provider = $2 AND status = 'linked') AS linked",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(provider)
    .load::<Row>(&mut conn)
    .ok()
    .and_then(|rows| rows.into_iter().next())
    .map(|row| row.linked)
    .unwrap_or(false)
}
