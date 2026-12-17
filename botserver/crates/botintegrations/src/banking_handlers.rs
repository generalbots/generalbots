//! HTTP control plane for read-only banking consent (#4386).

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use axum::http::HeaderMap;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::RunQueryDsl;
use serde_json::Value;

use crate::banking::public_consent_view;
use crate::banking_consent_flow;
use crate::banking_core::is_banking_provider;
use crate::banking_store;
use crate::error::IntegrationError;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

pub use crate::banking_consent_flow::BankingConsentRequest;

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/consent
///
/// Starts a short-lived hosted/provider authorization request. No grant is
/// active until the callback validates the single-use state and stores the
/// provider credential in Vault.
pub async fn authorize(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<BankingConsentRequest>,
) -> Result<Json<Value>, IntegrationError> {
    banking_consent_flow::authorize(State(state), user, Path((bot_id, connection_id)), headers, Json(request)).await
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/renew
pub async fn renew(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<BankingConsentRequest>,
) -> Result<Json<Value>, IntegrationError> {
    banking_consent_flow::renew(State(state), user, Path((bot_id, connection_id)), headers, Json(request)).await
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/revoke
pub async fn revoke(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    banking_consent_flow::revoke(State(state), user, Path((bot_id, connection_id))).await
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/banking/callback
pub async fn callback(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    query: axum::extract::Query<banking_consent_flow::BankingCallbackQuery>,
) -> Result<axum::response::Response, IntegrationError> {
    banking_consent_flow::callback(
        State(state),
        user,
        Path((bot_id, connection_id)),
        query,
    )
    .await
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/banking/consent
pub async fn get(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = chrono::Utc::now().timestamp();
    let mut conn = state.pool.get()?;
    if crate::repository::get(&mut conn, &scope, connection_uuid)?.is_none() {
        return Err(IntegrationError::NotFound);
    }
    let consent = crate::banking::load_consent(&mut conn, &scope, connection_uuid)?;
    let latest = banking_store::latest_for_connection(&mut conn, &scope, connection_uuid)?;
    Ok(Json(serde_json::json!({
        "consent": consent.map(|value| public_consent_view(&value, now)),
        "latest_authorization": latest
            .as_ref()
            .map(|request| banking_store::public_request_view(request, now)),
    })))
}

#[derive(diesel::QueryableByName)]
struct BankingAccountSyncRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_sync_attempt_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    last_sync_outcome: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_sync_error: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_verified_sync_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    last_imported_rows: i64,
}

fn attach_banking_sync_state(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    record: &mut Value,
) {
    let provider_slug = record
        .get("provider_slug")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !is_banking_provider(&provider_slug) {
        return;
    }
    let rows = diesel::sql_query(
        "SELECT last_sync_attempt_at, last_sync_outcome, last_sync_error, \
                last_verified_sync_at, last_imported_rows \
         FROM banking_accounts \
         WHERE branch_id = $1 AND lower(COALESCE(provider_id, '')) = $2 \
         ORDER BY last_sync_attempt_at DESC NULLS LAST, id ASC LIMIT 50",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Text, _>(&provider_slug)
    .load::<BankingAccountSyncRow>(conn);
    let rows = match rows {
        Ok(rows) if !rows.is_empty() => rows,
        _ => return,
    };
    let last_verified = rows
        .iter()
        .filter_map(|row| row.last_verified_sync_at)
        .max()
        .map(|value| value.to_rfc3339());
    let latest = rows
        .iter()
        .find(|row| row.last_sync_attempt_at.is_some())
        .or_else(|| rows.first());
    let Some(latest) = latest else {
        return;
    };
    let Some(object) = record.as_object_mut() else {
        return;
    };
    object.insert(
        "last_verified_sync_at".to_string(),
        last_verified.map(Value::String).unwrap_or(Value::Null),
    );
    object.insert(
        "last_sync_attempt_at".to_string(),
        latest
            .last_sync_attempt_at
            .map(|value| Value::String(value.to_rfc3339()))
            .unwrap_or(Value::Null),
    );
    object.insert(
        "last_sync_outcome".to_string(),
        Value::String(latest.last_sync_outcome.clone()),
    );
    object.insert(
        "last_sync_error".to_string(),
        latest
            .last_sync_error
            .clone()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    object.insert(
        "last_imported_rows".to_string(),
        serde_json::json!(latest.last_imported_rows),
    );
}

/// Shared helper for handlers returning a connection record with consent
/// metadata attached (masked accounts only).
pub fn attach_consent(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: uuid::Uuid,
    record: &mut Value,
) {
    let now = chrono::Utc::now().timestamp();
    if crate::banking::ensure_schema(conn).is_err() {
        return;
    }
    let provider_slug = record
        .get("provider_slug")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if provider_slug.eq_ignore_ascii_case("wise") {
        let configuration = record
            .get("configuration")
            .cloned()
            .unwrap_or(Value::Null);
        let capability = crate::banking::statement_capability_for_configuration(
            &provider_slug,
            &configuration,
        );
        if let Some(object) = record.as_object_mut() {
            object.insert(
                "statement_capability".to_string(),
                Value::String(capability.as_str().to_string()),
            );
            object.insert(
                "statement_capability_enabled".to_string(),
                Value::Bool(capability.is_enabled()),
            );
        }
    }
    let consent = crate::banking::load_consent(conn, scope, connection_id)
        .ok()
        .flatten();
    if let Some(consent) = consent.as_ref() {
        if let Some(object) = record.as_object_mut() {
            object.insert(
                "banking_consent".to_string(),
                crate::banking::public_consent_view(consent, now),
            );
        }
    }
    if let Ok(view) =
        crate::banking_ingest::load_import_view(conn, scope, connection_id, consent.as_ref(), now)
    {
        if let Some(object) = record.as_object_mut() {
            object.insert("banking_import".to_string(), view);
        }
    }
    if let Ok(Some(request)) = banking_store::latest_for_connection(conn, scope, connection_id) {
        if let Some(object) = record.as_object_mut() {
            object.insert(
                "banking_authorization".to_string(),
                banking_store::public_request_view(&request, now),
            );
        }
    }
    attach_banking_sync_state(conn, scope, record);
}
