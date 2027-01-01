//! Invoice-level retry decisions and pure ledger arithmetic (#4234).

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use super::model::{
    normalize_currency, same_currency, status_is_settled, status_is_void, ReconEvent,
    RetryOutcome, SellerCurrencySummary, SellerLedgerEntry, SellerLedgerKind, TargetInvoiceState,
};

fn marker_info(notes: &str) -> Option<(String, Option<Uuid>)> {
    #[derive(Deserialize)]
    struct Marker {
        external_invoice_id: String,
        #[serde(default)]
        local_subscription_id: Option<Uuid>,
    }
    let raw = notes
        .lines()
        .rev()
        .filter_map(|line| line.trim().strip_prefix("[gb-invoice]"))
        .next()?;
    let parsed: Marker = serde_json::from_str(raw).ok()?;
    let id = parsed.external_invoice_id.trim().to_string();
    if id.is_empty() {
        None
    } else {
        Some((
            id,
            parsed.local_subscription_id.filter(|value| !value.is_nil()),
        ))
    }
}

pub fn invoice_marker_fields(notes: Option<&str>) -> (Option<String>, Option<Uuid>) {
    match notes.and_then(marker_info) {
        Some((external, subscription)) => (Some(external), subscription),
        None => (None, None),
    }
}

pub fn effect_key(event: &ReconEvent, posting_kind: &str) -> String {
    let identity = event.processor_identity();
    let external = match posting_kind {
        "refund" => event
            .external_refund_id
            .as_deref()
            .or(event.external_payment_id.as_deref())
            .or(event.external_invoice_id.as_deref())
            .unwrap_or(event.event_id.as_str()),
        "payment" | "payment_failed" => event
            .external_payment_id
            .as_deref()
            .or(event.external_invoice_id.as_deref())
            .unwrap_or(event.event_id.as_str()),
        _ => event
            .external_invoice_id
            .as_deref()
            .unwrap_or(event.event_id.as_str()),
    };
    format!(
        "{}:{}:{}:{}:{}",
        identity.processor,
        identity.environment,
        identity.settlement_account,
        posting_kind,
        external.trim().to_ascii_lowercase()
    )
}

fn has_effect_identity(event: &ReconEvent, posting_kind: &str) -> bool {
    let present = |value: Option<&str>| {
        value
            .map(str::trim)
            .map(|value| !value.is_empty())
            .unwrap_or(false)
    };
    match posting_kind {
        // A refund ID is required because one payment can have multiple partial refunds.
        "refund" => present(event.external_refund_id.as_deref()),
        "payment" | "payment_failed" => {
            present(event.external_payment_id.as_deref())
                || present(event.external_invoice_id.as_deref())
        }
        "renewal_invoice" | "credit" => present(event.external_invoice_id.as_deref()),
        _ => false,
    }
}

fn check_invoice_scope(
    event: &ReconEvent,
    invoice: &TargetInvoiceState,
) -> Result<(), &'static str> {
    if invoice.org_id != event.org_id || invoice.branch_id != event.branch_id {
        return Err("scope_mismatch");
    }
    if !same_currency(&invoice.currency, &event.currency) {
        return Err("currency_mismatch");
    }
    if let Some(corrected) = event.correction_subscription_id {
        if let Some(bound) = invoice.external_subscription_id {
            if corrected != bound {
                return Err("subscription_mismatch");
            }
        }
    }
    if let Some(bound) = invoice.external_subscription_id {
        if let Some(subscription) = event.subscription_id {
            if bound != subscription {
                return Err("subscription_mismatch");
            }
        }
    }
    if let (Some(marker), Some(provided)) = (
        invoice.external_invoice_id.as_deref(),
        event.external_invoice_id.as_deref(),
    ) {
        if marker.trim() != provided.trim() {
            return Err("external_invoice_mismatch");
        }
    }
    Ok(())
}

/// Decides the single safe retry effect for a corrected event. A stale failure
/// never regresses a settled or refunded invoice; a refund only posts against
/// the remaining paid amount of its exact original invoice.
pub fn decide_retry(event: &ReconEvent, invoice: Option<&TargetInvoiceState>) -> RetryOutcome {
    if !event.processor_identity().is_complete()
        || event.event_id.trim().is_empty()
        || event.org_id.is_nil()
        || event.branch_id.is_nil()
    {
        return RetryOutcome::NeedsReview("invalid_event_identity");
    }
    if event.amount_is_invalid() {
        return RetryOutcome::NeedsReview("invalid_amount");
    }
    // Subscription-only corrections also reach this path for credits and renewals.
    if let (Some(corrected), Some(original)) =
        (event.correction_subscription_id, event.subscription_id)
    {
        if corrected != original {
            return RetryOutcome::NeedsReview("subscription_mismatch");
        }
    }
    let kind = event.event_kind.trim().to_ascii_lowercase();
    let is_refund = matches!(kind.as_str(), "refund" | "charge_refunded" | "refund_created");
    let is_failed = matches!(
        kind.as_str(),
        "payment_failed" | "invoice_payment_failed" | "renewal_failed"
    );
    let is_paid = matches!(
        kind.as_str(),
        "invoice_paid" | "payment_paid" | "payment_succeeded"
    );
    let is_issued = matches!(kind.as_str(), "invoice_issued" | "renewal_issued");
    let is_credit = matches!(kind.as_str(), "credit" | "credit_note");

    if is_issued || is_credit {
        if let Some(invoice) = invoice {
            if let Err(reason) = check_invoice_scope(event, invoice) {
                return RetryOutcome::NeedsReview(reason);
            }
            if status_is_void(&invoice.status) {
                return RetryOutcome::IgnoredStale;
            }
            if status_is_settled(&invoice.status) {
                return RetryOutcome::AlreadyApplied;
            }
        }
        let posting_kind = if is_credit {
            "credit"
        } else {
            "renewal_invoice"
        };
        if !has_effect_identity(event, posting_kind) {
            return RetryOutcome::NeedsReview("missing_effect_identity");
        }
        return RetryOutcome::Applied {
            posting_kind,
            amount_minor: event.amount_minor,
            effect_key: effect_key(event, posting_kind),
        };
    }

    let Some(invoice) = invoice else {
        return RetryOutcome::NeedsReview("missing_target_invoice");
    };
    if let Err(reason) = check_invoice_scope(event, invoice) {
        return RetryOutcome::NeedsReview(reason);
    }

    if is_failed {
        if status_is_void(&invoice.status) || status_is_settled(&invoice.status) {
            return RetryOutcome::IgnoredStale;
        }
        if invoice
            .last_provider_event_at
            .map(|last| event.occurred_at < last)
            .unwrap_or(false)
        {
            return RetryOutcome::IgnoredStale;
        }
        if !has_effect_identity(event, "payment_failed") {
            return RetryOutcome::NeedsReview("missing_effect_identity");
        }
        return RetryOutcome::Applied {
            posting_kind: "payment_failed",
            amount_minor: event.amount_minor,
            effect_key: effect_key(event, "payment_failed"),
        };
    }

    if is_refund {
        if !has_effect_identity(event, "refund") {
            return RetryOutcome::NeedsReview("missing_effect_identity");
        }
        if invoice.net_paid_minor <= 0 || invoice.status.eq_ignore_ascii_case("refunded") {
            return RetryOutcome::AlreadyApplied;
        }
        if status_is_void(&invoice.status) {
            return RetryOutcome::NeedsReview("invoice_void");
        }
        if event.amount_minor > invoice.net_paid_minor {
            return RetryOutcome::NeedsReview("over_refund");
        }
        return RetryOutcome::Applied {
            posting_kind: "refund",
            amount_minor: event.amount_minor,
            effect_key: effect_key(event, "refund"),
        };
    }

    if is_paid {
        if !has_effect_identity(event, "payment") {
            return RetryOutcome::NeedsReview("missing_effect_identity");
        }
        if status_is_void(&invoice.status) {
            return RetryOutcome::IgnoredStale;
        }
        if invoice.net_paid_minor >= event.amount_minor && status_is_settled(&invoice.status) {
            return RetryOutcome::AlreadyApplied;
        }
        if invoice
            .last_provider_event_at
            .map(|last| event.occurred_at < last)
            .unwrap_or(false)
            && status_is_settled(&invoice.status)
        {
            return RetryOutcome::IgnoredStale;
        }
        return RetryOutcome::Applied {
            posting_kind: "payment",
            amount_minor: event.amount_minor,
            effect_key: effect_key(event, "payment"),
        };
    }

    RetryOutcome::NeedsReview("unsupported_event_kind")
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
        currency: normalize_currency(currency),
        opening_minor,
        closing_minor: opening_minor,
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
                summary.invoiced_minor = summary.invoiced_minor.saturating_add(entry.amount_minor);
                summary.invoice_count += 1;
            }
            SellerLedgerKind::Credit => {
                summary.credits_minor = summary.credits_minor.saturating_add(entry.amount_minor);
                summary.credit_count += 1;
            }
            SellerLedgerKind::Payment => {
                summary.payments_minor = summary.payments_minor.saturating_add(entry.amount_minor);
                summary.payment_count += 1;
            }
            SellerLedgerKind::ReturnedPayment => {
                summary.returned_payments_minor = summary
                    .returned_payments_minor
                    .saturating_add(entry.amount_minor);
                summary.refund_count += 1;
            }
        }
    }
    summary.closing_minor = summary.expected_closing_minor();
    summary
}

pub fn opening_balance_minor(
    org_id: Uuid,
    branch_id: Uuid,
    currency: &str,
    before: DateTime<Utc>,
    entries: &[SellerLedgerEntry],
) -> i64 {
    let mut opening: i64 = 0;
    for entry in entries {
        if entry.org_id != org_id
            || entry.branch_id != branch_id
            || !entry.matched
            || entry.occurred_at >= before
            || !same_currency(&entry.currency, currency)
        {
            continue;
        }
        opening = match entry.kind {
            SellerLedgerKind::Invoice => opening.saturating_add(entry.amount_minor),
            SellerLedgerKind::Credit => opening.saturating_sub(entry.amount_minor),
            SellerLedgerKind::Payment => opening.saturating_sub(entry.amount_minor),
            SellerLedgerKind::ReturnedPayment => opening.saturating_add(entry.amount_minor),
        };
    }
    opening
}
