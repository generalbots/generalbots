//! Shared transactional helpers for credit-review decisions (#4389).

use axum::http::StatusCode;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::Value;
use uuid::Uuid;

use crate::receipt_core::ReviewError;

#[derive(Debug)]
pub(crate) enum DecisionError {
    Api(StatusCode, String),
    Diesel(diesel::result::Error),
}

impl From<diesel::result::Error> for DecisionError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Diesel(error)
    }
}

impl From<(StatusCode, String)> for DecisionError {
    fn from(error: (StatusCode, String)) -> Self {
        Self::Api(error.0, error.1)
    }
}

impl DecisionError {
    pub(crate) fn api(status: StatusCode, message: impl Into<String>) -> Self {
        Self::Api(status, message.into())
    }

    pub(crate) fn into_http(self) -> (StatusCode, String) {
        match self {
            Self::Api(status, message) => {
                if status == StatusCode::INTERNAL_SERVER_ERROR {
                    tracing::error!("billing credit review failure: {message}");
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "The credit decision could not be completed".to_string(),
                    )
                } else {
                    (status, message)
                }
            }
            Self::Diesel(error) => {
                tracing::error!("billing credit review database error: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The credit decision could not be completed".to_string(),
                )
            }
        }
    }
}

impl From<ReviewError> for DecisionError {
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

pub(crate) struct ReviewInsert<'a> {
    pub branch_id: Uuid,
    pub invoice_id: Uuid,
    pub credit_id: Uuid,
    pub action: &'a str,
    pub reviewer: &'a str,
    pub reason: &'a str,
    pub idempotency_key: &'a str,
    pub fingerprint: &'a str,
    pub before_due: &'a BigDecimal,
    pub after_due: &'a BigDecimal,
    pub allocation_id: Option<Uuid>,
    pub payment_id: Option<Uuid>,
    pub response: &'a Value,
}

pub(crate) fn insert_review(
    conn: &mut PgConnection,
    review: ReviewInsert<'_>,
) -> Result<(), DecisionError> {
    let response_json = serde_json::to_string(review.response).unwrap_or_else(|_| "{}".to_string());
    diesel::sql_query(
        "INSERT INTO billing_credit_reviews \
         (id, branch_id, invoice_id, credit_id, action, reviewer, reason, idempotency_key, \
          request_fingerprint, before_due, after_due, allocation_id, payment_id, response, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14::jsonb, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(review.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(review.invoice_id)
    .bind::<diesel::sql_types::Uuid, _>(review.credit_id)
    .bind::<diesel::sql_types::Text, _>(review.action)
    .bind::<diesel::sql_types::Text, _>(review.reviewer)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(review.reason))
    .bind::<diesel::sql_types::Text, _>(review.idempotency_key)
    .bind::<diesel::sql_types::Text, _>(review.fingerprint)
    .bind::<diesel::sql_types::Numeric, _>(review.before_due)
    .bind::<diesel::sql_types::Numeric, _>(review.after_due)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(review.allocation_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(review.payment_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(response_json))
    .execute(conn)?;
    Ok(())
}

#[derive(diesel::QueryableByName)]
struct StoredReviewRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    request_fingerprint: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    response: Option<String>,
}

pub(crate) fn stored_response(
    conn: &mut PgConnection,
    branch_id: Uuid,
    idempotency_key: &str,
    fingerprint: &str,
) -> Result<Option<Value>, DecisionError> {
    let row: Option<StoredReviewRow> = diesel::sql_query(
        "SELECT request_fingerprint, response::text AS response \
         FROM billing_credit_reviews \
         WHERE branch_id = $1 AND idempotency_key = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(idempotency_key)
    .optional()?;
    match row {
        None => Ok(None),
        Some(row) => {
            if row.request_fingerprint != fingerprint {
                return Err(DecisionError::api(
                    StatusCode::CONFLICT,
                    ReviewError::IdempotencyConflict.to_string(),
                ));
            }
            Ok(Some(
                row.response
                    .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                    .unwrap_or_else(|| serde_json::json!({"status": "confirmed"})),
            ))
        }
    }
}

pub(crate) fn invoice_revision_matches(expected: &str, updated_at: &DateTime<Utc>) -> bool {
    let expected = expected.trim();
    if expected.is_empty() {
        return true;
    }
    if expected == updated_at.timestamp_millis().to_string() {
        return true;
    }
    DateTime::parse_from_rfc3339(expected)
        .map(|parsed| parsed.with_timezone(&Utc) == *updated_at)
        .unwrap_or(false)
}

pub(crate) fn nonempty_reason(value: Option<&str>, fallback: &str) -> String {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(500).collect::<String>())
        .unwrap_or_else(|| fallback.to_string())
}

pub(crate) fn parse_credit_id(raw: &str) -> Result<Uuid, DecisionError> {
    Uuid::parse_str(raw.trim())
        .map_err(|_| DecisionError::api(StatusCode::BAD_REQUEST, "credit_id must be a UUID"))
}

pub(crate) fn insert_allocation(
    conn: &mut PgConnection,
    allocation_id: Uuid,
    branch_id: Uuid,
    invoice_id: Uuid,
    payment_id: Uuid,
    credit_id: Uuid,
    amount: &BigDecimal,
    currency: &str,
    reviewer: &str,
    reason: &str,
    old_paid: &BigDecimal,
    new_paid: &BigDecimal,
    old_due: &BigDecimal,
    new_due: &BigDecimal,
) -> Result<(), DecisionError> {
    let source_id = credit_id.to_string();
    let identity = format!("bank_credit:{credit_id}");
    diesel::sql_query(
        "INSERT INTO billing_payment_allocations \
         (id, branch_id, invoice_id, payment_id, allocation_identity, source_type, \
          source_transaction_id, amount, currency, status, actor, reason, \
          old_amount_paid, new_amount_paid, old_amount_due, new_amount_due, created_at) \
         VALUES ($1, $2, $3, $4, $5, 'bank_credit', $6, $7, $8, 'posted', $9, $10, \
                 $11, $12, $13, $14, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(allocation_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(invoice_id)
    .bind::<diesel::sql_types::Uuid, _>(payment_id)
    .bind::<diesel::sql_types::Text, _>(&identity)
    .bind::<diesel::sql_types::Text, _>(&source_id)
    .bind::<diesel::sql_types::Numeric, _>(amount)
    .bind::<diesel::sql_types::Text, _>(currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(reviewer))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(reason))
    .bind::<diesel::sql_types::Numeric, _>(old_paid)
    .bind::<diesel::sql_types::Numeric, _>(new_paid)
    .bind::<diesel::sql_types::Numeric, _>(old_due)
    .bind::<diesel::sql_types::Numeric, _>(new_due)
    .execute(conn)?;
    Ok(())
}
