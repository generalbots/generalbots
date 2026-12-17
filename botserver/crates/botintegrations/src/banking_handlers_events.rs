//! Authenticated and coalesced bank-feed provider event notifications (#4387).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use diesel::prelude::*;
use diesel::OptionalExtension;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::banking::{binding_from_scope, ensure_schema, load_consent};
use crate::banking_core::is_banking_provider;
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Deserialize)]
struct ProviderEventPayload {
    event_id: String,
    connection_id: Uuid,
    #[serde(default)]
    source_account_id: Option<String>,
    #[serde(default)]
    timestamp: Option<i64>,
}

#[derive(diesel::QueryableByName)]
struct ConnectionRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    owner_user_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    provider_slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    vault_path: String,
}

fn hex_decode(raw: &str) -> Option<Vec<u8>> {
    let trimmed = raw.trim().trim_start_matches("sha256=");
    if trimmed.len() % 2 != 0 || trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index < bytes.len() {
        let high = (bytes[index] as char).to_digit(16)?;
        let low = (bytes[index + 1] as char).to_digit(16)?;
        out.push(((high << 4) | low) as u8);
        index += 2;
    }
    Some(out)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn verify_signature(secret: &str, timestamp: Option<&str>, body: &[u8], header: &str) -> bool {
    let Some(signature) = hex_decode(header) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    if let Some(timestamp) = timestamp {
        mac.update(b".");
        mac.update(timestamp.as_bytes());
    }
    mac.verify_slice(&signature).is_ok()
}

fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// POST /api/integrations/banking/events/:provider
pub async fn receive_provider_event(
    State(state): State<Arc<IntegrationState>>,
    Path(provider_slug): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, IntegrationError> {
    let provider = provider_slug.trim().to_ascii_lowercase();
    if !is_banking_provider(&provider) {
        return Err(IntegrationError::NotFound);
    }
    let payload: ProviderEventPayload = serde_json::from_slice(&body)
        .map_err(|_| IntegrationError::Validation("invalid provider event payload".to_string()))?;
    let event_id = payload.event_id.trim();
    if event_id.is_empty() {
        return Err(IntegrationError::Validation(
            "provider event id is required".to_string(),
        ));
    }
    let signature_header = header_text(&headers, "x-gb-signature")
        .or_else(|| header_text(&headers, "x-provider-signature"))
        .ok_or_else(|| IntegrationError::Validation("missing provider signature".to_string()))?;
    let timestamp_header = header_text(&headers, "x-gb-timestamp");
    let now = chrono::Utc::now().timestamp();
    if let Some(raw_timestamp) = timestamp_header {
        let timestamp = raw_timestamp
            .trim()
            .parse::<i64>()
            .map_err(|_| IntegrationError::Validation("invalid signature timestamp".to_string()))?;
        if (now - timestamp).abs() > 300 {
            return Err(IntegrationError::Validation(
                "provider event signature timestamp is stale".to_string(),
            ));
        }
    } else if let Some(timestamp) = payload.timestamp {
        if (now - timestamp).abs() > 300 {
            return Err(IntegrationError::Validation(
                "provider event signature timestamp is stale".to_string(),
            ));
        }
    }

    let (row, vault_path) = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        let row: ConnectionRow = diesel::sql_query(
            "SELECT id, org_id, branch_id, bot_id, owner_user_id, provider_slug, vault_path \
             FROM integration_connections \
             WHERE id = $1 AND LOWER(provider_slug) = LOWER($2) LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(payload.connection_id)
        .bind::<diesel::sql_types::Text, _>(&provider)
        .get_result(&mut conn)
        .optional()?
        .ok_or(IntegrationError::NotFound)?;
        let vault_path = row.vault_path.clone();
        (row, vault_path)
    };
    let credentials = state.vault.load_strict(&vault_path).await?;
    let secret = credentials
        .as_object()
        .and_then(|object| {
            object
                .get("webhook_secret")
                .or_else(|| object.get("webhook_signing_secret"))
                .or_else(|| object.get("signing_secret"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            IntegrationError::Validation("provider webhook signing secret is not configured".to_string())
        })?;
    if !verify_signature(secret, timestamp_header, &body, signature_header) {
        return Err(IntegrationError::Validation(
            "invalid provider event signature".to_string(),
        ));
    }
    let digest = hex_encode(&Sha256::digest(&body));
    let scope = ConnectionScope {
        user_id: row.owner_user_id,
        org_id: row.org_id,
        branch_id: row.branch_id,
        bot_id: row.bot_id,
    };
    let consent = {
        let mut consent_conn = state.pool.get()?;
        load_consent(&mut consent_conn, &scope, row.id)?
    };
    let binding = binding_from_scope(&scope);
    let consent_active = consent
        .as_ref()
        .map(|value| value.authorize_use(&binding, now).is_ok())
        .unwrap_or(false);
    let status = if consent_active { "received" } else { "ignored_revoked" };

    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    #[derive(diesel::QueryableByName)]
    struct EventRow {
        #[diesel(sql_type = diesel::sql_types::Integer)]
        coalesced_count: i32,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let stored: EventRow = diesel::sql_query(
        "INSERT INTO banking_feed_events \
         (id, provider_slug, event_id, connection_id, source_account_id, signature_verified, \
          payload_digest, status, coalesced_count, received_at) \
         VALUES ($1, $2, $3, $4, $5, TRUE, $6, $7, 1, NOW()) \
         ON CONFLICT (provider_slug, event_id) DO UPDATE SET \
          coalesced_count = banking_feed_events.coalesced_count + 1, \
          received_at = NOW() \
         RETURNING coalesced_count, status",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Text, _>(&row.provider_slug)
    .bind::<diesel::sql_types::Text, _>(event_id)
    .bind::<diesel::sql_types::Uuid, _>(row.id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(payload.source_account_id.as_deref())
    .bind::<diesel::sql_types::Text, _>(&digest)
    .bind::<diesel::sql_types::Text, _>(status)
    .get_result(&mut conn)?;
    let coalesced = stored.coalesced_count > 1;
    record_outcome(
        &mut conn,
        &scope,
        Some(row.id),
        "banking.provider_event",
        if consent_active { "ok" } else { "denied" },
        "low",
        &json!({
            "provider": row.provider_slug.clone(),
            "event_id": event_id,
            "status": stored.status.clone(),
            "coalesced": coalesced,
            "signature_verified": true,
        }),
    );
    Ok(Json(json!({
        "accepted": true,
        "coalesced": coalesced,
        "coalesced_count": stored.coalesced_count,
        "signature_verified": true,
        "scheduled": consent_active,
        "status": stored.status,
    })))
}
