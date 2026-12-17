//! Wise statement sync helpers (#4393): consent error mapping, audit-safe
//! failure state and normalized feed row construction.

use axum::extract::Json;
use botbanking::feed_model::{normalized_environment, FeedStatus, FeedTransaction};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking::{public_consent_view, save_consent};
use crate::banking_core::{BankingConsent, BankingError};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;
use crate::banking_capability::ERR_STATEMENT_CAPABILITY_DISABLED;
use crate::wise_statements::{
    WiseStatementError, WiseStatementRow, ERR_STATEMENT_PERMISSION_MISSING,
    ERR_STATEMENT_PROVIDER_UNAVAILABLE, ERR_STATEMENT_REAUTHORIZATION_REQUIRED,
    ERR_STATEMENT_RESPONSE_INVALID, ERR_STATEMENT_RESPONSE_PARTIAL,
};

pub(super) fn consent_error_code(error: &BankingError) -> &'static str {
    match error {
        BankingError::ConsentExpired => ERR_STATEMENT_REAUTHORIZATION_REQUIRED,
        BankingError::ConsentRevoked => "consent_revoked",
        BankingError::ConsentNotActive => "banking_consent_required",
        BankingError::WorkspaceMismatch => "consent_inactive",
        BankingError::MissingRequiredScope(_) | BankingError::StatementPermissionRequired => {
            ERR_STATEMENT_PERMISSION_MISSING
        }
        BankingError::AccountNotAuthorized => "account_not_authorized",
        _ => "statement_access_denied",
    }
}

pub(super) fn provider_error_code(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("provider_request_failed") {
        return ERR_STATEMENT_PROVIDER_UNAVAILABLE.to_string();
    }
    if trimmed.starts_with("invalid_request") {
        return WiseStatementError::InvalidRequest(trimmed.to_string())
            .as_code()
            .to_string();
    }
    match trimmed {
        ERR_STATEMENT_PERMISSION_MISSING
        | ERR_STATEMENT_REAUTHORIZATION_REQUIRED
        | crate::wise_statements::ERR_STATEMENT_ACCESS_UNSUPPORTED
        | ERR_STATEMENT_RESPONSE_PARTIAL
        | ERR_STATEMENT_RESPONSE_INVALID
        | crate::wise_statements::ERR_STATEMENT_REQUEST_INVALID
        | crate::wise_statements::ERR_STATEMENT_RATE_LIMITED
        | ERR_STATEMENT_PROVIDER_UNAVAILABLE => trimmed.to_string(),
        _ => ERR_STATEMENT_PROVIDER_UNAVAILABLE.to_string(),
    }
}

fn failure_view(
    consent: Option<&BankingConsent>,
    now: i64,
    code: &str,
    requires_authorization: bool,
) -> Value {
    let mut payload = json!({
        "success": false,
        "provider": "wise",
        "outcome": code,
        "error_code": code,
        "requires_authorization": requires_authorization,
    });
    if let Some(consent) = consent {
        payload["banking_consent"] = public_consent_view(consent, now);
    }
    payload
}

/// Failure view when the statement capability is disabled by operator or
/// connection configuration. The consent is passed read-only so verified
/// statement evidence remains visible and is never mutated or removed.
pub(super) fn capability_disabled_view(
    consent: Option<&BankingConsent>,
    now: i64,
) -> Value {
    let mut payload = failure_view(consent, now, ERR_STATEMENT_CAPABILITY_DISABLED, false);
    payload["statement_capability"] = json!("disabled");
    payload["statement_capability_enabled"] = json!(false);
    payload
}

pub(super) fn persist_failure(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_uuid: Uuid,
    consent: Option<BankingConsent>,
    code: &str,
    requires_authorization: bool,
    now: i64,
) -> Result<Json<Value>, IntegrationError> {
    let mut conn = state.pool.get()?;
    let updated = match consent {
        Some(mut current) => {
            current.last_statement_outcome = Some(code.to_string());
            current.last_statement_error = Some(code.to_string());
            save_consent(&mut conn, scope, &current)?;
            Some(current)
        }
        None => None,
    };
    record_outcome(
        &mut conn,
        scope,
        Some(connection_uuid),
        "banking.wise_statements_denied",
        "denied",
        "medium",
        &json!({
            "provider": "wise",
            "status": "denied",
            "error_code": code,
            "reason": code,
        }),
    );
    Ok(Json(failure_view(updated.as_ref(), now, code, requires_authorization)))
}

pub(super) fn statement_feed_transaction(
    scope: &ConnectionScope,
    connection_uuid: Uuid,
    environment: &str,
    row: &WiseStatementRow,
) -> FeedTransaction {
    let source_reference = if row.is_internal_movement {
        let reference = row.conversion_link.clone().unwrap_or_else(|| {
            format!(
                "wise:conversion:{}:{}:{}",
                row.profile_id,
                row.balance_id,
                row.external_id.as_deref().unwrap_or("")
            )
        });
        Some(reference)
    } else if row.is_fee {
        Some(format!(
            "wise:fee:{}:{}",
            row.balance_id,
            row.source_reference.as_deref().unwrap_or("")
        ))
    } else {
        row.source_reference.clone()
    };
    FeedTransaction {
        branch_id: scope.branch_id.to_string(),
        provider_slug: "wise".to_string(),
        environment: normalized_environment(environment),
        connection_id: connection_uuid.to_string(),
        source_account_id: row.balance_id.clone(),
        external_id: row.external_id.clone(),
        revision: 1,
        status: FeedStatus::Posted,
        amount_minor: row.amount_minor,
        currency: row.currency.clone(),
        booking_date: row.booking_date.clone(),
        value_date: None,
        source_reference,
        reversal_of: None,
        description_masked: row.description_masked.clone(),
    }
}

pub(super) fn statement_period_payload(start: &str, end: &str, currencies: &[String]) -> Value {
    json!({
        "start": start,
        "end": end,
        "currencies": currencies,
    })
}
