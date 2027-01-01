use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::Value;
use uuid::Uuid;

use crate::banking_handlers;
use crate::credential_ref;
use crate::credential_store::{self, VaultAuditEvent};
use crate::error::IntegrationError;
use crate::request::{parse_bot_id, parse_connection_id, split_request};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::secrets::build_connection_path;
use crate::state::IntegrationState;
use crate::{models, repository};

pub(crate) fn record_outcome(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Option<Uuid>,
    event_type: &str,
    outcome: &str,
    risk_level: &str,
    metadata: &Value,
) {
    let event = repository::NewConnectionEvent {
        connection_id,
        actor_user_id: scope.owner_user_id(),
        event_type,
        outcome,
        risk_level,
        metadata,
    };
    if let Err(error) = repository::record_event(conn, scope, &event) {
        log::error!("failed to append integration connection event {event_type}: {error:?}");
    }
}

fn record_to_value(record: models::ConnectionRecord) -> Result<Value, IntegrationError> {
    serde_json::to_value(record)
        .map_err(|e| IntegrationError::Storage(format!("record encode failed: {e}")))
}

/// POST /api/bots/:bot_id/integration-connections
pub async fn create(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let parsed = split_request(&body)?;

    {
        let mut conn = state.pool.get()?;
        if repository::find_active_by_provider(&mut conn, &scope, &parsed.provider_slug)?.is_some()
        {
            record_outcome(
                &mut conn,
                &scope,
                None,
                "connection.create_denied",
                "denied",
                "low",
                &serde_json::json!({ "provider": parsed.provider_slug }),
            );
            return Err(IntegrationError::Conflict);
        }
    }

    let connection_id = Uuid::new_v4();
    let vault_path = build_connection_path(&scope, connection_id);

    // #4540 credentials are owned by Vault. A connection either references an
    // existing accessible vault_items row or creates a new one through the
    // secrets manager; the connection configuration never carries plaintext.
    let existing_item_ref =
        credential_ref::checked_vault_item_id(&parsed.configuration)?;
    let has_secrets = parsed
        .secrets
        .as_object()
        .map(|envelope| !envelope.is_empty())
        .unwrap_or(false);
    if existing_item_ref.is_some() && has_secrets {
        return Err(IntegrationError::Validation(
            "choose an existing Vault item or enter new credential values, not both".to_string(),
        ));
    }

    let base_configuration = parsed.configuration.clone();
    let mut created_item: Option<Uuid> = None;
    let vault_item_id = match existing_item_ref {
        Some(item_id) => {
            let mut conn = state.pool.get()?;
            let item = credential_store::find_accessible_vault_item(
                &mut conn,
                scope.org_id,
                user.user_id,
                user.is_admin(),
                item_id,
            )?
            .ok_or(IntegrationError::NotFound)?;
            if !item.secret_present {
                return Err(IntegrationError::Validation(
                    "selected Vault item has no stored secret".to_string(),
                ));
            }
            credential_store::audit_vault_event(
                &mut conn,
                VaultAuditEvent {
                    org_id: scope.org_id,
                    item_id: Some(item.id),
                    actor_user_id: Some(user.user_id),
                    actor_email: user.email.as_deref(),
                    action: "integration_linked",
                    allowed: true,
                    reason: Some("connection_create"),
                    metadata: serde_json::json!({
                        "connection_id": connection_id.to_string(),
                        "provider": parsed.provider_slug.clone(),
                    }),
                },
            );
            Some(item.id)
        }
        None if has_secrets => {
            let item_id = Uuid::new_v4();
            let item_path = state
                .vault
                .store_vault_item_secret(item_id, &parsed.secrets)
                .await?;
            created_item = Some(item_id);
            let item_name = credential_ref::credential_item_name(&parsed.display_name, &parsed.provider_slug);
            let mut conn = state.pool.get()?;
            if let Err(error) = credential_store::insert_integration_vault_item(
                &mut conn,
                &scope,
                item_id,
                &item_name,
                &parsed.provider_slug,
                &item_path,
                true,
            ) {
                drop(conn);
                if let Err(cleanup) = state.vault.delete_vault_item_secret(item_id).await {
                    log::error!("orphan Vault item cleanup failed for {item_id}: {cleanup:?}");
                }
                return Err(error);
            }
            credential_store::audit_vault_event(
                &mut conn,
                VaultAuditEvent {
                    org_id: scope.org_id,
                    item_id: Some(item_id),
                    actor_user_id: Some(user.user_id),
                    actor_email: user.email.as_deref(),
                    action: "create",
                    allowed: true,
                    reason: None,
                    metadata: serde_json::json!({
                        "source": "integration",
                        "provider": parsed.provider_slug.clone(),
                        "connection_id": connection_id.to_string(),
                    }),
                },
            );
            Some(item_id)
        }
        None => None,
    };
    let configuration = match vault_item_id {
        Some(item_id) => credential_ref::with_vault_reference(&base_configuration, item_id),
        None => base_configuration,
    };

    let granted_scopes = serde_json::to_value(&parsed.granted_scopes)
        .map_err(|error| IntegrationError::Storage(format!("scopes encode failed: {error}")))?;
    let insert = repository::NewConnectionInsert {
        connection_id,
        provider_slug: &parsed.provider_slug,
        display_name: &parsed.display_name,
        auth_kind: &parsed.auth_kind,
        vault_path: &vault_path,
        granted_scopes: &granted_scopes,
        visibility: &parsed.visibility,
        configuration: &configuration,
        expires_at: parsed.expires_at,
    };
    let insert_result = {
        let mut conn = state.pool.get()?;
        repository::insert(&mut conn, &scope, &insert)
    };
    if let Err(error) = insert_result {
        // Only the brand-new item created by this failed request is rolled
        // back; an existing Vault credential is never touched.
        if let Some(item_id) = created_item {
            let removed = state.pool.get().map_err(IntegrationError::from).and_then(|mut conn| {
                credential_store::delete_vault_item_record(&mut conn, scope.org_id, item_id)
            });
            match removed {
                Ok(true) => {
                    if let Err(cleanup) = state.vault.delete_vault_item_secret(item_id).await {
                        log::error!("orphan Vault item secret cleanup failed for {item_id}: {cleanup:?}");
                    }
                }
                Ok(false) => {}
                Err(cleanup) => log::error!("Vault metadata cleanup failed: {cleanup:?}"),
            }
        }
        return Err(error);
    }

    let mut conn = state.pool.get()?;
    let vault_ref = vault_item_id.map(credential_ref::vault_ref_for_item);
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_id),
        "connection.created",
        "ok",
        "low",
        &serde_json::json!({
            "provider": parsed.provider_slug,
            "display_name": parsed.display_name,
            "auth_kind": parsed.auth_kind,
            "visibility": parsed.visibility,
            "scope_count": parsed.granted_scopes.len(),
            "status": "active",
            "vault_ref": vault_ref,
            "vault_owned": vault_item_id.is_some(),
        }),
    );
    let stored =
        repository::get_with_access(
            &mut conn, &scope, connection_id, user.is_admin(), repository::CredentialAccess::Reveal,
        )?
        .ok_or(IntegrationError::NotFound)?;
    Ok(Json(record_to_value(stored.into_record())?))
}

/// GET /api/bots/:bot_id/integration-connections
pub async fn list(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let mut conn = state.pool.get()?;
    let rows = repository::list(&mut conn, &scope, false)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let connection_id = row.id;
        let mut value = record_to_value(row.into_record())?;
        banking_handlers::attach_consent(&mut conn, &scope, connection_id, &mut value);
        items.push(value);
    }
    Ok(Json(serde_json::json!({ "items": items })))
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id
pub async fn get_one(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let mut conn = state.pool.get()?;
    let stored =
        repository::get_with_access(
            &mut conn, &scope, connection_uuid, user.is_admin(), repository::CredentialAccess::Reveal,
        )?
        .ok_or(IntegrationError::NotFound)?;
    let mut value = record_to_value(stored.into_record())?;
    banking_handlers::attach_consent(&mut conn, &scope, connection_uuid, &mut value);
    Ok(Json(value))
}

/// DELETE /api/bots/:bot_id/integration-connections/:connection_id
pub async fn remove(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;

    let (vault_path, provider_slug, configuration, display_name, vault_item_id) = {
        let mut conn = state.pool.get()?;
        let stored = repository::get_for_detach(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        let vault_item_id =
            credential_ref::vault_item_id_from_configuration(&stored.configuration);
        let vault_ref = vault_item_id.map(credential_ref::vault_ref_for_item);
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "connection.deleted",
            "ok",
            "medium",
            &serde_json::json!({
                "provider": stored.provider_slug.clone(),
                "display_name": stored.display_name.clone(),
                "reason": "deleted by owner",
                "vault_ref": vault_ref,
                "vault_owned": vault_item_id.is_some(),
                "vault_retained": true,
            }),
        );
        (
            stored.vault_path,
            stored.provider_slug,
            stored.configuration,
            stored.display_name,
            vault_item_id,
        )
    };
    if vault_item_id.is_none() && provider_slug.eq_ignore_ascii_case("plaid") {
        let _ = crate::plaid_http::revoke_plaid_item(
            &state,
            &vault_path,
            &configuration,
            connection_uuid,
        )
        .await;
    }

    // #4540 deleting a connection detaches the Vault reference; the Vault
    // item and its secret stay intact. A legacy per-connection secret is
    // mapped to a vault_items row first so it remains discoverable too.
    let mut retained_item_id = vault_item_id;
    if retained_item_id.is_none() {
        match state.vault.load_strict(&vault_path).await {
            Ok(secret) => {
                let present = secret
                    .as_object()
                    .map(|entries| !entries.is_empty())
                    .unwrap_or(false);
                if present {
                    if let Ok(mut conn) = state.pool.get() {
                        match credential_store::ensure_legacy_vault_item(
                            &mut conn,
                            &scope,
                            connection_uuid,
                            &vault_path,
                            &display_name,
                            &provider_slug,
                            true,
                        ) {
                            Ok(Some(item_id)) => {
                                retained_item_id = Some(item_id);
                                credential_store::audit_vault_event(
                                    &mut conn,
                                    VaultAuditEvent {
                                        org_id: scope.org_id,
                                        item_id: Some(item_id),
                                        actor_user_id: Some(user.user_id),
                                        actor_email: user.email.as_deref(),
                                        action: "integration_linked",
                                        allowed: true,
                                        reason: Some("connection_delete"),
                                        metadata: serde_json::json!({
                                            "connection_id": connection_uuid.to_string(),
                                            "provider": provider_slug.clone(),
                                        }),
                                    },
                                );
                            }
                            Ok(None) => {}
                            Err(error) => log::error!(
                                "failed to preserve legacy credential for {connection_uuid}: {error:?}"
                            ),
                        }
                    }
                }
            }
            Err(error) => log::warn!(
                "could not inspect legacy credential before deleting {connection_uuid}; \
                 the secret is kept: {error:?}"
            ),
        }
    }

    let deleted = {
        let mut conn = state.pool.get()?;
        repository::delete_row(&mut conn, &scope, connection_uuid)?
    };
    if !deleted {
        return Err(IntegrationError::NotFound);
    }

    // #1818: disconnecting/replacing must update the bot's LLM config. Clear any
    // Vibe agent slot still pointing at this provider slug.
    clear_vibe_slots_for_provider(&state.pool, &bot_uuid, &provider_slug);

    if let Some(item_id) = retained_item_id {
        if let Ok(mut conn) = state.pool.get() {
            credential_store::audit_vault_event(
                &mut conn,
                VaultAuditEvent {
                    org_id: scope.org_id,
                    item_id: Some(item_id),
                    actor_user_id: Some(user.user_id),
                    actor_email: user.email.as_deref(),
                    action: "integration_detached",
                    allowed: true,
                    reason: Some("connection_deleted"),
                    metadata: serde_json::json!({
                        "connection_id": connection_uuid.to_string(),
                        "provider": provider_slug.clone(),
                    }),
                },
            );
        }
    }

    Ok(Json(serde_json::json!({
        "id": connection_uuid.to_string(),
        "deleted": true,
        "vault_ref": retained_item_id.map(credential_ref::vault_ref_for_item),
        "vault_retained": retained_item_id.is_some(),
    })))
}

fn clear_vibe_slots_for_provider(
    pool: &botcore::shared::utils::DbPool,
    bot_id: &uuid::Uuid,
    provider_slug: &str,
) {
    let config = botcore::config::ConfigManager::new(pool.clone());
    for agent in ["reasoning", "agentic", "fast"] {
        let key = format!("vibe-llm-{agent}-provider");
        let current = config
            .get_config(bot_id, &key, Some(""))
            .unwrap_or_else(|_| String::new());
        if current.trim() != provider_slug {
            continue;
        }
        for suffix in ["provider", "url", "model", "key"] {
            let key = format!("vibe-llm-{agent}-{suffix}");
            if let Err(e) = config.set_config(bot_id, &key, "") {
                log::warn!("failed to clear vibe config key {key}: {e}");
            }
        }
    }
}
