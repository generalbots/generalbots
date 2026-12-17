//! Read-only Wise balance statement planner, response adapter and stable
//! source-key merge (#4393).
//!
//! This module never performs network I/O and never exposes provider
//! credentials. The Wise adapter uses it to validate a bounded statement
//! request before dispatch, map provider failures to distinct outcomes, and
//! normalize statement rows for the shared banking importer without inventing
//! identity or dropping original currency/fee/conversion evidence.

use std::collections::BTreeSet;
use std::fmt;

use chrono::{DateTime, Datelike, NaiveDate, SecondsFormat, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Wise caps one statement interval at 469 days.
pub const WISE_STATEMENT_MAX_DAYS: i64 = 469;
pub const WISE_STATEMENT_ORIGIN: &str = "https://api.wise.com";

pub const ERR_STATEMENT_PERMISSION_MISSING: &str = "statement_permission_missing";
pub const ERR_STATEMENT_REAUTHORIZATION_REQUIRED: &str = "statement_reauthorization_required";
pub const ERR_STATEMENT_ACCESS_UNSUPPORTED: &str = "statement_access_unsupported";
pub const ERR_STATEMENT_RESPONSE_PARTIAL: &str = "statement_response_partial";
pub const ERR_STATEMENT_RESPONSE_INVALID: &str = "statement_response_invalid";
pub const ERR_STATEMENT_REQUEST_INVALID: &str = "statement_request_invalid";
pub const ERR_STATEMENT_RATE_LIMITED: &str = "statement_rate_limited";
pub const ERR_STATEMENT_PROVIDER_UNAVAILABLE: &str = "statement_provider_unavailable";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WiseStatementError {
    PermissionMissing,
    ReauthorizationRequired,
    AccessUnsupported,
    PartialResponse,
    InvalidResponse,
    InvalidRequest(String),
    RateLimited,
    ProviderUnavailable,
}

impl WiseStatementError {
    pub fn as_code(&self) -> &'static str {
        match self {
            Self::PermissionMissing => ERR_STATEMENT_PERMISSION_MISSING,
            Self::ReauthorizationRequired => ERR_STATEMENT_REAUTHORIZATION_REQUIRED,
            Self::AccessUnsupported => ERR_STATEMENT_ACCESS_UNSUPPORTED,
            Self::PartialResponse => ERR_STATEMENT_RESPONSE_PARTIAL,
            Self::InvalidResponse => ERR_STATEMENT_RESPONSE_INVALID,
            Self::InvalidRequest(_) => ERR_STATEMENT_REQUEST_INVALID,
            Self::RateLimited => ERR_STATEMENT_RATE_LIMITED,
            Self::ProviderUnavailable => ERR_STATEMENT_PROVIDER_UNAVAILABLE,
        }
    }

    pub fn requires_authorization(&self) -> bool {
        matches!(
            self,
            Self::PermissionMissing | Self::ReauthorizationRequired
        )
    }
}

impl fmt::Display for WiseStatementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionMissing => {
                formatter.write_str("the Wise token cannot read balance statements")
            }
            Self::ReauthorizationRequired => {
                formatter.write_str("Wise statement access requires renewed authorization")
            }
            Self::AccessUnsupported => {
                formatter.write_str("the Wise profile or balance does not support statements")
            }
            Self::PartialResponse => {
                formatter.write_str("Wise returned an incomplete balance statement")
            }
            Self::InvalidResponse => {
                formatter.write_str("Wise returned an invalid balance statement")
            }
            Self::InvalidRequest(detail) => write!(formatter, "invalid statement request: {detail}"),
            Self::RateLimited => formatter.write_str("Wise rate limited the statement request"),
            Self::ProviderUnavailable => {
                formatter.write_str("Wise statement service is unavailable")
            }
        }
    }
}

impl std::error::Error for WiseStatementError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WiseBalanceSelection {
    pub balance_id: String,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WiseStatementSyncRequest {
    pub profile_id: String,
    #[serde(default)]
    pub balances: Vec<WiseBalanceSelection>,
    #[serde(alias = "intervalStart")]
    pub interval_start: String,
    #[serde(alias = "intervalEnd")]
    pub interval_end: String,
    #[serde(default)]
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WiseStatementPlan {
    pub profile_id: String,
    pub balance_id: String,
    pub currency: String,
    pub interval_start: String,
    pub interval_end: String,
    pub path: String,
    pub query: Vec<(String, String)>,
}

fn valid_wise_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value.chars().all(|character| character.is_ascii_digit())
}

pub fn normalize_balance_selection(
    balances: &[WiseBalanceSelection],
) -> Result<Vec<WiseBalanceSelection>, WiseStatementError> {
    if balances.is_empty() {
        return Err(WiseStatementError::InvalidRequest(
            "at least one Wise balance must be selected".to_string(),
        ));
    }
    let mut seen = BTreeSet::new();
    let mut cleaned = Vec::with_capacity(balances.len());
    for balance in balances {
        let balance_id = balance.balance_id.trim().to_string();
        if !valid_wise_id(&balance_id) {
            return Err(WiseStatementError::InvalidRequest(
                "balance_id must be a Wise numeric identifier".to_string(),
            ));
        }
        let currency = balance.currency.trim().to_ascii_uppercase();
        if currency.len() != 3 || !currency.chars().all(|character| character.is_ascii_alphabetic())
        {
            return Err(WiseStatementError::InvalidRequest(
                "currency must be an ISO 4217 alphabetic code".to_string(),
            ));
        }
        if seen.insert(balance_id.clone()) {
            cleaned.push(WiseBalanceSelection {
                balance_id,
                currency,
            });
        }
    }
    Ok(cleaned)
}

fn parse_interval_bound(raw: &str, end_of_day: bool) -> Result<DateTime<Utc>, WiseStatementError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(WiseStatementError::InvalidRequest(
            "statement interval bound is required".to_string(),
        ));
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(parsed.with_timezone(&Utc));
    }
    let date = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        WiseStatementError::InvalidRequest(
            "statement interval must be RFC 3339 or YYYY-MM-DD".to_string(),
        )
    })?;
    let (hour, minute, second, nano) = if end_of_day {
        (23, 59, 59, 999_000_000)
    } else {
        (0, 0, 0, 0)
    };
    Utc.with_ymd_and_hms(date.year(), date.month(), date.day(), hour, minute, second)
        .single()
        .map(|value| match value.with_nanosecond(nano) {
            Some(adjusted) => adjusted,
            None => value,
        })
        .ok_or_else(|| {
            WiseStatementError::InvalidRequest("statement interval date is invalid".to_string())
        })
}

pub fn validate_statement_window(
    start: &str,
    end: &str,
) -> Result<(DateTime<Utc>, DateTime<Utc>), WiseStatementError> {
    let start_at = parse_interval_bound(start, false)?;
    let end_at = parse_interval_bound(end, true)?;
    if end_at <= start_at {
        return Err(WiseStatementError::InvalidRequest(
            "statement interval_end must be after interval_start".to_string(),
        ));
    }
    if end_at.signed_duration_since(start_at) > chrono::Duration::days(WISE_STATEMENT_MAX_DAYS) {
        return Err(WiseStatementError::InvalidRequest(format!(
            "statement interval cannot exceed {WISE_STATEMENT_MAX_DAYS} days"
        )));
    }
    Ok((start_at, end_at))
}

pub fn plan_statement_request(
    profile_id: &str,
    balance_id: &str,
    currency: &str,
    interval_start: &str,
    interval_end: &str,
) -> Result<WiseStatementPlan, WiseStatementError> {
    let profile_id = profile_id.trim().to_string();
    if !valid_wise_id(&profile_id) {
        return Err(WiseStatementError::InvalidRequest(
            "profile_id must be a Wise numeric identifier".to_string(),
        ));
    }
    let balance_id = balance_id.trim().to_string();
    if !valid_wise_id(&balance_id) {
        return Err(WiseStatementError::InvalidRequest(
            "balance_id must be a Wise numeric identifier".to_string(),
        ));
    }
    let currency = currency.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|character| character.is_ascii_alphabetic()) {
        return Err(WiseStatementError::InvalidRequest(
            "currency must be an ISO 4217 alphabetic code".to_string(),
        ));
    }
    let (start_at, end_at) = validate_statement_window(interval_start, interval_end)?;
    let start = start_at.to_rfc3339_opts(SecondsFormat::Millis, true);
    let end = end_at.to_rfc3339_opts(SecondsFormat::Millis, true);
    Ok(WiseStatementPlan {
        path: format!(
            "/v1/profiles/{profile_id}/balance-statements/{balance_id}/statement.json"
        ),
        query: vec![
            ("currency".to_string(), currency.clone()),
            ("intervalStart".to_string(), start.clone()),
            ("intervalEnd".to_string(), end.clone()),
            ("type".to_string(), "COMPACT".to_string()),
        ],
        profile_id,
        balance_id,
        currency,
        interval_start: start,
        interval_end: end,
    })
}

pub fn plan_from_params(params: &Value) -> Result<WiseStatementPlan, WiseStatementError> {
    let text = |keys: &[&str], required: bool| -> Result<String, WiseStatementError> {
        for key in keys {
            if let Some(value) = params.get(*key) {
                if let Some(raw) = value.as_str() {
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() {
                        return Ok(trimmed.to_string());
                    }
                }
            }
        }
        if required {
            Err(WiseStatementError::InvalidRequest(format!(
                "{} is required",
                keys.first().copied().unwrap_or("parameter")
            )))
        } else {
            Ok(String::new())
        }
    };
    let profile_id = text(&["profile_id", "profileId"], true)?;
    let balance_id = text(&["balance_id", "balanceId"], true)?;
    let currency = text(&["currency"], true)?;
    let interval_start = text(&["interval_start", "intervalStart", "start"], true)?;
    let interval_end = text(&["interval_end", "intervalEnd", "end"], true)?;
    let statement_type = text(&["type", "statement_type"], false)?;
    if !statement_type.is_empty() && !statement_type.eq_ignore_ascii_case("COMPACT") {
        return Err(WiseStatementError::InvalidRequest(
            "only COMPACT balance statements are supported".to_string(),
        ));
    }
    plan_statement_request(
        &profile_id,
        &balance_id,
        &currency,
        &interval_start,
        &interval_end,
    )
}

pub fn classify_http_failure(status: u16, provider_code: Option<&str>) -> WiseStatementError {
    let code = provider_code.unwrap_or("").trim().to_ascii_lowercase();
    if code.contains("sca")
        || code.contains("reauth")
        || code.contains("one_time")
        || code.contains("otp")
        || code.contains("2fa")
    {
        return WiseStatementError::ReauthorizationRequired;
    }
    match status {
        401 => WiseStatementError::ReauthorizationRequired,
        403 => {
            if code.contains("token") || code.contains("authenticate") || code.contains("auth") {
                WiseStatementError::ReauthorizationRequired
            } else {
                WiseStatementError::PermissionMissing
            }
        }
        404 | 405 | 422 => WiseStatementError::AccessUnsupported,
        400 => WiseStatementError::InvalidRequest("provider rejected statement request".to_string()),
        429 => WiseStatementError::RateLimited,
        _ if status >= 500 => WiseStatementError::ProviderUnavailable,
        _ => WiseStatementError::ProviderUnavailable,
    }
}

#[path = "wise_statements_adapt.rs"]
mod adapt;

pub use adapt::{
    adapt_statement, has_statement_scope, merge_statement_pages, MergedWiseStatements,
    WiseStatementPage, WiseStatementRow,
};
