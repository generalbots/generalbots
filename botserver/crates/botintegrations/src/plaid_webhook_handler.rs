//! Verified Plaid webhook delivery handling and refresh coalescing (#4391).
//!
//! Deliveries are verified with Plaid's ES256 `Plaid-Verification` JWT and
//! body digest before the body is trusted. A verified notification only
//! schedules a coalesced Item-scoped refresh and records a deduplicated audit
//! event; it never writes financial rows or advances a cursor.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::banking::{binding_from_scope, ensure_schema};
use crate::banking_ingest_schema::ensure_feed_schema;
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::plaid_http::{
    load_plaid_connection_for_item, load_plaid_credentials_at,
};
use crate::providers::plaid::{
    fetch_webhook_verification_key, parse_plaid_notification, plaid_notification_action,
    plaid_verification_key_id, verify_plaid_verification, verify_webhook_signature,
    verification_public_key_bytes, PlaidNotificationAction, PlaidRefreshDecision,
    PLAID_VERIFICATION_HEADER,
};
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

fn digest_hex(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

fn action_name(action: PlaidNotificationAction) -> &'static str {
    match action {
        PlaidNotificationAction::SyncRequested => "sync_requested",
        PlaidNotificationAction::ReauthorizationRequired => "reauthorization_required",
        PlaidNotificationAction::ProductUnavailable => "product_unavailable",
        PlaidNotificationAction::Ignore => "ignored",
    }
}

fn decision_name(decision: PlaidRefreshDecision) -> &'static str {
    match decision {
        PlaidRefreshDecision::Accepted => "accepted",
        PlaidRefreshDecision::Coalesced => "coalesced",
        PlaidRefreshDecision::Duplicate => "duplicate",
        PlaidRefreshDecision::Ignored => "ignored",
    }
}

fn fail(reason: &str) -> IntegrationError {
    log::warn!("rejected Plaid webhook: {reason}");
    IntegrationError::Validation(format!("Plaid webhook verification failed: {reason}"))
}

/// POST /api/integrations/plaid/webhook
pub(crate) async fn handle_webhook(
    state: Arc<IntegrationState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, IntegrationError> {
    let header = headers
        .get(PLAID_VERIFICATION_HEADER)
        .and_then(|value| value.to_str().ok());
    let now = chrono::Utc::now().timestamp();
    let key_id = plaid_verification_key_id(header).map_err(|error| fail(error.code()))?;
    let candidate: Value = serde_json::from_slice(&body)
        .map_err(|_| IntegrationError::Validation("invalid Plaid webhook payload".to_string()))?;
    let item_id = candidate
        .get("item_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| fail("webhook_item_id_missing"))?;
    let connection = load_plaid_connection_for_item(&state, item_id)
        .await?
        .ok_or_else(|| fail("webhook_item_unknown"))?;
    let credentials = load_plaid_credentials_at(
        &state,
        &connection.vault_path,
        &connection.configuration,
    )
    .await
    .map_err(|error| {
        log::warn!("Plaid webhook key lookup unavailable: {error:?}");
        fail("webhook_verification_key_unavailable")
    })?;
    let key_response = fetch_webhook_verification_key(&credentials, &key_id)
        .await
        .map_err(|error| {
            log::warn!("Plaid webhook key request failed: {error}");
            fail("webhook_verification_key_unavailable")
        })?;
    let public_key = verification_public_key_bytes(&key_response).map_err(|error| {
        log::warn!("Plaid webhook key parse failed: {error}");
        fail("webhook_verification_key_invalid")
    })?;
    let claims = verify_plaid_verification(header, &body, now, 300, |_claims, input, signature| {
        verify_webhook_signature(&public_key, input, signature)
    })
    .map_err(|error| fail(error.code()))?;
    let Some(notification) = parse_plaid_notification(&candidate, now) else {
        return Ok(Json(json!({
            "accepted": false,
            "decision": "ignored",
            "reason": "unsupported_notification",
            "key_id": claims.key_id,
        })));
    };
    let action = plaid_notification_action(&notification);
    let decision = {
        let mut queue = state.plaid_refresh.lock()
            .map_err(|_| IntegrationError::Storage("Plaid refresh queue unavailable".to_string()))?;
        queue.enqueue(&notification, Some(&connection.id.to_string()), 30)
    };
    let notification_id = notification.notification_id();
    let digest = digest_hex(&body);
    let status = match (decision, action) {
        (PlaidRefreshDecision::Duplicate, _) => "duplicate",
        (_, PlaidNotificationAction::SyncRequested) => "scheduled",
        (_, PlaidNotificationAction::ReauthorizationRequired) => "reauth_required",
        (_, PlaidNotificationAction::ProductUnavailable) => "product_unavailable",
        _ => "ignored",
    };
    let scope = ConnectionScope {
        user_id: connection.owner_user_id,
        org_id: connection.org_id,
        branch_id: connection.branch_id,
        bot_id: connection.bot_id,
    };
    let binding = binding_from_scope(&scope);
    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    ensure_feed_schema(&mut conn)?;
    let consent_active = crate::banking::load_consent(&mut conn, &scope, connection.id)?
        .as_ref()
        .map(|consent| consent.authorize_use(&binding, now).is_ok())
        .unwrap_or(false);
    let stored = diesel::sql_query(
        "INSERT INTO banking_feed_events \
         (id, provider_slug, event_id, connection_id, signature_verified, payload_digest, \
          status, coalesced_count, received_at) \
         VALUES ($1, 'plaid', $2, $3, TRUE, $4, $5, 1, NOW()) \
         ON CONFLICT (provider_slug, event_id) DO UPDATE SET \
          coalesced_count = banking_feed_events.coalesced_count + 1, received_at = NOW() \
         RETURNING coalesced_count, status",
    )
    .bind::<diesel::sql_types::Uuid, _>(uuid::Uuid::new_v4())
    .bind::<diesel::sql_types::Text, _>(&notification_id)
    .bind::<diesel::sql_types::Uuid, _>(connection.id)
    .bind::<diesel::sql_types::Text, _>(&digest)
    .bind::<diesel::sql_types::Text, _>(status)
    .get_result::<WebhookEventRow>(&mut conn)
    .optional()?
    .unwrap_or(WebhookEventRow {
        coalesced_count: 1,
        status: status.to_string(),
    });
    if matches!(action, PlaidNotificationAction::ReauthorizationRequired) {
        diesel::sql_query(
            "UPDATE integration_connections SET last_error_code = 'plaid_reauthorization_required', \
             updated_at = NOW() WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(connection.id)
        .execute(&mut conn)?;
    }
    if matches!(action, PlaidNotificationAction::ProductUnavailable) {
        diesel::sql_query(
            "UPDATE integration_connections SET last_error_code = 'plaid_product_unavailable', \
             updated_at = NOW() WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(connection.id)
        .execute(&mut conn)?;
    }
    record_outcome(
        &mut conn,
        &scope,
        Some(connection.id),
        "banking.plaid_notification",
        if consent_active { "ok" } else { "ignored" },
        "low",
        &json!({
            "provider": "plaid",
            "item_id": item_id,
            "notification_id": notification_id,
            "notification_action": action_name(action),
            "decision": decision_name(decision),
            "coalesced_count": stored.coalesced_count,
            "scheduled": action == PlaidNotificationAction::SyncRequested
                && matches!(decision, PlaidRefreshDecision::Accepted | PlaidRefreshDecision::Coalesced),
            "status": stored.status,
            "signature_verified": true,
            "key_id": claims.key_id,
        }),
    );
    Ok(Json(json!({
        "accepted": decision != PlaidRefreshDecision::Duplicate,
        "decision": decision_name(decision),
        "notification_action": action_name(action),
        "coalesced_count": stored.coalesced_count,
        "scheduled": action == PlaidNotificationAction::SyncRequested
            && decision != PlaidRefreshDecision::Duplicate
            && decision != PlaidRefreshDecision::Ignored
            && consent_active,
        "consumed": true,
        "status": stored.status,
        "signature_verified": true,
    })))
}

#[derive(diesel::QueryableByName)]
struct WebhookEventRow {
    #[diesel(sql_type = diesel::sql_types::Integer)]
    coalesced_count: i32,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}
