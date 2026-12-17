//! Hosted read-only banking consent flow (#4386).
//!
//! Starting a grant creates a short-lived, session-bound authorization request
//! with PKCE. The callback validates the signed state, consumes the request
//! atomically exactly once, exchanges or verifies provider credentials in
//! Vault and only then activates the consent bound to this workspace/owner and
//! the selected accounts.

mod activate;
mod callback;
mod common;
mod token;

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use axum::http::HeaderMap;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{event_metadata, load_consent, public_consent_view, save_consent};
use crate::banking_core::{
    accounts_within_grant, is_banking_provider, required_read_scopes, validate_required_scopes,
    ConsentStatus,
};
use crate::banking_state::{sign_state, BankingStateClaims};
use crate::banking_store::{insert_request, NewBankingAuthorizationRequest};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::oauth;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

use self::common::{
    clean_accounts, clean_scopes, parse_expiry, pkce_challenge, request_base,
    require_connect_permission, session_key,
};

pub use self::callback::callback;

const AUTHORIZATION_TTL_SECONDS: i64 = 600;

#[derive(Debug, Deserialize)]
pub struct BankingConsentRequest {
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub institution_id: Option<String>,
    #[serde(default)]
    pub institution_name: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub institution: Option<Value>,
    #[serde(default)]
    pub account_metadata: Vec<Value>,
    #[serde(default)]
    pub accounts: Vec<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BankingCallbackQuery {
    pub state: Option<String>,
    pub code: Option<String>,
    pub error: Option<String>,
    pub scope: Option<String>,
    pub accounts: Option<String>,
}

async fn start_flow(
    state: Arc<IntegrationState>,
    user: AuthenticatedUser,
    bot_id: String,
    connection_id: String,
    headers: HeaderMap,
    request: BankingConsentRequest,
    renew_only: bool,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    require_connect_permission(&user, &scope)?;
    let base = request_base(&headers)
        .ok_or_else(|| IntegrationError::Validation("request host missing".to_string()))?;
    // Hosted provider consent carries a signed state bound to this session,
    // workspace and request. Pending state, PKCE and single-use consumption
    // are owned by migration 6.10.7-banking-consent.
    let now = Utc::now();
    let now_ts = now.timestamp();
    let consent_expires_at = parse_expiry(request.expires_at.as_deref())?;
    if let Some(expiry) = consent_expires_at {
        if expiry <= now_ts {
            return Err(IntegrationError::Validation(
                "expires_at must be in the future".to_string(),
            ));
        }
    }
    let requested_environment = request
        .environment
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let (provider_slug, mut accounts, mut scopes, existing_consent, environment) = {
        let mut conn = state.pool.get()?;
        let row = crate::repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        if !is_banking_provider(&row.provider_slug) {
            return Err(IntegrationError::Validation(
                "banking consent is only available for banking providers".to_string(),
            ));
        }
        let existing = load_consent(&mut conn, &scope, connection_uuid)?;
        let environment = requested_environment
            .clone()
            .or_else(|| existing.as_ref().map(|consent| consent.environment.clone()))
            .or_else(|| {
                row.configuration
                    .get("environment")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "sandbox".to_string())
            .to_ascii_lowercase();
        if row.provider_slug.eq_ignore_ascii_case("pluggy") {
            let binding = crate::banking::binding_from_scope(&scope);
            if !crate::banking_pluggy::pilot_enabled_for(&binding) {
                return Err(IntegrationError::PilotDisabled);
            }
            if environment == "production" {
                return Err(IntegrationError::Validation(
                    "production permissions are pending provider confirmation".to_string(),
                ));
            }
        }
        (
            row.provider_slug,
            clean_accounts(&request.accounts),
            clean_scopes(&request.scopes),
            existing,
            environment,
        )
    };
    if accounts.is_empty() {
        if let Some(current) = existing_consent.as_ref() {
            accounts = current.allowed_accounts.clone();
        }
    }

    let mut reconnect = false;
    if scopes.is_empty() {
        if let Some(current) = existing_consent.as_ref() {
            let revoked = current.status == ConsentStatus::Revoked || current.revoked_at.is_some();
            if !revoked && !current.granted_scopes.is_empty() {
                scopes = current.granted_scopes.clone();
            }
        }
    }
    if scopes.is_empty() {
        scopes = required_read_scopes(&provider_slug)
            .iter()
            .map(|scope| (*scope).to_string())
            .collect();
    }
    validate_required_scopes(&provider_slug, &scopes)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;

    if let Some(current) = existing_consent.as_ref() {
        let revoked = current.status == ConsentStatus::Revoked || current.revoked_at.is_some();
        if renew_only && revoked {
            return Err(IntegrationError::Validation(
                "reconnect requires a fresh explicit grant".to_string(),
            ));
        }
        if accounts.is_empty() {
            accounts = current.allowed_accounts.clone();
        }
        if revoked {
            reconnect = true;
        } else if !accounts_within_grant(&current.allowed_accounts, &accounts) {
            return Err(IntegrationError::Validation(
                "reauthorization cannot expand the selected accounts".to_string(),
            ));
        }
    } else if renew_only {
        return Err(IntegrationError::NotFound);
    }
    if accounts.is_empty() && oauth::provider_config(&provider_slug).is_none() {
        return Err(IntegrationError::Validation(
            "select at least one account".to_string(),
        ));
    }
    if provider_slug.eq_ignore_ascii_case("truelayer") {
        crate::banking_truelayer::enforce_consent_selection(
            request.country.as_deref(),
            request.institution.as_ref(),
            &request.account_metadata,
            &accounts,
            &scopes,
            true,
        )?;
    }

    let verifier = format!(
        "{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let expires_at = now + chrono::Duration::seconds(AUTHORIZATION_TTL_SECONDS);
    let session_id = session_key(&user);
    let requested_accounts = accounts.clone();
    let requested_scopes = scopes.clone();
    let institution_id = request
        .institution_id
        .clone()
        .or_else(|| existing_consent.as_ref().and_then(|consent| consent.institution_id.clone()));
    let institution_name = request
        .institution_name
        .clone()
        .or_else(|| existing_consent.as_ref().and_then(|consent| consent.institution_name.clone()));
    let consent_expires_datetime = consent_expires_at
        .and_then(|seconds| DateTime::<Utc>::from_timestamp(seconds, 0));
    let return_to = crate::oauth::safe_return_to(Some("/integrations"));
    let request_id = {
        let mut conn = state.pool.get()?;
        insert_request(
            &mut conn,
            &scope,
            &NewBankingAuthorizationRequest {
                connection_id: Some(connection_uuid),
                provider_slug: &provider_slug,
                environment: &environment,
                institution_id: institution_id.as_deref(),
                institution_name: institution_name.as_deref(),
                session_id: &session_id,
                requested_accounts: &requested_accounts,
                requested_scopes: &requested_scopes,
                pkce_verifier: &verifier,
                renew_only: renew_only
                    || existing_consent.as_ref().is_some_and(|consent| {
                        consent.status != ConsentStatus::Revoked && consent.revoked_at.is_none()
                    }),
                reconnect,
                consent_expires_at: consent_expires_datetime,
                base: &base,
                return_to: &return_to,
                expires_at,
            },
        )?
    };
    let claims = BankingStateClaims {
        rid: request_id,
        p: provider_slug.clone(),
        o: scope.org_id,
        br: scope.branch_id,
        b: scope.bot_id,
        u: scope.user_id,
        s: session_id,
        c: Some(connection_uuid),
        t: now_ts,
        exp: expires_at.timestamp(),
    };
    let state_token = sign_state(&claims)?;
    let redirect_uri = format!(
        "{base}/api/bots/{bot_uuid}/integration-connections/{connection_uuid}/banking/callback"
    );
    let authorization_url = if let Some(config) = oauth::provider_config(&provider_slug) {
        let (client, _) = oauth::load_client_or_managed(&state, &scope, &provider_slug)
            .await
            .map_err(|_| {
                IntegrationError::Validation(format!(
                    "no OAuth client registered for {provider_slug}"
                ))
            })?;
        let client_id = client
            .get("client_id")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| IntegrationError::Validation("client_id missing".to_string()))?;
        let (encoded_state, signature) = state_token.split_once('.').ok_or_else(|| {
            IntegrationError::Validation("banking state encode failed".to_string())
        })?;
        oauth::build_authorize_url(
            &config,
            client_id,
            &redirect_uri,
            encoded_state,
            signature,
            &provider_slug,
            &pkce_challenge(&verifier),
        )
    } else {
        format!(
            "{redirect_uri}?state={}&code=server-side",
            urlencoding::encode(&state_token)
        )
    };

    let mut conn = state.pool.get()?;
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_uuid),
        "banking.consent_requested",
        "pending",
        "medium",
        &json!({
            "provider": provider_slug.clone(),
            "environment": environment.clone(),
            "institution": institution_name
                .clone()
                .or_else(|| institution_id.clone())
                .unwrap_or_default(),
            "account_count": requested_accounts.len(),
            "scope_count": requested_scopes.len(),
            "status": "pending",
            "reason": if renew_only {
                "renewal requested by owner"
            } else {
                "authorization requested by owner"
            },
        }),
    );
    let masked_accounts: Vec<String> = requested_accounts
        .iter()
        .map(|account| crate::banking_core::mask_account(account))
        .collect();
    Ok(Json(json!({
        "status": "pending",
        "read_only": true,
        "request_id": request_id,
        "connection_id": connection_uuid,
        "provider": provider_slug,
        "environment": environment,
        "institution_id": institution_id,
        "institution_name": institution_name,
        "requested_scopes": requested_scopes,
        "masked_accounts": masked_accounts,
        "expires_at": expires_at.timestamp(),
        "authorization_url": authorization_url,
    })))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/consent
pub async fn authorize(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<BankingConsentRequest>,
) -> Result<Json<Value>, IntegrationError> {
    start_flow(state, user, bot_id, connection_id, headers, request, false).await
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/renew
pub async fn renew(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<BankingConsentRequest>,
) -> Result<Json<Value>, IntegrationError> {
    start_flow(state, user, bot_id, connection_id, headers, request, true).await
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/revoke
pub async fn revoke(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    require_connect_permission(&user, &scope)?;
    let now = Utc::now().timestamp();
    let reason = "revoked by owner";

    let (vault_path, mut consent, provider_slug) = {
        let mut conn = state.pool.get()?;
        let row = crate::repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        let mut consent = load_consent(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        conn.transaction::<(), IntegrationError, _>(|tx| {
            consent.revoke(now);
            save_consent(tx, &scope, &consent)?;
            crate::repository::mark_revoked(tx, &scope, connection_uuid)?;
            diesel::sql_query(
                "UPDATE integration_automations SET enabled = FALSE, updated_at = NOW() \
                 WHERE org_id = $1 AND branch_id = $2 AND bot_id = $3 AND owner_user_id = $4 \
                   AND provider_slug = $5",
            )
            .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
            .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
            .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
            .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
            .bind::<diesel::sql_types::Text, _>(&row.provider_slug)
            .execute(tx)?;
            record_outcome(
                tx,
                &scope,
                Some(connection_uuid),
                "banking.consent_revoked",
                "ok",
                "medium",
                &event_metadata(&consent, reason),
            );
            Ok(())
        })?;
        (row.vault_path, consent, row.provider_slug)
    };

    let (revocation_detail, revoked_ok) = match state.vault.delete(&vault_path).await {
        Ok(()) => ("vault credential cleared".to_string(), true),
        Err(error) => {
            log::warn!("vault cleanup failed after banking revoke {connection_uuid}: {error:?}");
            (
                "local grant revoked; provider credential cleanup pending".to_string(),
                false,
            )
        }
    };
    consent.provider_revocation_pending = !revoked_ok;
    if let Ok(mut conn) = state.pool.get() {
        let _ = save_consent(&mut conn, &scope, &consent);
        let metadata = json!({
            "provider": provider_slug,
            "status": "revoked",
            "outcome_detail": revocation_detail.clone(),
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
