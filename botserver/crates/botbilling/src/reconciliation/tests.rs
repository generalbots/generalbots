//! Offline regression coverage for #4234 reconciliation (#4234).

use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;
use uuid::Uuid;

use super::export::{render_csv, render_ledger_pdf};
use super::ledger::{QueueCounts, ReconciliationReport};
use super::model::{
    ReconEvent, RetryOutcome, SellerCurrencySummary, SellerLedgerEntry, SellerLedgerKind,
    TargetInvoiceState, SIGN_CONVENTION,
};
use super::rules::{
    decide_retry, effect_key, opening_balance_minor, summarize_seller_currency,
};

fn id(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

fn ts(day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, day, 12, 0, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

fn event(
    serial: u8,
    kind: &str,
    subscription: Option<u8>,
    external_invoice: &str,
    amount_minor: i64,
    currency: &str,
) -> ReconEvent {
    ReconEvent {
        id: id(serial),
        org_id: id(101),
        branch_id: id(1),
        processor: "stripe".to_string(),
        environment: "test".to_string(),
        settlement_account: "seller-a".to_string(),
        event_id: format!("evt_{serial}"),
        event_kind: kind.to_string(),
        external_invoice_id: Some(external_invoice.to_string()),
        external_payment_id: Some(format!("pay_{external_invoice}")),
        external_refund_id: None,
        external_subscription_id: subscription.map(|n| format!("sub_{n}")),
        external_customer_id: Some("cus_shared".to_string()),
        subscription_id: subscription.map(id),
        amount_minor,
        currency: currency.to_string(),
        occurred_at: ts(10),
        state: "retryable".to_string(),
        reason_code: None,
        reason: None,
        correction_invoice_id: Some(id(50)),
        correction_subscription_id: subscription.map(id),
        corrected_by: Some("reviewer@example.com".to_string()),
        corrected_at: Some(ts(11)),
        correction_reason: Some("Verified provider mapping".to_string()),
        test_mode: true,
        created_at: ts(10),
        updated_at: ts(11),
    }
}

fn invoice(
    status: &str,
    subscription: u8,
    net_paid_minor: i64,
    currency: &str,
) -> TargetInvoiceState {
    TargetInvoiceState {
        id: id(50),
        org_id: id(101),
        branch_id: id(1),
        status: status.to_string(),
        currency: currency.to_string(),
        total_minor: 1000,
        net_paid_minor,
        external_invoice_id: Some("in_renewal".to_string()),
        external_subscription_id: Some(id(subscription)),
        last_provider_event_at: None,
    }
}

fn ledger_entry(
    branch: u8,
    currency: &str,
    kind: SellerLedgerKind,
    amount_minor: i64,
    matched: bool,
) -> SellerLedgerEntry {
    SellerLedgerEntry {
        org_id: id(100u8.wrapping_add(branch)),
        branch_id: id(branch),
        currency: currency.to_string(),
        kind,
        amount_minor,
        matched,
        occurred_at: ts(10),
        reference: format!("ref-{branch}-{currency}"),
    }
}

#[test]
fn failed_renewal_is_isolated_to_exact_subscription_and_stale_failure_is_ignored() {
    let mut foreign = event(1, "payment_failed", Some(12), "in_renewal", 399, "USD");
    foreign.correction_invoice_id = Some(id(50));
    let invoice_sub_11 = invoice("open", 11, 0, "USD");
    assert_eq!(
        decide_retry(&foreign, Some(&invoice_sub_11)),
        RetryOutcome::NeedsReview("subscription_mismatch")
    );

    let mut own = event(2, "payment_failed", Some(11), "in_renewal", 399, "USD");
    own.external_payment_id = Some("attempt_1".to_string());
    let open = invoice("open", 11, 0, "USD");
    let applied = decide_retry(&own, Some(&open));
    assert!(matches!(
        applied,
        RetryOutcome::Applied {
            posting_kind: "payment_failed",
            amount_minor: 399,
            ..
        }
    ));

    let settled = invoice("paid", 11, 1000, "USD");
    assert_eq!(decide_retry(&own, Some(&settled)), RetryOutcome::IgnoredStale);

    let refunded = invoice("refunded", 11, 0, "USD");
    assert_eq!(decide_retry(&own, Some(&refunded)), RetryOutcome::IgnoredStale);
}

#[test]
fn refunds_apply_to_original_invoice_and_never_over_refund_or_cross_currency() {
    let mut refund = event(3, "refund", Some(11), "in_renewal", 400, "usd");
    refund.external_refund_id = Some("re_1".to_string());
    let paid = invoice("paid", 11, 1000, "USD");
    let applied = decide_retry(&refund, Some(&paid));
    assert!(matches!(
        applied,
        RetryOutcome::Applied {
            posting_kind: "refund",
            amount_minor: 400,
            ..
        }
    ));

    let over = {
        let mut refund = refund.clone();
        refund.amount_minor = 1200;
        refund.external_refund_id = Some("re_over".to_string());
        refund
    };
    assert_eq!(
        decide_retry(&over, Some(&paid)),
        RetryOutcome::NeedsReview("over_refund")
    );

    let other_currency = refund.clone();
    let eur_invoice = invoice("paid", 11, 1000, "EUR");
    assert_eq!(
        decide_retry(&other_currency, Some(&eur_invoice)),
        RetryOutcome::NeedsReview("currency_mismatch")
    );

    let already_refunded = invoice("refunded", 11, 0, "USD");
    assert_eq!(
        decide_retry(&refund, Some(&already_refunded)),
        RetryOutcome::AlreadyApplied
    );

    let other_subscription = invoice("paid", 12, 1000, "USD");
    assert_eq!(
        decide_retry(&refund, Some(&other_subscription)),
        RetryOutcome::NeedsReview("subscription_mismatch")
    );
}

#[test]
fn effect_keys_dedupe_same_document_across_notifications_and_isolation() {
    let first = event(4, "invoice_paid", Some(11), "in_renewal", 1000, "USD");
    let mut replay = event(5, "invoice_paid", Some(11), "in_renewal", 1000, "USD");
    replay.event_id = "evt_other_delivery".to_string();
    replay.external_payment_id = first.external_payment_id.clone();
    assert_eq!(
        effect_key(&first, "payment"),
        effect_key(&replay, "payment")
    );

    let mut seller_b = replay.clone();
    seller_b.settlement_account = "seller-b".to_string();
    assert_ne!(
        effect_key(&first, "payment"),
        effect_key(&seller_b, "payment")
    );

    let mut other_currency_env = replay.clone();
    other_currency_env.environment = "live".to_string();
    assert_ne!(
        effect_key(&first, "payment"),
        effect_key(&other_currency_env, "payment")
    );

    let mut refund = event(6, "refund", Some(11), "in_renewal", 400, "USD");
    refund.external_refund_id = Some("re_1".to_string());
    let mut refund_replay = refund.clone();
    refund_replay.event_id = "evt_refund_replay".to_string();
    assert_eq!(
        effect_key(&refund, "refund"),
        effect_key(&refund_replay, "refund")
    );
}

#[test]
fn financial_retries_without_stable_external_effect_identity_need_review() {
    let mut paid = event(31, "invoice_paid", Some(11), "in_renewal", 1000, "USD");
    paid.external_payment_id = None;
    paid.external_invoice_id = None;
    let open = invoice("open", 11, 0, "USD");
    assert_eq!(
        decide_retry(&paid, Some(&open)),
        RetryOutcome::NeedsReview("missing_effect_identity")
    );

    let mut failed = event(34, "payment_failed", Some(11), "in_renewal", 1000, "USD");
    failed.external_payment_id = None;
    failed.external_invoice_id = None;
    assert_eq!(
        decide_retry(&failed, Some(&open)),
        RetryOutcome::NeedsReview("missing_effect_identity")
    );

    let mut refund = event(32, "refund", Some(11), "in_renewal", 250, "USD");
    refund.external_payment_id = None;
    refund.external_invoice_id = None;
    refund.external_refund_id = None;
    let paid_invoice = invoice("paid", 11, 1000, "USD");
    assert_eq!(
        decide_retry(&refund, Some(&paid_invoice)),
        RetryOutcome::NeedsReview("missing_effect_identity")
    );

    let mut renewal = event(33, "renewal_issued", Some(11), "", 0, "USD");
    renewal.external_invoice_id = None;
    assert_eq!(
        decide_retry(&renewal, None),
        RetryOutcome::NeedsReview("missing_effect_identity")
    );

    let mut credit = event(35, "credit", Some(11), "", 100, "USD");
    credit.external_invoice_id = None;
    assert_eq!(
        decide_retry(&credit, Some(&open)),
        RetryOutcome::NeedsReview("missing_effect_identity")
    );
}

#[test]
fn seller_currency_summary_is_balanced_and_never_bleeds_across_sellers_or_currencies() {
    let entries = vec![
        ledger_entry(1, "USD", SellerLedgerKind::Invoice, 2000, true),
        ledger_entry(1, "USD", SellerLedgerKind::Credit, 100, true),
        ledger_entry(1, "USD", SellerLedgerKind::Payment, 1500, true),
        ledger_entry(1, "USD", SellerLedgerKind::ReturnedPayment, 200, true),
        ledger_entry(1, "USD", SellerLedgerKind::Payment, 999, false),
        // Another merchant sharing the same buyer email and currency.
        ledger_entry(2, "USD", SellerLedgerKind::Invoice, 5000, true),
        // Same merchant, separate currency.
        ledger_entry(1, "EUR", SellerLedgerKind::Invoice, 800, true),
    ];
    let usd = summarize_seller_currency(id(101), id(1), "usd", 1000, None, None, &entries);
    assert_eq!(usd.currency, "USD");
    assert_eq!(usd.invoiced_minor, 2000);
    assert_eq!(usd.credits_minor, 100);
    assert_eq!(usd.payments_minor, 1500);
    assert_eq!(usd.returned_payments_minor, 200);
    assert_eq!(usd.unmatched_event_count, 1);
    assert_eq!(usd.closing_minor, 1600);
    assert!(usd.balanced());
    assert_eq!(usd.expected_closing_minor(), 1000 + 2000 - 100 - 1500 + 200);

    let eur = summarize_seller_currency(id(101), id(1), "EUR", 0, None, None, &entries);
    assert_eq!(eur.invoiced_minor, 800);
    assert_eq!(eur.closing_minor, 800);
    assert!(eur.balanced());

    let seller_b = summarize_seller_currency(id(102), id(2), "USD", 0, None, None, &entries);
    assert_eq!(seller_b.invoiced_minor, 5000);
    assert_eq!(seller_b.closing_minor, 5000);
    assert!(seller_b.balanced());

    let opening = opening_balance_minor(id(101), id(1), "USD", ts(10), &entries);
    assert_eq!(opening, 0);
    let after = opening_balance_minor(id(101), id(1), "USD", ts(11), &entries);
    // The opening balance is synthetic, not a row in this ledger.
    assert_eq!(after, 2000 - 100 - 1500 + 200);
    assert_eq!(usd.closing_minor, 1000 + after);
    let later = summarize_seller_currency(
        id(101),
        id(1),
        "USD",
        after,
        Some(ts(11)),
        None,
        &entries,
    );
    assert_eq!(later.invoiced_minor, 0);
    assert_eq!(later.closing_minor, after);
    assert_eq!(later.unmatched_event_count, 0);
    assert!(later.balanced());
}

#[test]
fn closing_ledger_csv_and_pdf_share_the_balanced_totals() {
    let entries = vec![
        ledger_entry(1, "USD", SellerLedgerKind::Invoice, 2500, true),
        ledger_entry(1, "USD", SellerLedgerKind::Credit, 250, true),
        ledger_entry(1, "USD", SellerLedgerKind::Payment, 2000, true),
        ledger_entry(1, "USD", SellerLedgerKind::ReturnedPayment, 500, true),
    ];
    let summary: SellerCurrencySummary =
        summarize_seller_currency(id(101), id(1), "USD", 1000, None, None, &entries);
    assert!(summary.balanced());
    let report = ReconciliationReport {
        org_id: id(101),
        branch_id: id(1),
        from: None,
        to: None,
        currency_filter: Some("USD".to_string()),
        currencies: vec![summary.clone()],
        entries: entries.clone(),
        queue_counts: QueueCounts::default(),
        generated_at: ts(10),
    };
    let csv = render_csv(&report);
    assert!(csv.contains("summary,"));
    assert!(csv.contains(",10.00,25.00,2.50,20.00,5.00,17.50,true,"));
    assert!(csv.contains(SIGN_CONVENTION));
    let pdf = render_ledger_pdf(&report);
    let pdf_text = String::from_utf8_lossy(&pdf);
    assert!(pdf_text.starts_with("%PDF-1.4"));
    assert!(pdf_text.contains("Currency: USD"));
    assert!(pdf_text.contains("Closing: 17.50"));
    assert!(pdf_text.contains("Balanced: yes"));
    assert!(pdf_text.contains(SIGN_CONVENTION));
    assert!(pdf_text.ends_with("%%EOF\n"));

    let mut multi = report;
    multi.currency_filter = None;
    multi.currencies = ["AUD", "BRL", "CAD", "EUR", "GBP", "USD"]
        .into_iter()
        .map(|code| SellerCurrencySummary {
            currency: code.into(),
            ..summary.clone()
        })
        .collect();
    let bytes = render_ledger_pdf(&multi);
    let pages = String::from_utf8_lossy(&bytes);
    assert_eq!(pages.matches("/Type /Page ").count(), 2);
    assert_eq!(pages.matches("Seller branch:").count(), 2);
    assert_eq!(pages.matches("Closing: 17.50").count(), 6);
    for currency in &multi.currencies {
        let label = format!("Currency: {}", currency.currency);
        assert_eq!(pages.matches(&label).count(), 1);
    }
    assert_eq!(
        summary.closing_minor,
        1000 + 2500 - 250 - 2000 + 500
    );
}

#[test]
fn retry_requires_exact_invoice_and_subscription_identity() {
    let open = invoice("open", 11, 0, "USD");
    let payment = event(12, "invoice_paid", Some(11), "in_Renewal", 1000, "USD");
    assert_eq!(
        decide_retry(&payment, Some(&open)),
        RetryOutcome::NeedsReview("external_invoice_mismatch")
    );
    for kind in ["credit", "renewal_issued"] {
        let mut correction = event(13, kind, Some(11), "in_new", 100, "USD");
        correction.correction_invoice_id = None;
        correction.correction_subscription_id = Some(id(12));
        assert_eq!(
            decide_retry(&correction, None),
            RetryOutcome::NeedsReview("subscription_mismatch")
        );
    }
}

#[test]
fn issued_and_credit_events_need_review_only_when_scope_or_currency_is_wrong() {
    let mut issued = event(7, "invoice_issued", Some(11), "in_new", 0, "USD");
    issued.correction_invoice_id = None;
    let result = decide_retry(&issued, None);
    assert!(matches!(
        result,
        RetryOutcome::Applied {
            posting_kind: "renewal_invoice",
            amount_minor: 0,
            ..
        }
    ));

    let mut credit = event(8, "credit", Some(11), "in_new", 100, "USD");
    credit.correction_invoice_id = Some(id(50));
    let wrong_currency = invoice("open", 11, 0, "EUR");
    assert_eq!(
        decide_retry(&credit, Some(&wrong_currency)),
        RetryOutcome::NeedsReview("currency_mismatch")
    );
    let open = invoice("open", 11, 0, "USD");
    assert_eq!(
        decide_retry(&credit, Some(&open)),
        RetryOutcome::NeedsReview("external_invoice_mismatch")
    );
    credit.external_invoice_id = open.external_invoice_id.clone();
    assert!(matches!(
        decide_retry(&credit, Some(&open)),
        RetryOutcome::Applied {
            posting_kind: "credit",
            amount_minor: 100,
            ..
        }
    ));
}

#[test]
fn unsupported_event_kind_never_posts_silently() {
    let legacy = event(9, "subscription_updated", Some(11), "in_renewal", 1000, "USD");
    let open = invoice("open", 11, 0, "USD");
    assert_eq!(
        decide_retry(&legacy, Some(&open)),
        RetryOutcome::NeedsReview("unsupported_event_kind")
    );
}

#[test]
fn report_json_is_honest_when_empty_and_exposes_balanced_currency_totals() {
    let empty = ReconciliationReport {
        org_id: id(101),
        branch_id: id(1),
        from: None,
        to: None,
        currency_filter: None,
        currencies: Vec::new(),
        entries: Vec::new(),
        queue_counts: QueueCounts::default(),
        generated_at: ts(10),
    };
    let payload = super::presenters::report_json(&empty, false);
    assert_eq!(payload.get("state").and_then(Value::as_str), Some("empty"));
    assert_eq!(payload.get("empty").and_then(Value::as_bool), Some(true));
    assert_eq!(payload.get("read_only").and_then(Value::as_bool), Some(true));
    assert_eq!(
        payload
            .get("currencies")
            .and_then(Value::as_array)
            .map(|items| items.len()),
        Some(0)
    );

    let entries = vec![
        ledger_entry(1, "USD", SellerLedgerKind::Invoice, 1000, true),
        ledger_entry(1, "USD", SellerLedgerKind::Payment, 400, true),
    ];
    let summary = summarize_seller_currency(id(101), id(1), "USD", 0, None, None, &entries);
    let report = ReconciliationReport {
        org_id: id(101),
        branch_id: id(1),
        from: None,
        to: None,
        currency_filter: Some("USD".to_string()),
        currencies: vec![summary],
        entries,
        queue_counts: QueueCounts::default(),
        generated_at: ts(10),
    };
    let payload = super::presenters::report_json(&report, true);
    assert_eq!(payload.get("state").and_then(Value::as_str), Some("ready"));
    let currencies = payload
        .get("currencies")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(currencies.len(), 1);
    assert_eq!(
        currencies[0].get("closing_minor").and_then(Value::as_i64),
        Some(600)
    );
    assert_eq!(
        currencies[0].get("balanced").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        payload
            .get("entries")
            .and_then(Value::as_array)
            .map(|items| items.len()),
        Some(2)
    );
}

#[test]
fn runtime_schema_setup_is_serialized_for_concurrent_summary_and_queue_loads() {
    let source = include_str!("records.rs");
    assert!(source.contains("conn.transaction(|conn|"));
    assert!(source.contains("pg_advisory_xact_lock(hashtext($1))"));
    assert!(source.contains("botbilling.reconciliation.schema"));
}
