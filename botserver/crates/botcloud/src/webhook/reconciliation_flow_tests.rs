//! Offline regression tests for #4234 seller/subscription-scoped reconciliation.

use super::reconciliation::*;
use chrono::{Duration, Utc};
use uuid::Uuid;

fn id(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

fn stripe(environment: &str, account: &str) -> ProcessorIdentity {
    ProcessorIdentity::new("stripe", environment, account)
}

fn paid_state(
    invoice_id: Uuid,
    status: InvoiceLifecycleStatus,
    total: i64,
    amount_paid: i64,
    amount_refunded: i64,
) -> LocalInvoiceState {
    LocalInvoiceState {
        local_invoice_id: invoice_id,
        org_id: id(101),
        branch_id: id(1),
        subscription_id: id(11),
        status,
        currency: "USD".to_string(),
        total_minor: total,
        amount_paid_minor: amount_paid,
        amount_refunded_minor: amount_refunded,
        external_invoice_id: Some("pi_renewal".to_string()),
        last_provider_event_at: None,
    }
}

#[test]
fn failed_payment_is_scoped_and_never_regresses_a_settled_invoice() {
    let t0 = Utc::now();
    let other_subscription_event = ProviderInvoiceEvent {
        processor: stripe("live", "seller-a"),
        event_id: "evt_fail_other".to_string(),
        occurred_at: t0,
        org_id: id(101),
        branch_id: id(1),
        subscription_id: id(12),
        kind: ProviderInvoiceEventKind::PaymentFailed {
            external_invoice_id: "pi_renewal".to_string(),
            amount_due_minor: 399,
            currency: "USD".to_string(),
            attempt_id: Some("attempt_b".to_string()),
        },
    };

    // The local invoice belongs to subscription 11, so an event for 12 cannot
    // touch it.
    let open = LocalInvoiceState {
        local_invoice_id: id(50),
        org_id: id(101),
        branch_id: id(1),
        subscription_id: id(11),
        status: InvoiceLifecycleStatus::Open,
        currency: "USD".to_string(),
        total_minor: 399,
        amount_paid_minor: 0,
        amount_refunded_minor: 0,
        external_invoice_id: Some("pi_renewal".to_string()),
        last_provider_event_at: None,
    };
    assert_eq!(
        reconcile_invoice_event(Some(&open), &other_subscription_event),
        ReconciliationDecision::NeedsReview
    );

    let own_failure = ProviderInvoiceEvent {
        subscription_id: id(11),
        event_id: "evt_fail_own".to_string(),
        ..other_subscription_event.clone()
    };
    let ReconciliationDecision::Apply(plan) = reconcile_invoice_event(Some(&open), &own_failure)
    else {
        panic!("failure marks its own invoice and subscription");
    };
    assert!(plan.mark_past_due);
    assert!(plan.mark_subscription_past_due);
    assert_eq!(
        plan.record_failed_attempt,
        Some(PaymentPosting {
            amount_minor: 399,
            external_reference: "attempt_b".to_string(),
        })
    );

    let settled = LocalInvoiceState {
        status: InvoiceLifecycleStatus::Paid,
        amount_paid_minor: 399,
        last_provider_event_at: Some(t0 + Duration::minutes(1)),
        ..open
    };
    let stale_failure = ProviderInvoiceEvent {
        occurred_at: t0,
        ..own_failure
    };
    assert_eq!(
        reconcile_invoice_event(Some(&settled), &stale_failure),
        ReconciliationDecision::IgnoreStale
    );
}

#[test]
fn refunds_apply_to_original_invoice_without_rewriting_totals() {
    let t0 = Utc::now();
    let invoice = paid_state(
        id(50),
        InvoiceLifecycleStatus::Paid,
        1000,
        1000,
        0,
    );
    let partial_event = ProviderInvoiceEvent {
        processor: stripe("live", "seller-a"),
        event_id: "evt_refund_1".to_string(),
        occurred_at: t0,
        org_id: id(101),
        branch_id: id(1),
        subscription_id: id(11),
        kind: ProviderInvoiceEventKind::Refund {
            external_invoice_id: "pi_renewal".to_string(),
            external_refund_id: "re_1".to_string(),
            amount_minor: 400,
            currency: "usd".to_string(),
        },
    };
    let ReconciliationDecision::Apply(plan) = reconcile_invoice_event(Some(&invoice), &partial_event)
    else {
        panic!("partial refund accepted");
    };
    assert_eq!(plan.mark_refunded, Some(false));
    assert_eq!(
        plan.record_refund,
        Some(RefundPosting {
            amount_minor: 400,
            external_reference: "re_1".to_string(),
        })
    );
    // Total, currency and issuer fields are untouched by a refund.
    assert_eq!(invoice.total_minor, 1000);
    assert_eq!(invoice.currency, "USD");

    let partially_refunded = LocalInvoiceState {
        status: InvoiceLifecycleStatus::PartiallyRefunded,
        amount_refunded_minor: 400,
        ..invoice.clone()
    };
    let full_event = ProviderInvoiceEvent {
        event_id: "evt_refund_2".to_string(),
        kind: ProviderInvoiceEventKind::Refund {
            external_invoice_id: "pi_renewal".to_string(),
            external_refund_id: "re_2".to_string(),
            amount_minor: 600,
            currency: "USD".to_string(),
        },
        ..partial_event.clone()
    };
    let ReconciliationDecision::Apply(plan) =
        reconcile_invoice_event(Some(&partially_refunded), &full_event)
    else {
        panic!("remaining refund completes total");
    };
    assert_eq!(plan.mark_refunded, Some(true));

    let over_refund = ProviderInvoiceEvent {
        event_id: "evt_refund_over".to_string(),
        kind: ProviderInvoiceEventKind::Refund {
            external_invoice_id: "pi_renewal".to_string(),
            external_refund_id: "re_over".to_string(),
            amount_minor: 700,
            currency: "USD".to_string(),
        },
        ..partial_event
    };
    assert_eq!(
        reconcile_invoice_event(Some(&partially_refunded), &over_refund),
        ReconciliationDecision::NeedsReview
    );

    // A failure after a partial refund is stale and cannot regress status.
    let late_failure = ProviderInvoiceEvent {
        event_id: "evt_fail_late".to_string(),
        occurred_at: t0 + Duration::minutes(2),
        kind: ProviderInvoiceEventKind::PaymentFailed {
            external_invoice_id: "pi_renewal".to_string(),
            amount_due_minor: 1000,
            currency: "USD".to_string(),
            attempt_id: None,
        },
        ..over_refund
    };
    assert_eq!(
        reconcile_invoice_event(Some(&partially_refunded), &late_failure),
        ReconciliationDecision::IgnoreStale
    );

    // Replaying the refund after the invoice is fully refunded is idempotent.
    let fully_refunded = LocalInvoiceState {
        status: InvoiceLifecycleStatus::Refunded,
        amount_paid_minor: 1000,
        amount_refunded_minor: 1000,
        ..invoice
    };
    assert_eq!(
        reconcile_invoice_event(Some(&fully_refunded), &full_event),
        ReconciliationDecision::AlreadyApplied
    );
}

#[test]
fn seller_currency_summary_reconciles_by_sign_convention_without_cross_seller_bleed() {
    let t0 = Utc::now();
    let entries = vec![
        SellerLedgerEntry {
            org_id: id(101),
            branch_id: id(1),
            currency: "USD".to_string(),
            kind: SellerLedgerKind::Invoice,
            amount_minor: 2000,
            matched: true,
            occurred_at: t0,
        },
        SellerLedgerEntry {
            org_id: id(101),
            branch_id: id(1),
            currency: "USD".to_string(),
            kind: SellerLedgerKind::Credit,
            amount_minor: 100,
            matched: true,
            occurred_at: t0,
        },
        SellerLedgerEntry {
            org_id: id(101),
            branch_id: id(1),
            currency: "USD".to_string(),
            kind: SellerLedgerKind::Payment,
            amount_minor: 1500,
            matched: true,
            occurred_at: t0,
        },
        SellerLedgerEntry {
            org_id: id(101),
            branch_id: id(1),
            currency: "USD".to_string(),
            kind: SellerLedgerKind::ReturnedPayment,
            amount_minor: 200,
            matched: true,
            occurred_at: t0,
        },
        SellerLedgerEntry {
            org_id: id(101),
            branch_id: id(1),
            currency: "USD".to_string(),
            kind: SellerLedgerKind::Payment,
            amount_minor: 999,
            matched: false,
            occurred_at: t0,
        },
        // Another seller, same external buyer email and same currency, must
        // never enter seller 1's totals.
        SellerLedgerEntry {
            org_id: id(102),
            branch_id: id(2),
            currency: "USD".to_string(),
            kind: SellerLedgerKind::Invoice,
            amount_minor: 5000,
            matched: true,
            occurred_at: t0,
        },
        // Same seller in EUR is reported separately.
        SellerLedgerEntry {
            org_id: id(101),
            branch_id: id(1),
            currency: "EUR".to_string(),
            kind: SellerLedgerKind::Invoice,
            amount_minor: 800,
            matched: true,
            occurred_at: t0,
        },
    ];

    let usd = summarize_seller_currency(id(101), id(1), "usd", 1000, None, None, &entries);
    assert_eq!(usd.currency, "USD");
    assert_eq!(usd.invoiced_minor, 2000);
    assert_eq!(usd.credits_minor, 100);
    assert_eq!(usd.payments_minor, 1500);
    assert_eq!(usd.returned_payments_minor, 200);
    assert_eq!(usd.unmatched_event_count, 1);
    assert_eq!(usd.invoice_count, 1);
    assert_eq!(usd.credit_count, 1);
    assert_eq!(usd.payment_count, 1);
    assert_eq!(usd.refund_count, 1);
    // 1000 + 2000 - 100 - 1500 + 200 = 1600
    assert_eq!(usd.closing_minor, 1600);

    let eur = summarize_seller_currency(id(101), id(1), "EUR", 0, None, None, &entries);
    assert_eq!(eur.invoiced_minor, 800);
    assert_eq!(eur.closing_minor, 800);

    let seller_b = summarize_seller_currency(id(102), id(2), "USD", 0, None, None, &entries);
    assert_eq!(seller_b.invoiced_minor, 5000);
    assert_eq!(seller_b.closing_minor, 5000);

    // Period boundaries are half-open: [from, to).
    let later = summarize_seller_currency(
        id(101),
        id(1),
        "USD",
        1000,
        Some(t0 + Duration::seconds(1)),
        None,
        &entries,
    );
    assert_eq!(later.invoiced_minor, 0);
    assert_eq!(later.closing_minor, 1000);
    // Unmatched entries outside the period are not counted either.
    assert_eq!(usd.unmatched_event_count, 1);
    assert_eq!(later.unmatched_event_count, 0);
}
