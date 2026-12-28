//! Shared rows and conversion helpers for imported-credit review (#4389).

use axum::http::{HeaderMap, StatusCode};
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use std::str::FromStr;
use uuid::Uuid;

use crate::api_models::BillingInvoice;
use crate::receipt_core::{
    Credit, CreditStatus, ExistingPayment, Invoice,
};

#[derive(diesel::QueryableByName)]
pub(crate) struct CreditRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub kind: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub side: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub amount: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub currency: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub external_reference: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub source_reference: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub counterparty: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub booked_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub account_bank: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub account_number: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub account_branch: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub account_status: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub connection_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub import_run_id: Option<String>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct AllocationRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub payment_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub source_type: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub source_transaction_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub amount: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub currency: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub actor: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub old_amount_paid: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub new_amount_paid: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub old_amount_due: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub new_amount_due: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct ReviewRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub credit_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub action: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub reviewer: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub before_due: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub after_due: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub allocation_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub payment_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct DiscrepancyRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub allocation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub credit_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub reason: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub original_amount: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    pub corrected_amount: Option<BigDecimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub corrected_status: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub raised_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub resolved: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub resolution: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub resolved_by: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
}

pub(crate) fn err(status: StatusCode, message: impl Into<String>) -> (StatusCode, String) {
    let message = message.into();
    let safe = if status == StatusCode::INTERNAL_SERVER_ERROR {
        tracing::error!("billing credit review internal error: {message}");
        "The credit review could not be completed".to_string()
    } else {
        message
    };
    (status, safe)
}

pub(crate) fn db_err(error: diesel::result::Error, context: &str) -> (StatusCode, String) {
    err(StatusCode::INTERNAL_SERVER_ERROR, format!("{context}: {error}"))
}

pub(crate) fn minor_from_bd(value: &BigDecimal) -> i64 {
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
    if negative { -total } else { total }
}

pub(crate) fn bd_from_minor(minor: i64) -> BigDecimal {
    let sign = if minor < 0 { "-" } else { "" };
    let absolute = minor.unsigned_abs();
    let text = format!("{}{}.{:02}", sign, absolute / 100, absolute % 100);
    BigDecimal::from_str(&text).unwrap_or_else(|_| BigDecimal::from(0))
}

pub(crate) fn mask_account(bank: Option<&str>, account_number: Option<&str>) -> String {
    let tail = account_number
        .map(|value| value.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
        .filter(|value| !value.is_empty())
        .map(|value| {
            let chars: Vec<char> = value.chars().collect();
            let start = chars.len().saturating_sub(4);
            chars[start..].iter().collect::<String>()
        });
    let bank = bank.map(str::trim).filter(|value| !value.is_empty());
    match (bank, tail) {
        (Some(bank), Some(tail)) => format!("{} ••••{}", bank.chars().take(40).collect::<String>(), tail),
        (Some(bank), None) => format!("{} ••••", bank.chars().take(40).collect::<String>()),
        (None, Some(tail)) => format!("••••{}", tail),
        (None, None) => "Masked account".to_string(),
    }
}

fn mask_digits(value: &str) -> Option<String> {
    let digits: String = value.chars().filter(|character| character.is_ascii_digit()).collect();
    let compact: String = value
        .chars()
        .filter(|character| !character.is_whitespace() && !matches!(character, '.' | '-' | '/' | '(' | ')'))
        .collect();
    if digits.len() >= 8 && compact.chars().all(|character| character.is_ascii_digit()) {
        let tail: String = digits.chars().skip(digits.len().saturating_sub(2)).collect();
        return Some(format!("••••{}", tail));
    }
    None
}

pub(crate) fn safe_payer_reference(row: &CreditRow) -> Option<String> {
    let raw = row
        .counterparty
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            row.source_reference
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .or_else(|| {
            row.external_reference
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })?;
    if let Some(masked) = mask_digits(raw) {
        return Some(masked);
    }
    if let Some((local, domain)) = raw.split_once('@') {
        let first = local.chars().next().unwrap_or('*');
        return Some(format!("{}***@{}", first, domain.chars().take(60).collect::<String>()));
    }
    Some(raw.chars().take(80).collect())
}

pub(crate) fn credit_revision(row: &CreditRow) -> String {
    let reference = row
        .source_reference
        .as_deref()
        .or(row.external_reference.as_deref())
        .unwrap_or_default();
    format!(
        "{}:{}:{}:{}",
        row.status.trim().to_ascii_lowercase(),
        row.amount.normalized(),
        row.booked_at.timestamp_millis(),
        reference,
    )
}

pub(crate) fn credit_status(status: &str) -> CreditStatus {
    match status.trim().to_ascii_lowercase().as_str() {
        "posted" | "completed" | "active" => CreditStatus::Posted,
        "reversed" => CreditStatus::Reversed,
        "removed" | "void" | "voided" | "cancelled" | "canceled" => CreditStatus::Removed,
        _ => CreditStatus::Pending,
    }
}

pub(crate) fn account_allowed(row: &CreditRow, branch_id: Uuid) -> bool {
    if row
        .account_branch
        .is_some_and(|account_branch| account_branch != branch_id)
    {
        return false;
    }
    if let Some(status) = row.account_status.as_deref() {
        if matches!(
            status.trim().to_ascii_lowercase().as_str(),
            "disconnected" | "revoked" | "denied" | "disabled" | "failed" | "suspended"
        ) {
            return false;
        }
    }
    true
}

/// Revalidate the same incoming-credit criteria used by the candidate list.
/// Preview/confirm look up a transaction by id and must not trust that it came
/// from that list; otherwise a caller could submit a posted debit directly.
pub(crate) fn incoming_credit_allowed(row: &CreditRow) -> bool {
    row.amount > BigDecimal::from(0)
        && row
            .side
            .as_deref()
            .map(|side| side.trim().eq_ignore_ascii_case("bank"))
            .unwrap_or(true)
        && matches!(
            row.status.trim().to_ascii_lowercase().as_str(),
            "posted" | "completed"
        )
        && !matches!(
            row.kind.trim().to_ascii_lowercase().as_str(),
            "debit"
                | "withdrawal"
                | "out"
                | "outgoing"
                | "transfer_out"
                | "pix_out"
                | "fee"
                | "chargeback"
        )
}

pub(crate) fn credit_from_row(
    row: &CreditRow,
    allocated_minor: i64,
    linked_payment_id: Option<String>,
) -> Credit {
    Credit {
        id: row.id.to_string(),
        branch_id: String::new(),
        account_masked: mask_account(row.account_bank.as_deref(), row.account_number.as_deref()),
        booking_date: row.booked_at.format("%Y-%m-%d").to_string(),
        amount_minor: minor_from_bd(&row.amount),
        currency: row.currency.trim().to_ascii_uppercase(),
        status: credit_status(&row.status),
        allocated_minor,
        linked_payment_id,
        safe_payer_reference: safe_payer_reference(row),
        source_reference: row
            .source_reference
            .clone()
            .or_else(|| row.external_reference.clone()),
        revision: 1,
    }
}

pub(crate) fn invoice_to_core(invoice: &BillingInvoice) -> Invoice {
    Invoice {
        id: invoice.id.to_string(),
        invoice_number: Some(invoice.invoice_number.clone()),
        branch_id: invoice.branch_id.to_string(),
        currency: invoice.currency.trim().to_ascii_uppercase(),
        total_minor: minor_from_bd(&invoice.total),
        paid_minor: minor_from_bd(&invoice.amount_paid),
        due_minor: minor_from_bd(&invoice.amount_due),
        status: invoice.status.clone(),
        reference: None,
        revision: invoice.updated_at.timestamp_millis().max(0) as u64,
    }
}

pub(crate) fn existing_payments(payments: &[crate::api_models::BillingPayment]) -> Vec<ExistingPayment> {
    payments
        .iter()
        .filter(|payment| {
            !matches!(
                payment.status.trim().to_ascii_lowercase().as_str(),
                "failed" | "refunded" | "reversed" | "void" | "voided" | "cancelled" | "canceled"
            ) && payment.refunded_at.is_none()
        })
        .map(|payment| ExistingPayment {
            id: payment.id.to_string(),
            branch_id: payment.branch_id.to_string(),
            currency: payment.currency.trim().to_ascii_uppercase(),
            amount_minor: minor_from_bd(&payment.amount),
            payment_reference: payment.payment_reference.clone(),
        })
        .collect()
}

pub(crate) fn reviewer_from_headers(headers: &HeaderMap) -> String {
    crate::scope::email_from_jwt(headers)
        .or_else(|| crate::scope::email_from_session(headers))
        .map(|email| email.chars().take(160).collect::<String>())
        .unwrap_or_else(|| "local-user".to_string())
}

pub(crate) fn request_fingerprint(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0u8]);
    }
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credit(kind: &str, side: Option<&str>, status: &str, amount: i64) -> CreditRow {
        CreditRow {
            id: Uuid::nil(),
            kind: kind.to_string(),
            side: side.map(str::to_string),
            amount: BigDecimal::from(amount),
            currency: "BRL".to_string(),
            status: status.to_string(),
            external_reference: None,
            source_reference: None,
            counterparty: None,
            booked_at: Utc::now(),
            account_bank: None,
            account_number: None,
            account_branch: None,
            account_status: None,
            connection_id: None,
            import_run_id: None,
        }
    }

    #[test]
    fn direct_credit_review_rejects_non_incoming_transactions() {
        assert!(incoming_credit_allowed(&credit(
            "credit",
            Some("bank"),
            "posted",
            600
        )));
        assert!(incoming_credit_allowed(&credit(
            "credit",
            None,
            "completed",
            600
        )));
        assert!(!incoming_credit_allowed(&credit(
            "debit",
            Some("bank"),
            "posted",
            600
        )));
        assert!(!incoming_credit_allowed(&credit(
            "credit",
            Some("platform"),
            "posted",
            600
        )));
        assert!(!incoming_credit_allowed(&credit(
            "credit",
            Some("bank"),
            "pending",
            600
        )));
        assert!(!incoming_credit_allowed(&credit(
            "credit",
            Some("bank"),
            "posted",
            -600
        )));
    }

    #[test]
    fn imported_source_reference_is_review_evidence_and_revision_input() {
        let mut row = credit("credit", Some("bank"), "posted", 600);
        row.external_reference = Some("legacy-reference".to_string());
        row.source_reference = Some("provider-reference".to_string());

        let mapped = credit_from_row(&row, 0, None);
        assert_eq!(mapped.source_reference.as_deref(), Some("provider-reference"));
        assert_eq!(safe_payer_reference(&row).as_deref(), Some("provider-reference"));

        let first_revision = credit_revision(&row);
        row.source_reference = Some("corrected-provider-reference".to_string());
        assert_ne!(first_revision, credit_revision(&row));
    }
}
