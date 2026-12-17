//! Plaid hosted Link authorization and eligibility HTTP handlers (#4391).
//!
//! All routes are tenant/owner scoped through `resolve_scope` and the
//! connection row. Access tokens returned by Plaid's public-token exchange are
//! written only to ConnectionVault and never returned in API responses.
use std::sync::Arc;
use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::RunQueryDsl;
use serde::Deserialize;
use serde_json::{json, Value};
use crate::banking::{
    binding_from_scope, ensure_schema, event_metadata, load_consent, public_consent_view,
    save_consent,
};
use crate::banking_core::{
    validate_required_scopes, BankingConsent, ConsentGrant, ConsentStatus,
};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::plaid_http::{
    load_plaid_credentials, load_plaid_merge_credentials, load_plaid_row, selection_json,
};
use crate::providers::plaid::{
    create_link_token, evaluate_plaid_selection, exchange_public_token, PlaidCredentials,
    PlaidSelectionRequest, READ_ONLY_SCOPES,
};
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;
#[derive(Debug, Deserialize)]
pub struct PlaidEligibilityRequest {
    pub country: String,
    pub institution: Value,
    #[serde(default)]
    pub accounts: Vec<Value>,
    #[serde(default)]
    pub granted_accounts: Vec<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub business: Option<bool>,
    #[serde(default)]
    pub provider_enabled: Option<bool>,
}
#[derive(Debug, Deserialize)]
pub struct PlaidLinkTokenRequest {
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub webhook: Option<String>,
    #[serde(default)]
    pub redirect_uri: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct PlaidExchangeRequest {
    pub public_token: String,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub institution: Option<Value>,
    #[serde(default)]
    pub accounts: Vec<Value>,
    #[serde(default)]
    pub granted_accounts: Vec<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub environment: Option<String>,
}
/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/eligibility
pub async fn eligibility(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<PlaidEligibilityRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    load_plaid_row(&state, &scope, connection_uuid).await?;
    let report = evaluate_plaid_selection(&PlaidSelectionRequest {
        country: request.country,
        institution: request.institution,
        accounts: request.accounts,
        granted_accounts: request.granted_accounts,
        scopes: request.scopes,
        provider_enabled: request.provider_enabled.unwrap_or(true),
        business_requested: request.business.unwrap_or(true),
    });
    Ok(Json(selection_json(&report)))
}
/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/link-token
pub async fn link_token(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<PlaidLinkTokenRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let row = load_plaid_row(&state, &scope, connection_uuid).await?;
    let credentials = load_plaid_credentials(&state, &row).await?;
    let country = request
        .country
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| credentials.country.clone())
        .or_else(|| {
            row.configuration
                .get("country")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .ok_or_else(|| {
            IntegrationError::Validation(
                "select US or CA before creating a Plaid Link token".to_string(),
            )
        })?;
    let language = request.language.as_deref().unwrap_or("en");
    let client_user_id = scope.bot_id.to_string();
    let result = create_link_token(
        &credentials,
        &client_user_id,
        &country,
        language,
        request.webhook.as_deref(),
        request.redirect_uri.as_deref(),
    )
    .await
    .map_err(IntegrationError::Validation)?;
    let mut conn = state.pool.get()?;
    record_outcome(
        &mut conn,
        &scope,
        Some(connection_uuid),
        "banking.plaid_link_token_created",
        "ok",
        "medium",
        &json!({
            "provider": "plaid",
            "environment": credentials.environment,
            "country": country,
            "products": ["transactions"],
            "status": "hosted_link_ready",
        }),
    );
    Ok(Json(result))
}
/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/exchange
pub async fn exchange(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<PlaidExchangeRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = chrono::Utc::now().timestamp();
    let row = load_plaid_row(&state, &scope, connection_uuid).await?;
    let existing_secret = state.vault.load_strict(&row.vault_path).await?;
    let mut merged = load_plaid_merge_credentials(existing_secret, &row.configuration);
    if let Some(environment) = request
        .environment
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        merged["environment"] = Value::String(environment.to_ascii_lowercase());
    }
    let credentials = PlaidCredentials::parse(&merged).map_err(IntegrationError::Validation)?;
    let country = request
        .country
        .clone()
        .or_else(|| credentials.country.clone())
        .or_else(|| {
            request
                .institution
                .as_ref()
                .and_then(|institution| {
                    institution
                        .get("institution")
                        .unwrap_or(institution)
                        .get("country_codes")
                        .and_then(Value::as_array)
                        .and_then(|codes| codes.first())
                        .and_then(Value::as_str)
                })
                .map(str::to_string)
        })
        .ok_or_else(|| IntegrationError::Validation("country is required".to_string()))?;
    let scopes = if request.scopes.is_empty() {
        READ_ONLY_SCOPES.iter().map(|scope| scope.to_string()).collect::<Vec<_>>()
    } else {
        request.scopes.clone()
    };
    validate_required_scopes("plaid", &scopes)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    let institution = request.institution.clone().ok_or_else(|| {
        IntegrationError::Validation(
            "institution metadata is required to verify Plaid eligibility".to_string(),
        )
    })?;
    if request.accounts.is_empty() {
        return Err(IntegrationError::Validation(
            "account metadata is required to verify Plaid eligibility".to_string(),
        ));
    }
    let report = evaluate_plaid_selection(&PlaidSelectionRequest {
        country: country.clone(),
        institution,
        accounts: request.accounts.clone(),
        granted_accounts: request.granted_accounts.clone(),
        scopes: scopes.clone(),
        provider_enabled: true,
        business_requested: true,
    });
    let eligible = report.ensure_ready().map_err(|error| {
        IntegrationError::Validation(format!("Plaid selection rejected: {}", error.code()))
    })?;
    let selected_accounts = eligible
        .iter()
        .map(|account| account.provider_account_id.clone())
        .collect::<Vec<_>>();
    let institution_id = Some(report.institution.institution_id.clone());
    let institution_name = Some(report.institution.institution_name.clone());
    if selected_accounts.is_empty() {
        return Err(IntegrationError::Validation(
            "select at least one eligible Plaid account".to_string(),
        ));
    }
    let exchanged = exchange_public_token(&credentials, &request.public_token)
        .await
        .map_err(IntegrationError::Validation)?;
    merged["access_token"] = Value::String(exchanged.access_token);
    merged["item_id"] = Value::String(exchanged.item_id.clone());
    merged["environment"] = Value::String(credentials.environment.clone());
    merged["country"] = Value::String(country.to_ascii_uppercase());
    merged["allowed_accounts"] = Value::Array(
        selected_accounts
            .iter()
            .cloned()
            .map(Value::String)
            .collect(),
    );
    state.vault.store(&scope, connection_uuid, &merged).await?;
    let grant = ConsentGrant {
        institution_id: institution_id.clone(),
        institution_name: institution_name.clone(),
        accounts: selected_accounts.clone(),
        scopes,
        expires_at: None,
        item_id: Some(exchanged.item_id.clone()),
        connector_id: None,
        consent_id: None,
    };
    let consent = {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        let existing = load_consent(&mut conn, &scope, connection_uuid)?;
        let mut consent = match existing {
            Some(mut current) => {
                if current.status == ConsentStatus::Revoked {
                    current.activate(now, grant)
                } else {
                    current.reauthorize(now, grant)
                }
                .map_err(|error| IntegrationError::Validation(error.to_string()))?;
                current
            }
            None => {
                let mut fresh = BankingConsent::new_pending(
                    &connection_uuid.to_string(),
                    binding_from_scope(&scope),
                    "plaid",
                    &credentials.environment,
                    now,
                );
                fresh
                    .activate(now, grant)
                    .map_err(|error| IntegrationError::Validation(error.to_string()))?;
                fresh
            }
        };
        consent.environment = credentials.environment.clone();
        save_consent(&mut conn, &scope, &consent)?;
        diesel::sql_query(
            "UPDATE integration_connections SET status = 'active', revoked_at = NULL, \
             provider_account_id = $5, \
             configuration = configuration || jsonb_build_object('banking_feed', true, \
               'plaid_item_id', $5::text, 'institution_id', $6::text, 'country', $7::text), \
             updated_at = NOW() \
             WHERE id = $8 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 AND owner_user_id = $4",
        )
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
        .bind::<diesel::sql_types::Text, _>(&exchanged.item_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(institution_id.as_deref())
        .bind::<diesel::sql_types::Text, _>(country.to_ascii_uppercase())
        .bind::<diesel::sql_types::Uuid, _>(connection_uuid)
        .execute(&mut conn)?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.plaid_consent_authorized",
            "ok",
            "medium",
            &event_metadata(&consent, "Plaid hosted Link authorization"),
        );
        consent
    };
    let view = public_consent_view(&consent, now);
    Ok(Json(json!({
        "consent": view,
        "read_only": true,
        "selected_accounts": selected_accounts.len(),
        "item_id": exchanged.item_id,
    })))
}
/// POST /api/integrations/plaid/webhook
///
/// Deliveries are verified by `verify_plaid_verification` (ES256 JWT body
/// digest, freshness and pinned verification key) before a coalesced Item
/// refresh is scheduled through the shared bank-feed event queue.
pub async fn webhook(
    State(state): State<Arc<IntegrationState>>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Result<Json<Value>, IntegrationError> {
    crate::plaid_webhook_handler::handle_webhook(state, headers, body).await
}
