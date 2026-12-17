//! TrueLayer market, institution and permission eligibility (#4392).
//!
//! Rules are pure and fail closed: only the explicit deployment country
//! allowlist, supported bank business accounts and read-only scopes are
//! eligible. Unsupported institutions or markets stay unavailable rather than
//! being presented as connectable.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::truelayer::{
    expected_currency, mask_text, masked_account, normalize_account, normalize_country,
    normalize_currency, NormalizedAccount, TruelayerError, BUSINESS_ACCOUNT_TYPES,
    READ_ONLY_SCOPES, SUPPORTED_COUNTRIES,
};

pub const LIMIT_UNSUPPORTED_COUNTRY: &str = "unsupported_country";
pub const LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT: &str = "unsupported_business_account";
pub const LIMIT_UNSUPPORTED_MARKET: &str = "unsupported_market";
pub const LIMIT_ACCOUNT_NOT_GRANTED: &str = "account_not_granted";
pub const LIMIT_MISSING_PERMISSION: &str = "missing_read_permission";
pub const LIMIT_UNSUPPORTED_ACCOUNT_TYPE: &str = "unsupported_account_type";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstitutionEligibility {
    pub institution_id: String,
    pub institution_name: String,
    pub country: String,
    pub currency: String,
    pub business_supported: bool,
    pub eligible: bool,
    pub reason_code: Option<&'static str>,
    pub limitation: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TruelayerSelectionRequest {
    pub country: String,
    pub institution: Value,
    pub accounts: Vec<Value>,
    pub granted_accounts: Vec<String>,
    pub scopes: Vec<String>,
    pub provider_enabled: bool,
    pub business_requested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TruelayerAccountDecision {
    pub account_id: String,
    pub institution_id: Option<String>,
    pub institution_name: Option<String>,
    pub country: String,
    pub currency: String,
    pub masked_account: String,
    pub account_type: String,
    pub eligible: bool,
    pub reason_code: Option<&'static str>,
    pub limitation: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TruelayerSelectionReport {
    pub institution: InstitutionEligibility,
    pub accounts: Vec<TruelayerAccountDecision>,
    pub eligible_accounts: Vec<NormalizedAccount>,
    pub missing_permission: Option<String>,
    pub ready: bool,
    pub actionable_reason: Option<String>,
}

impl TruelayerSelectionReport {
    pub fn ensure_ready(&self) -> Result<Vec<NormalizedAccount>, TruelayerError> {
        if let Some(permission) = self.missing_permission.as_deref() {
            return Err(TruelayerError::MissingPermission {
                permission: permission.to_string(),
            });
        }
        if !self.institution.eligible {
            return Err(TruelayerError::UnsupportedMarket {
                country: self.institution.country.clone(),
                currency: self.institution.currency.clone(),
                account_type: self
                    .institution
                    .reason_code
                    .unwrap_or(LIMIT_UNSUPPORTED_MARKET)
                    .to_string(),
            });
        }
        if self.eligible_accounts.is_empty() {
            if let Some(decision) = self.accounts.iter().find(|account| !account.eligible) {
                return Err(TruelayerError::UnsupportedMarket {
                    country: decision.country.clone(),
                    currency: decision.currency.clone(),
                    account_type: decision
                        .reason_code
                        .unwrap_or(LIMIT_UNSUPPORTED_ACCOUNT_TYPE)
                        .to_string(),
                });
            }
            return Err(TruelayerError::AccountNotGranted);
        }
        Ok(self.eligible_accounts.clone())
    }
}

pub fn validate_truelayer_read_scopes(scopes: &[String]) -> Result<(), TruelayerError> {
    if scopes.is_empty() {
        return Err(TruelayerError::ScopeNotReadOnly(
            "at least one read scope is required".to_string(),
        ));
    }
    for scope in scopes {
        let normalized = scope.trim().to_ascii_lowercase();
        if !READ_ONLY_SCOPES.contains(&normalized.as_str()) {
            return Err(TruelayerError::ScopeNotReadOnly(scope.clone()));
        }
    }
    Ok(())
}

fn institution_country(raw: &Value, deployment_country: &str) -> String {
    raw.get("country")
        .and_then(Value::as_str)
        .or_else(|| {
            raw.get("countries")
                .and_then(Value::as_array)
                .and_then(|countries| countries.first())
                .and_then(Value::as_str)
        })
        .map(normalize_country)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| normalize_country(deployment_country))
}

fn institution_country_listed(raw: &Value, country: &str) -> bool {
    match raw.get("countries").and_then(Value::as_array) {
        Some(countries) => countries
            .iter()
            .filter_map(Value::as_str)
            .any(|value| normalize_country(value) == country),
        None => true,
    }
}

fn supports_business_accounts(raw: &Value) -> bool {
    if let Some(flag) = raw.get("business_accounts").and_then(Value::as_bool) {
        return flag;
    }
    if let Some(flag) = raw
        .get("supports_business_accounts")
        .and_then(Value::as_bool)
    {
        return flag;
    }
    match raw.get("account_types").and_then(Value::as_array) {
        Some(types) => types.iter().filter_map(Value::as_str).any(|value| {
            let normalized = value.trim().to_ascii_lowercase().replace([' ', '-'], "_");
            BUSINESS_ACCOUNT_TYPES.contains(&normalized.as_str())
        }),
        None => false,
    }
}

pub fn evaluate_truelayer_institution(
    raw: &Value,
    deployment_country: &str,
    business_requested: bool,
) -> InstitutionEligibility {
    let country = institution_country(raw, deployment_country);
    let currency = expected_currency(&country)
        .unwrap_or("")
        .to_string();
    let institution_id = raw
        .get("institution_id")
        .or_else(|| raw.get("provider_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let institution_name = raw
        .get("institution_name")
        .or_else(|| raw.get("display_name"))
        .and_then(Value::as_str)
        .map(|value| mask_text(value, 80))
        .unwrap_or_default();
    let business_supported = supports_business_accounts(raw);
    let country_supported = SUPPORTED_COUNTRIES.contains(&country.as_str())
        && institution_country_listed(raw, &country);
    let (eligible, reason_code, limitation) = if !country_supported {
        (
            false,
            Some(LIMIT_UNSUPPORTED_COUNTRY),
            Some("This institution is not available in a supported TrueLayer market".to_string()),
        )
    } else if business_requested && !business_supported {
        (
            false,
            Some(LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT),
            Some("This institution does not expose a supported business account".to_string()),
        )
    } else if institution_id.is_empty() {
        (
            false,
            Some(LIMIT_UNSUPPORTED_MARKET),
            Some("The institution identifier is missing from the provider directory".to_string()),
        )
    } else {
        (true, None, None)
    };
    InstitutionEligibility {
        institution_id,
        institution_name,
        country,
        currency,
        business_supported,
        eligible,
        reason_code,
        limitation,
    }
}

fn normalize_scopes(scopes: &[String]) -> Vec<String> {
    if scopes.is_empty() {
        return READ_ONLY_SCOPES.iter().map(|scope| scope.to_string()).collect();
    }
    scopes
        .iter()
        .map(|scope| scope.trim().to_string())
        .filter(|scope| !scope.is_empty())
        .collect()
}

pub fn evaluate_truelayer_selection(request: &TruelayerSelectionRequest) -> TruelayerSelectionReport {
    let institution = evaluate_truelayer_institution(
        &request.institution,
        &request.country,
        request.business_requested,
    );
    let scopes = normalize_scopes(&request.scopes);
    let missing_permission = validate_truelayer_read_scopes(&scopes)
        .err()
        .map(|error| error.to_string());
    let granted: BTreeSet<&str> = request
        .granted_accounts
        .iter()
        .map(|account| account.trim())
        .filter(|account| !account.is_empty())
        .collect();
    let mut accounts = Vec::new();
    let mut eligible_accounts = Vec::new();
    for raw in &request.accounts {
        let raw_id = raw
            .get("account_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        match normalize_account(raw, &request.country, request.provider_enabled) {
            Ok(account) => {
                if !institution.eligible {
                    accounts.push(TruelayerAccountDecision {
                        account_id: account.provider_account_id.clone(),
                        institution_id: account.institution_id.clone(),
                        institution_name: account.institution_name.clone(),
                        country: account.country.clone(),
                        currency: account.currency.clone(),
                        masked_account: account.masked_account.clone(),
                        account_type: account.account_type.clone(),
                        eligible: false,
                        reason_code: institution.reason_code,
                        limitation: institution.limitation.clone(),
                    });
                    continue;
                }
                if !granted.is_empty() && !granted.contains(account.provider_account_id.as_str()) {
                    accounts.push(TruelayerAccountDecision {
                        account_id: account.provider_account_id.clone(),
                        institution_id: account.institution_id.clone(),
                        institution_name: account.institution_name.clone(),
                        country: account.country.clone(),
                        currency: account.currency.clone(),
                        masked_account: account.masked_account.clone(),
                        account_type: account.account_type.clone(),
                        eligible: false,
                        reason_code: Some(LIMIT_ACCOUNT_NOT_GRANTED),
                        limitation: Some(
                            "This account was not selected in the grant and is not connected"
                                .to_string(),
                        ),
                    });
                    continue;
                }
                accounts.push(TruelayerAccountDecision {
                    account_id: account.provider_account_id.clone(),
                    institution_id: account.institution_id.clone(),
                    institution_name: account.institution_name.clone(),
                    country: account.country.clone(),
                    currency: account.currency.clone(),
                    masked_account: account.masked_account.clone(),
                    account_type: account.account_type.clone(),
                    eligible: missing_permission.is_none(),
                    reason_code: missing_permission.as_ref().map(|_| LIMIT_MISSING_PERMISSION),
                    limitation: missing_permission.clone(),
                });
                if missing_permission.is_none() {
                    eligible_accounts.push(account);
                }
            }
            Err(error) => {
                let currency = normalize_currency(
                    raw.get("currency").and_then(Value::as_str).unwrap_or(""),
                );
                accounts.push(TruelayerAccountDecision {
                    account_id: raw_id,
                    institution_id: if institution.institution_id.is_empty() {
                        None
                    } else {
                        Some(institution.institution_id.clone())
                    },
                    institution_name: if institution.institution_name.is_empty() {
                        None
                    } else {
                        Some(institution.institution_name.clone())
                    },
                    country: institution.country.clone(),
                    currency,
                    masked_account: masked_account(raw),
                    account_type: raw
                        .get("account_type")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    eligible: false,
                    reason_code: Some(error.code()),
                    limitation: Some(error.to_string()),
                });
            }
        }
    }
    let ready = institution.eligible && missing_permission.is_none() && !eligible_accounts.is_empty();
    let actionable_reason = if let Some(reason) = missing_permission.as_ref() {
        Some(reason.clone())
    } else if !institution.eligible {
        institution.limitation.clone()
    } else if eligible_accounts.is_empty() {
        Some(
            accounts
                .iter()
                .find_map(|account| account.limitation.clone())
                .unwrap_or_else(|| "Select at least one supported business account".to_string()),
        )
    } else {
        None
    };
    TruelayerSelectionReport {
        institution,
        accounts,
        eligible_accounts,
        missing_permission,
        ready,
        actionable_reason,
    }
}
