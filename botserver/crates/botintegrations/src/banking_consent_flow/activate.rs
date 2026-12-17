use axum::response::Response;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{binding_from_scope, event_metadata, save_consent};
use crate::banking_core::{BankingConsent, ConsentGrant, ConsentStatus};
use crate::banking_store::{finish_request, BankingAuthorizationRequest};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

use super::common::{mark_failed, redirect_to_catalog};

pub(super) struct Activation {
    pub connection_uuid: Uuid,
    pub pending: BankingAuthorizationRequest,
    pub existing_consent: Option<BankingConsent>,
    pub token_body: Value,
    pub has_oauth_config: bool,
    pub accounts: Vec<String>,
    pub scopes: Vec<String>,
    pub now: DateTime<Utc>,
}

pub(super) async fn activate(
    state: &IntegrationState,
    scope: &ConnectionScope,
    input: Activation,
) -> Result<Response, IntegrationError> {
    let Activation {
        connection_uuid,
        pending,
        existing_consent,
        token_body,
        has_oauth_config,
        accounts,
        scopes,
        now,
    } = input;
    let row = {
        let mut conn = state.pool.get()?;
        let row = crate::repository::get(&mut conn, scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        if !row.provider_slug.eq_ignore_ascii_case(&pending.provider_slug) {
            return Err(IntegrationError::Conflict);
        }
        row
    };

    let envelope = if has_oauth_config {
        let token = token_body
            .get("access_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut stored = json!({ "token": token });
        if let Some(refresh) = token_body.get("refresh_token").and_then(Value::as_str) {
            stored["refresh_token"] = Value::String(refresh.to_string());
        }
        if let Some(id_token) = token_body.get("id_token").and_then(Value::as_str) {
            stored["id_token"] = Value::String(id_token.to_string());
        }
        Some(stored)
    } else {
        // Server-side protocol (for example a read-only Wise token): prove the
        // credential still exists in Vault before activating any consent.
        if let Err(error) = state.vault.load_strict(&row.vault_path).await {
            log::warn!(
                "banking consent callback credential check failed for {connection_uuid}: {error:?}"
            );
            mark_failed(
                state,
                scope,
                &pending,
                "failed",
                "banking.vault_failed",
                "failed",
                "credential store unavailable",
            );
            return Ok(redirect_to_catalog(
                &pending.base,
                &pending.return_to,
                "failed",
                &pending.provider_slug,
            ));
        }
        None
    };

    if let Some(envelope) = envelope.as_ref() {
        if let Err(error) = state.vault.store(scope, connection_uuid, envelope).await {
            log::warn!("banking consent vault store failed for {connection_uuid}: {error:?}");
            mark_failed(
                state,
                scope,
                &pending,
                "failed",
                "banking.vault_failed",
                "failed",
                "credential store unavailable",
            );
            return Ok(redirect_to_catalog(
                &pending.base,
                &pending.return_to,
                "failed",
                &pending.provider_slug,
            ));
        }
    }

    let token_expires_at = token_body
        .get("expires_in")
        .and_then(Value::as_i64)
        .and_then(chrono::Duration::try_seconds)
        .map(|duration| now + duration);
    let now_ts = now.timestamp();
    let scopes_json = json!(&scopes);
    let configuration_patch = json!({
        "banking_feed": true,
        "environment": pending.environment.clone(),
        "institution_id": pending.institution_id.clone(),
        "institution_name": pending.institution_name.clone(),
    });
    let event_type = if existing_consent
        .as_ref()
        .is_some_and(|consent| {
            consent.status == ConsentStatus::Revoked || consent.revoked_at.is_some()
        })
    {
        "banking.consent_reconnected"
    } else if pending.renew_only {
        "banking.consent_renewed"
    } else {
        "banking.consent_authorized"
    };
    let reason = match event_type {
        "banking.consent_reconnected" => "reconnected by owner",
        "banking.consent_renewed" => "renewed by owner",
        _ => "authorized by owner",
    };
    let mut conn = state.pool.get()?;
    conn.transaction::<(), IntegrationError, _>(|tx| {
        let grant = ConsentGrant {
            institution_id: pending.institution_id.clone(),
            institution_name: pending.institution_name.clone(),
            accounts: accounts.clone(),
            scopes: scopes.clone(),
            expires_at: pending
                .consent_expires_at
                .map(|value| value.timestamp()),
            item_id: None,
            connector_id: None,
            consent_id: None,
        };
        let mut consent = match existing_consent.clone() {
            Some(current) => {
                let mut current = current;
                if current.status == ConsentStatus::Revoked || current.revoked_at.is_some() {
                    current
                        .activate(now_ts, grant)
                        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
                } else {
                    current
                        .reauthorize(now_ts, grant)
                        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
                }
                current
            }
            None => {
                let mut fresh = BankingConsent::new_pending(
                    &connection_uuid.to_string(),
                    binding_from_scope(scope),
                    &pending.provider_slug,
                    &pending.environment,
                    now_ts,
                );
                fresh
                    .activate(now_ts, grant)
                    .map_err(|error| IntegrationError::Validation(error.to_string()))?;
                fresh
            }
        };
        consent.provider_revocation_pending = false;
        save_consent(tx, scope, &consent)?;
        let affected = diesel::sql_query(
            "UPDATE integration_connections \
             SET status = 'active', revoked_at = NULL, granted_scopes = $6, \
                 expires_at = $7, configuration = configuration || $8::jsonb, \
                 credential_version = credential_version + 1, \
                 last_refreshed_at = NOW(), updated_at = NOW() \
             WHERE id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 \
               AND owner_user_id = $4",
        )
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
        .bind::<diesel::sql_types::Uuid, _>(connection_uuid)
        .bind::<diesel::sql_types::Jsonb, _>(&scopes_json)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(token_expires_at)
        .bind::<diesel::sql_types::Jsonb, _>(&configuration_patch)
        .execute(tx)?;
        if affected == 0 {
            return Err(IntegrationError::NotFound);
        }
        finish_request(tx, scope, pending.id, "consumed", Some("authorized"))?;
        record_outcome(
            tx,
            scope,
            Some(connection_uuid),
            event_type,
            "ok",
            "medium",
            &event_metadata(&consent, reason),
        );
        Ok(())
    })?;
    Ok(redirect_to_catalog(
        &pending.base,
        &pending.return_to,
        "connected",
        &pending.provider_slug,
    ))
}
