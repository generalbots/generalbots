//! TrueLayer market, institution and account eligibility HTTP surface (#4392).
//!
//! The pure selection rules live in `botbanking::truelayer_eligibility`; this
//! handler exposes the same fail-closed report to the Build/Integrations
//! detail before a hosted consent is started and lets the consent path enforce
//! the report when institution/account metadata is supplied.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botbanking::truelayer::{
    evaluate_truelayer_selection, validate_truelayer_read_scopes, TruelayerSelectionReport,
    TruelayerSelectionRequest, BUSINESS_ACCOUNT_TYPES, READ_ONLY_SCOPES, SUPPORTED_COUNTRIES,
    SUPPORTED_CURRENCIES,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::banking::ensure_schema;
use crate::error::IntegrationError;
use crate::repository;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

#[derive(Debug, Deserialize)]
pub struct TruelayerEligibilityRequest {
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

/// Safe public report rendered by the Integrations detail panel. Only masked
/// account labels are included; raw account numbers and tokens never enter the
/// response.
pub fn selection_json(report: &TruelayerSelectionReport) -> Value {
    json!({
        "institution": {
            "institution_id": report.institution.institution_id,
            "institution_name": report.institution.institution_name,
            "country": report.institution.country,
            "currency": report.institution.currency,
            "business_supported": report.institution.business_supported,
            "eligible": report.institution.eligible,
            "reason_code": report.institution.reason_code,
            "limitation": report.institution.limitation,
        },
        "accounts": report.accounts.iter().map(|account| json!({
            "account_id": account.account_id,
            "institution_id": account.institution_id,
            "institution_name": account.institution_name,
            "country": account.country,
            "currency": account.currency,
            "masked_account": account.masked_account,
            "account_type": account.account_type,
            "eligible": account.eligible,
            "reason_code": account.reason_code,
            "limitation": account.limitation,
        })).collect::<Vec<_>>(),
        "eligible_accounts": report.eligible_accounts.iter().map(|account| json!({
            "account_id": account.provider_account_id,
            "institution_id": account.institution_id,
            "institution_name": account.institution_name,
            "masked_account": account.masked_account,
            "currency": account.currency,
            "country": account.country,
            "account_type": account.account_type,
            "timezone": account.timezone,
        })).collect::<Vec<_>>(),
        "missing_permission": report.missing_permission,
        "ready": report.ready,
        "actionable_reason": report.actionable_reason,
        "read_only_scopes": READ_ONLY_SCOPES,
        "supported_countries": SUPPORTED_COUNTRIES,
        "supported_currencies": SUPPORTED_CURRENCIES,
        "business_account_types": BUSINESS_ACCOUNT_TYPES,
    })
}

/// Enforces read-only scopes on every TrueLayer consent start and, when the
/// caller supplies institution/account metadata, fails closed unless the
/// selection is fully eligible for an approved account.
pub fn enforce_consent_selection(
    country: Option<&str>,
    institution: Option<&Value>,
    account_metadata: &[Value],
    requested_accounts: &[String],
    scopes: &[String],
    business_requested: bool,
) -> Result<(), IntegrationError> {
    validate_truelayer_read_scopes(scopes)
        .map_err(|error| IntegrationError::Validation(error.to_string()))?;
    let Some(institution) = institution else {
        return Ok(());
    };
    if account_metadata.is_empty() {
        return Err(IntegrationError::Validation(
            "account metadata is required to verify TrueLayer eligibility".to_string(),
        ));
    }
    let institution_country = institution
        .get("country")
        .and_then(Value::as_str)
        .or_else(|| {
            institution
                .get("countries")
                .and_then(Value::as_array)
                .and_then(|countries| countries.first())
                .and_then(Value::as_str)
        });
    let resolved_country = country
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or(institution_country)
        .unwrap_or("");
    let report = evaluate_truelayer_selection(&TruelayerSelectionRequest {
        country: resolved_country.to_string(),
        institution: institution.clone(),
        accounts: account_metadata.to_vec(),
        granted_accounts: requested_accounts.to_vec(),
        scopes: scopes.to_vec(),
        provider_enabled: true,
        business_requested,
    });
    report
        .ensure_ready()
        .map(|_| ())
        .map_err(|error| IntegrationError::Validation(error.to_string()))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/banking/truelayer/eligibility
pub async fn eligibility(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(request): Json<TruelayerEligibilityRequest>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    {
        let mut conn = state.pool.get()?;
        ensure_schema(&mut conn)?;
        let row = repository::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?;
        if !row.provider_slug.eq_ignore_ascii_case("truelayer") {
            return Err(IntegrationError::Validation(
                "this endpoint is only available for the TrueLayer provider".to_string(),
            ));
        }
    }
    let report = evaluate_truelayer_selection(&TruelayerSelectionRequest {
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
