//! Shared types for seller/subscription-scoped reconciliation (#4234).

use axum::http::StatusCode;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug)]
pub enum ReconError {
    Api(StatusCode, String),
    Diesel(diesel::result::Error),
    Json(serde_json::Error),
}

impl ReconError {
    pub fn api(status: StatusCode, message: impl Into<String>) -> Self {
        Self::Api(status, message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Api(StatusCode::CONFLICT, message.into())
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::Api(StatusCode::BAD_REQUEST, message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::Api(StatusCode::NOT_FOUND, message.into())
    }

    pub fn into_http(self) -> (StatusCode, String) {
        match self {
            Self::Api(status, message) => {
                if status == StatusCode::INTERNAL_SERVER_ERROR {
                    tracing::error!("billing reconciliation failure: {message}");
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "The reconciliation request could not be completed".to_string(),
                    )
                } else {
                    (status, message)
                }
            }
            Self::Diesel(error) => {
                tracing::error!("billing reconciliation database error: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The reconciliation request could not be completed".to_string(),
                )
            }
            Self::Json(error) => {
                tracing::error!("billing reconciliation payload error: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The reconciliation request could not be completed".to_string(),
                )
            }
        }
    }
}

impl From<diesel::result::Error> for ReconError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Diesel(error)
    }
}

impl From<serde_json::Error> for ReconError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProcessorIdentity {
    pub processor: String,
    pub environment: String,
    pub settlement_account: String,
}

impl ProcessorIdentity {
    pub fn new(
        processor: impl Into<String>,
        environment: impl Into<String>,
        settlement_account: impl Into<String>,
    ) -> Self {
        Self {
            processor: processor.into().trim().to_ascii_lowercase(),
            environment: environment.into().trim().to_ascii_lowercase(),
            settlement_account: settlement_account.into().trim().to_ascii_lowercase(),
        }
    }

    pub fn is_complete(&self) -> bool {
        !self.processor.is_empty()
            && !self.environment.is_empty()
            && !self.settlement_account.is_empty()
    }
}

pub fn same_currency(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

pub fn normalize_currency(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

pub fn decimal_to_minor(value: &BigDecimal) -> i64 {
    let text = value.to_string();
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.as_str()),
    };
    let mut parts = unsigned.splitn(2, '.');
    let whole = parts.next().unwrap_or("0").parse::<i64>().unwrap_or(0);
    let fraction = parts.next().unwrap_or("");
    let mut cents = fraction
        .chars()
        .filter(|character| character.is_ascii_digit())
        .collect::<String>();
    while cents.len() < 2 {
        cents.push('0');
    }
    let round_up = cents.chars().nth(2).and_then(|c| c.to_digit(10)).unwrap_or(0) >= 5;
    let mut cents_value = cents
        .chars()
        .take(2)
        .collect::<String>()
        .parse::<i64>()
        .unwrap_or(0);
    if round_up {
        cents_value += 1;
    }
    let total = whole.saturating_mul(100).saturating_add(cents_value);
    if negative {
        -total
    } else {
        total
    }
}

pub fn minor_to_decimal(minor: i64) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    let absolute = minor.unsigned_abs();
    format!("{sign}{}.{:02}", absolute / 100, absolute % 100)
}

pub fn status_is_settled(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "paid" | "settled" | "refunded" | "partially_refunded"
    )
}

pub fn status_is_void(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "void" | "voided" | "cancelled" | "canceled"
    )
}

#[derive(Debug, Clone)]
pub struct ReconEvent {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub processor: String,
    pub environment: String,
    pub settlement_account: String,
    pub event_id: String,
    pub event_kind: String,
    pub external_invoice_id: Option<String>,
    pub external_payment_id: Option<String>,
    pub external_refund_id: Option<String>,
    pub external_subscription_id: Option<String>,
    pub external_customer_id: Option<String>,
    pub subscription_id: Option<Uuid>,
    pub amount_minor: i64,
    pub currency: String,
    pub occurred_at: DateTime<Utc>,
    pub state: String,
    pub reason_code: Option<String>,
    pub reason: Option<String>,
    pub correction_invoice_id: Option<Uuid>,
    pub correction_subscription_id: Option<Uuid>,
    pub corrected_by: Option<String>,
    pub corrected_at: Option<DateTime<Utc>>,
    pub correction_reason: Option<String>,
    pub test_mode: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ReconEvent {
    pub fn processor_identity(&self) -> ProcessorIdentity {
        ProcessorIdentity::new(
            self.processor.clone(),
            self.environment.clone(),
            self.settlement_account.clone(),
        )
    }

    pub fn amount_is_invalid(&self) -> bool {
        let kind = self.event_kind.trim().to_ascii_lowercase();
        let allows_zero = matches!(
            kind.as_str(),
            "invoice_issued" | "renewal_issued" | "credit" | "credit_note"
        );
        if allows_zero {
            self.amount_minor < 0
        } else {
            self.amount_minor <= 0
        }
    }
}

#[derive(Debug, Clone)]
pub struct TargetInvoiceState {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub status: String,
    pub currency: String,
    pub total_minor: i64,
    pub net_paid_minor: i64,
    pub external_invoice_id: Option<String>,
    pub external_subscription_id: Option<Uuid>,
    pub last_provider_event_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetryOutcome {
    Applied {
        posting_kind: &'static str,
        amount_minor: i64,
        effect_key: String,
    },
    AlreadyApplied,
    IgnoredStale,
    NeedsReview(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SellerLedgerKind {
    Invoice,
    Credit,
    Payment,
    ReturnedPayment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SellerLedgerEntry {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub currency: String,
    pub kind: SellerLedgerKind,
    pub amount_minor: i64,
    pub matched: bool,
    pub occurred_at: DateTime<Utc>,
    pub reference: String,
}

/// Seller/currency totals using the documented customer-balance convention:
/// `closing = opening + invoices - credits - payments + returned payments`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SellerCurrencySummary {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub currency: String,
    pub opening_minor: i64,
    pub invoiced_minor: i64,
    pub credits_minor: i64,
    pub payments_minor: i64,
    pub returned_payments_minor: i64,
    pub closing_minor: i64,
    pub invoice_count: usize,
    pub credit_count: usize,
    pub payment_count: usize,
    pub refund_count: usize,
    pub unmatched_event_count: usize,
}

impl SellerCurrencySummary {
    pub fn expected_closing_minor(&self) -> i64 {
        self.opening_minor
            .saturating_add(self.invoiced_minor)
            .saturating_sub(self.credits_minor)
            .saturating_sub(self.payments_minor)
            .saturating_add(self.returned_payments_minor)
    }

    pub fn balanced(&self) -> bool {
        self.closing_minor == self.expected_closing_minor()
    }
}

pub const SIGN_CONVENTION: &str =
    "opening + invoices - credits - payments + returned payments = closing";
