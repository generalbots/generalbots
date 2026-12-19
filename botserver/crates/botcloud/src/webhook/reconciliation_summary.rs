//! Seller/currency reconciliation totals (#4234).

use super::reconciliation::same_currency;
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

/// Seller/currency totals using the documented customer-balance convention:
/// `closing = opening + invoices - credits - payments + returned payments`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

pub fn summarize_seller_currency(
    org_id: Uuid,
    branch_id: Uuid,
    currency: &str,
    opening_minor: i64,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    entries: &[SellerLedgerEntry],
) -> SellerCurrencySummary {
    let mut summary = SellerCurrencySummary {
        org_id,
        branch_id,
        currency: currency.to_ascii_uppercase(),
        opening_minor,
        ..SellerCurrencySummary::default()
    };

    for entry in entries {
        if entry.org_id != org_id || entry.branch_id != branch_id {
            continue;
        }
        if from.map(|start| entry.occurred_at < start).unwrap_or(false)
            || to.map(|end| entry.occurred_at >= end).unwrap_or(false)
        {
            continue;
        }
        if !entry.matched {
            if entry.currency.trim().is_empty() || same_currency(&entry.currency, currency) {
                summary.unmatched_event_count += 1;
            }
            continue;
        }
        if !same_currency(&entry.currency, currency) {
            continue;
        }
        match entry.kind {
            SellerLedgerKind::Invoice => {
                summary.invoiced_minor += entry.amount_minor;
                summary.invoice_count += 1;
            }
            SellerLedgerKind::Credit => {
                summary.credits_minor += entry.amount_minor;
                summary.credit_count += 1;
            }
            SellerLedgerKind::Payment => {
                summary.payments_minor += entry.amount_minor;
                summary.payment_count += 1;
            }
            SellerLedgerKind::ReturnedPayment => {
                summary.returned_payments_minor += entry.amount_minor;
                summary.refund_count += 1;
            }
        }
    }

    summary.closing_minor = opening_minor + summary.invoiced_minor - summary.credits_minor
        - summary.payments_minor
        + summary.returned_payments_minor;
    summary
}
