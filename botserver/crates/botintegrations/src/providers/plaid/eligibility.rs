//! Plaid institution/account selection checks executed before import (#4391).
//!
//! The pure rules live in `botbanking::plaid`; this wrapper converts catalog
//! selection input into an actionable report for the Integrations detail and
//! the consent endpoint.

use serde_json::Value;

use crate::providers::plaid::{
    evaluate_institution, normalize_account, validate_read_only_permissions, InstitutionEligibility,
    NormalizedAccount, PlaidError, READ_ONLY_SCOPES,
};

#[derive(Debug, Clone)]
pub struct PlaidSelectionRequest {
    pub country: String,
    pub institution: Value,
    pub accounts: Vec<Value>,
    pub granted_accounts: Vec<String>,
    pub scopes: Vec<String>,
    pub provider_enabled: bool,
    pub business_requested: bool,
}

#[derive(Debug, Clone)]
pub struct PlaidAccountDecision {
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
pub struct PlaidSelectionReport {
    pub institution: InstitutionEligibility,
    pub accounts: Vec<PlaidAccountDecision>,
    pub eligible_accounts: Vec<NormalizedAccount>,
    pub missing_permission: Option<String>,
    pub ready: bool,
    pub actionable_reason: Option<String>,
}

impl PlaidSelectionReport {
    /// Fail before connecting/importing when the institution, product,
    /// permission set or selected accounts are not fully eligible.
    pub fn ensure_ready(&self) -> Result<Vec<NormalizedAccount>, PlaidError> {
        if let Some(reason) = self.missing_permission.as_deref() {
            return Err(PlaidError::MissingPermission {
                permission: reason.to_string(),
            });
        }
        self.institution.ensure_eligible()?;
        if self.eligible_accounts.is_empty() {
            if let Some(decision) = self.accounts.iter().find(|account| !account.eligible) {
                return Err(PlaidError::UnsupportedMarket {
                    country: decision.country.clone(),
                    currency: decision.currency.clone(),
                    account_type: decision.reason_code.unwrap_or("account_not_supported").to_string(),
                });
            }
            return Err(PlaidError::AccountNotGranted);
        }
        Ok(self.eligible_accounts.clone())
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

/// Evaluate an institution + account selection and report exact limitations
/// before import without marking unsupported accounts as connected.
pub fn evaluate_plaid_selection(request: &PlaidSelectionRequest) -> PlaidSelectionReport {
    let institution = evaluate_institution(
        &request.institution,
        &request.country,
        request.business_requested,
    );
    let scopes = normalize_scopes(&request.scopes);
    let missing_permission = validate_read_only_permissions(&scopes)
        .err()
        .map(|error| error.to_string());
    let granted: std::collections::BTreeSet<&str> = request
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
                    accounts.push(PlaidAccountDecision {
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
                    accounts.push(PlaidAccountDecision {
                        account_id: account.provider_account_id.clone(),
                        institution_id: account.institution_id.clone(),
                        institution_name: account.institution_name.clone(),
                        country: account.country.clone(),
                        currency: account.currency.clone(),
                        masked_account: account.masked_account.clone(),
                        account_type: account.account_type.clone(),
                        eligible: false,
                        reason_code: Some("account_not_granted"),
                        limitation: Some(
                            "This account was not selected in the grant and is not connected"
                                .to_string(),
                        ),
                    });
                    continue;
                }
                accounts.push(PlaidAccountDecision {
                    account_id: account.provider_account_id.clone(),
                    institution_id: account.institution_id.clone(),
                    institution_name: account.institution_name.clone(),
                    country: account.country.clone(),
                    currency: account.currency.clone(),
                    masked_account: account.masked_account.clone(),
                    account_type: account.account_type.clone(),
                    eligible: missing_permission.is_none(),
                    reason_code: missing_permission.as_ref().map(|_| "missing_read_permission"),
                    limitation: missing_permission.clone(),
                });
                if missing_permission.is_none() {
                    eligible_accounts.push(account);
                }
            }
            Err(error) => {
                accounts.push(PlaidAccountDecision {
                    account_id: raw_id,
                    institution_id: institution_identifier(&institution),
                    institution_name: Some(institution.institution_name.clone()),
                    country: institution.country.clone(),
                    currency: institution.currency.clone(),
                    masked_account: crate::providers::plaid::masked_account(raw),
                    account_type: raw
                        .get("account_type")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            format!(
                                "{}/{}",
                                raw.get("type").and_then(Value::as_str).unwrap_or("unknown"),
                                raw.get("subtype").and_then(Value::as_str).unwrap_or("unknown")
                            )
                        }),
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
    PlaidSelectionReport {
        institution,
        accounts,
        eligible_accounts,
        missing_permission,
        ready,
        actionable_reason,
    }
}

fn institution_identifier(institution: &InstitutionEligibility) -> Option<String> {
    if institution.institution_id.is_empty() {
        None
    } else {
        Some(institution.institution_id.clone())
    }
}
