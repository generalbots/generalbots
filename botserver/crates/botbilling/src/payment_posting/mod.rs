//! #4384 unified payment posting: scope/permission resolution, atomic
//! allocation, idempotent manual receipts and linked reversals.

mod allocation;
mod manual;
mod reversal;
mod scope;

pub use allocation::{
    commit_new_payment_allocation, link_existing_allocation, CommittedAllocation,
    ExistingPaymentAllocation, NewPaymentAllocation,
};
pub use manual::record_manual_payment;
pub use reversal::reverse_payment;
pub use scope::{resolve_posting_context, PostingContext};

use axum::http::StatusCode;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use sha2::{Digest, Sha256};
use std::str::FromStr;

use crate::receipt_core::ReviewError;

#[derive(Debug)]
pub enum PostingError {
    Api(StatusCode, String),
    Diesel(diesel::result::Error),
}

impl PostingError {
    pub(crate) fn api(status: StatusCode, message: impl Into<String>) -> Self {
        Self::Api(status, message.into())
    }

    pub(crate) fn conflict(message: impl Into<String>) -> Self {
        Self::Api(StatusCode::CONFLICT, message.into())
    }

    pub(crate) fn into_http(self) -> (StatusCode, String) {
        match self {
            Self::Api(status, message) => {
                if status == StatusCode::INTERNAL_SERVER_ERROR {
                    tracing::error!("billing payment posting failure: {message}");
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "The payment could not be processed".to_string(),
                    )
                } else {
                    (status, message)
                }
            }
            Self::Diesel(error) => {
                tracing::error!("billing payment posting database error: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The payment could not be processed".to_string(),
                )
            }
        }
    }
}

impl From<diesel::result::Error> for PostingError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Diesel(error)
    }
}

impl From<(StatusCode, String)> for PostingError {
    fn from(error: (StatusCode, String)) -> Self {
        Self::Api(error.0, error.1)
    }
}

impl From<ReviewError> for PostingError {
    fn from(error: ReviewError) -> Self {
        let status = match error {
            ReviewError::InvoiceNotFound
            | ReviewError::CreditNotFound
            | ReviewError::BranchMismatch => StatusCode::NOT_FOUND,
            ReviewError::InvalidAmount => StatusCode::BAD_REQUEST,
            _ => StatusCode::CONFLICT,
        };
        Self::Api(status, error.to_string())
    }
}

pub(crate) fn same_currency(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

pub(crate) fn invoice_status_allows_posting(status: &str) -> bool {
    !matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "void" | "voided" | "cancelled" | "canceled"
    )
}

pub(crate) fn payment_status_is_settled(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "completed" | "paid" | "succeeded"
    )
}

pub(crate) fn revision_matches(expected: Option<&str>, updated_at: &DateTime<Utc>) -> bool {
    let Some(expected) = expected.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    if expected == updated_at.timestamp_millis().to_string() {
        return true;
    }
    DateTime::parse_from_rfc3339(expected)
        .map(|parsed| parsed.with_timezone(&Utc) == *updated_at)
        .unwrap_or(false)
}

pub(crate) fn request_fingerprint(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0u8]);
    }
    hex::encode(hasher.finalize())
}

pub(crate) fn bd_from_minor(minor: i64) -> BigDecimal {
    let sign = if minor < 0 { "-" } else { "" };
    let absolute = minor.unsigned_abs();
    let text = format!("{}{}.{:02}", sign, absolute / 100, absolute % 100);
    BigDecimal::from_str(&text).unwrap_or_else(|_| BigDecimal::from(0))
}

pub(crate) fn exact_minor_units(amount: f64, field: &str) -> Result<i64, PostingError> {
    if !amount.is_finite() || amount <= 0.0 {
        return Err(PostingError::api(
            StatusCode::BAD_REQUEST,
            format!("{field} must be greater than zero"),
        ));
    }
    let scaled = amount * 100.0;
    let rounded = scaled.round();
    if (rounded / 100.0 - amount).abs() > 0.000_001 {
        return Err(PostingError::api(
            StatusCode::BAD_REQUEST,
            format!("{field} must have at most two decimal places"),
        ));
    }
    if rounded > 9_000_000_000_000.0 {
        return Err(PostingError::api(
            StatusCode::BAD_REQUEST,
            format!("{field} is too large"),
        ));
    }
    let minor = rounded as i64;
    if minor <= 0 {
        return Err(PostingError::api(
            StatusCode::BAD_REQUEST,
            format!("{field} must be greater than zero"),
        ));
    }
    Ok(minor)
}

pub(crate) fn trimmed_limited(value: Option<&str>, limit: usize) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(limit).collect::<String>())
}

pub(crate) fn advisory_lock(
    conn: &mut PgConnection,
    key: &str,
) -> Result<(), diesel::result::Error> {
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind::<diesel::sql_types::Text, _>(key)
        .execute(conn)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::payment_status_is_settled;

    #[test]
    fn only_successful_payment_states_count_as_settled() {
        for status in ["completed", "paid", "succeeded"] {
            assert!(payment_status_is_settled(status), "{status}");
        }
        for status in [
            "pending",
            "processing",
            "failed",
            "refunded",
            "reversed",
            "voided",
            "unknown",
            "",
        ] {
            assert!(!payment_status_is_settled(status), "{status}");
        }
    }
}
