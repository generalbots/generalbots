//! HTTP control plane for read-only banking consent (#4386).

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::RunQueryDsl;
use serde::Deserialize;
use serde_json::Value;

use crate::banking::{
    binding_from_scope, ensure_schema, event_metadata, load_consent, public_consent_view,
    save_consent,
};
use crate::banking_core::{
    is_banking_provider, validate_read_only_scopes, BankingConsent, ConsentGrant, ConsentStatus,
};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;
use crate::repository;

#[derive(Debug, Deserialize)]
pub struct BankingConsentRequest {
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub institution_id: Option<String>,
    #[serde(default)]
    pub institution_name: Option<String>,
    #[serde(default)]
    pub accounts: Vec<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

fn parse_expiry(raw: Option<&str>) -> Result<Option<i64>, IntegrationError> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|parsed| Some(parsed.timestamp()))
        .map_err(|_| {
            IntegrationError::Validation("expires_at must be an RFC 3339 timestamp".to_string())
        })
}

fn build_grant(
    now: i64,
    request: &BankingConsentRequest,
) -> Result<ConsentGrant, IntegrationError> {
    let expires_at = parse_expiry(request.expires_at.as_deref())?;
    if let Some(expiry) = expires_at {
        if expiry <= now {
            return Err(IntegrationError::Validation(
                "expires_at must be in the future".to_string(),
            ));
        }
    }
    validate_read_only_scopes(&request.scopes)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    Ok(ConsentGrant {
        institution_id: request.institution_id.clone(),
        institution_name: request.institution_name.clone(),
        accounts: request.accounts.clone(),
        scopes: request.scopes.clone(),
        expires_at,
    })
}

fn environment_for(request: &BankingConsentRequest) -> String {
    request
        .environment
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("sandbox")
        .to_ascii_lowercase()
}

async fn consent_response(
    state: &IntegrationState,
    user: &AuthenticatedUser,
    bot_id: &str,
    connection_id: &str,
    request: BankingConsentRequest,
    renew_only: bool,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(bot_id)?;
    let connection_uuid = parse_connection_id(connection_id)?;
    let scope = resolve_scope(&state.pool, user, bot_uuid)?;
    let now = chrono::Utc::now().timestamp();

    let mut conn = state.pool.get()?;
    ensure_schema(&mut conn)?;
    let row = repository::get(&mut conn, &scope, connection_uuid)?
        .ok_or(IntegrationError::NotFound)?;
    if !is_banking_provider(&row.provider_slug) {
        return Err(IntegrationError::Validation(
            "banking consent is only available for banking providers".to_string(),
        ));
    }
    let grant = build_grant(now, &request)?;
    let existing = load_consent(&mut conn, &scope, connection_uuid)?;
    let mut consent = match existing {
        Some(mut current) => {
            if renew_only && current.status == ConsentStatus::Revoked {
                return Err(IntegrationError::Validation(
                    "reconnect requires a fresh explicit grant".to_string(),
                ));
            }
            if current.status == ConsentStatus::Revoked {
                current.activate(now, grant)
            } else {
                current.reauthorize(now, grant)
            }
            .map_err(|error| IntegrationError::Validation(error.to_string()))?;
            current
        }
        None => {
            if renew_only {
                return Err(IntegrationError::NotFound);
            }
            let mut fresh = BankingConsent::new_pending(
                &connection_uuid.to_string(),
                binding_from_scope(&scope),
                &row.provider_slug,
                &environment_for(&request),
                now,
            );
            fresh
                .activate(now, grant)
                .map_err(|error| IntegrationError::Validation(error.to_string()))?;
            fresh
        }
    };
    if let Some(environment) = request
        .environment
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if consent.status != ConsentStatus::Revoked {
            consent.environment = environment.to_ascii_lowercase();
        }
    }
    save_consent(&mut conn, &scope, &consent)?;

    // Mark the existing connection active again on reconnect.
    diesel::sql_query(
        "UPDATE integration_connections SET status = 'active', revoked_at = NULL, updated_at = NOW() \
         WHERE id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 AND owner_user_id = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Uuid, _>(connection_uuid)
    .execute(&mut conn)?;

    let reason = request.reason.clone().unwrap_or_else(|| {
        if renew_only {
            "renewed by owner".to_string()
        } else {
            "authorized by owner".to_string()
        }
    });
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_uuid),
        if renew_only {
            "banking.consent_renewed"
        } else {
            "banking.consent_authorized"
        },
        "ok",
        "medium",
        &event_metadata(&consent, &reason),
    );
    Ok(Json(public_consent_view(&consent, now)))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/consent
pub async fn authorize(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<BankingConsentRequest>,
) -> Result<Json<Value>, IntegrationError> {
    consent_response(&state, &user, &bot_id, &connection_id, request, false).await
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/renew
pub async fn renew(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<BankingConsentRequest>,
) -> Result<Json<Value>, IntegrationError> {
    consent_response(&state, &user, &bot_id, &connection_id, request, true).await
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/revoke
pub async fn revoke(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<BankingConsentRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = chrono::Utc::now().timestamp();
    let reason = request
        .reason
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "revoked by owner".to_string());

    let (vault_path, consent) = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        let row = repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        let mut consent = load_consent(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        consent.revoke(now);
        save_consent(&mut conn, &scope, &consent)?;
        repository::mark_revoked(&mut conn, &scope, connection_uuid)?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.consent_revoked",
            "ok",
            "medium",
            &event_metadata(&consent, &reason),
        );
        (row.vault_path, consent)
    };

    let (revocation_detail, revoked_ok) = match state.vault.delete(&vault_path).await {
        Ok(()) => ("vault credential cleared".to_string(), true),
        Err(error) => {
            log::warn!("vault cleanup failed after banking revoke {connection_uuid}: {error:?}");
            ("local grant revoked; provider credential cleanup pending".to_string(), false)
        }
    };
    if let Ok(mut conn) = state.pool.get() {
        let metadata = serde_json::json!({
            "provider": consent.provider_slug,
            "status": "revoked",
            "outcome_detail": revocation_detail,
            "reason": reason,
        });
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.provider_revocation",
            if revoked_ok { "ok" } else { "pending" },
            "medium",
            &metadata,
        );
    }
    let mut view = public_consent_view(&consent, now);
    if let Some(object) = view.as_object_mut() {
        object.insert(
            "provider_revocation".to_string(),
            Value::String(revocation_detail),
        );
    }
    Ok(Json(view))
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
    ensure_schema(&mut conn)?;
    if repository::get(&mut conn, &scope, connection_uuid)?.is_none() {
        return Err(IntegrationError::NotFound);
    }
    let consent = load_consent(&mut conn, &scope, connection_uuid)?;
    Ok(Json(serde_json::json!({
        "consent": consent.map(|value| public_consent_view(&value, now)),
    })))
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
    if let Ok(Some(view)) =
        crate::banking::public_consent_for_connection(conn, scope, connection_id, now)
    {
        if let Some(object) = record.as_object_mut() {
            object.insert("banking_consent".to_string(), view);
        }
    }
}

