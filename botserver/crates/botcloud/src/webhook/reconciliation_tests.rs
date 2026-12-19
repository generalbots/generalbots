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

fn mapping(
    processor: ProcessorIdentity,
    seller: u8,
    local_sub: u8,
    customer: &str,
    external_sub: Option<&str>,
    email: &str,
) -> SubscriptionMapping {
    SubscriptionMapping {
        processor,
        org_id: id(seller.wrapping_add(100)),
        branch_id: id(seller),
        local_subscription_id: id(local_sub),
        external_customer_id: customer.to_string(),
        external_subscription_id: external_sub.map(str::to_string),
        customer_email: Some(email.to_string()),
    }
}

fn issued(at: chrono::DateTime<Utc>, invoice: &str, amount: i64, currency: &str) -> ProviderInvoiceEvent {
    ProviderInvoiceEvent {
        processor: stripe("live", "seller-a"),
        event_id: format!("evt-{invoice}-issued"),
        occurred_at: at,
        org_id: id(101),
        branch_id: id(1),
        subscription_id: id(11),
        kind: ProviderInvoiceEventKind::InvoiceIssued {
            external_invoice_id: invoice.to_string(),
            amount_due_minor: amount,
            currency: currency.to_string(),
        },
    }
}

fn paid(at: chrono::DateTime<Utc>, invoice: &str, amount: i64, currency: &str) -> ProviderInvoiceEvent {
    ProviderInvoiceEvent {
        processor: stripe("live", "seller-a"),
        event_id: format!("evt-{invoice}-paid"),
        occurred_at: at,
        org_id: id(101),
        branch_id: id(1),
        subscription_id: id(11),
        kind: ProviderInvoiceEventKind::InvoicePaid {
            external_invoice_id: invoice.to_string(),
            external_payment_id: Some(format!("pay-{invoice}")),
            amount_paid_minor: amount,
            currency: currency.to_string(),
        },
    }
}

#[test]
fn same_buyer_email_across_providers_or_accounts_never_cross_matches() {
    let mappings = vec![
        mapping(stripe("live", "seller-a"), 1, 11, "cus_a", Some("sub_a"), "buyer@example.com"),
        mapping(stripe("live", "seller-b"), 2, 22, "cus_b", Some("sub_b"), "buyer@example.com"),
    ];
    let proc_a = stripe("live", "seller-a");
    let proc_b = stripe("live", "seller-b");

    let resolved_a = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &proc_a,
            external_customer_id: Some("cus_a"),
            external_subscription_id: Some("sub_a"),
        },
        &mappings,
    );
    assert_eq!(
        resolved_a,
        MappingResolution::Mapped {
            org_id: id(101),
            branch_id: id(1),
            local_subscription_id: id(11),
        }
    );

    let resolved_b = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &proc_b,
            external_customer_id: Some("cus_b"),
            external_subscription_id: Some("sub_b"),
        },
        &mappings,
    );
    assert_eq!(
        resolved_b,
        MappingResolution::Mapped {
            org_id: id(102),
            branch_id: id(2),
            local_subscription_id: id(22),
        }
    );

    // An event from seller B cannot borrow seller A's customer id even though
    // both rows carry the same buyer email.
    let foreign_customer = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &proc_b,
            external_customer_id: Some("cus_a"),
            external_subscription_id: None,
        },
        &mappings,
    );
    assert_eq!(foreign_customer, MappingResolution::Unmatched);

    let same_id_other_environment = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &stripe("test", "seller-a"),
            external_customer_id: Some("cus_a"),
            external_subscription_id: Some("sub_a"),
        },
        &mappings,
    );
    assert_eq!(same_id_other_environment, MappingResolution::Unmatched);
}

#[test]
fn two_subscriptions_at_one_merchant_require_the_exact_subscription_id() {
    let mappings = vec![
        mapping(stripe("live", "seller-a"), 1, 11, "cus_a", Some("sub_one"), "buyer@example.com"),
        mapping(stripe("live", "seller-a"), 1, 12, "cus_a", Some("sub_two"), "buyer@example.com"),
    ];
    let proc = stripe("live", "seller-a");

    let ambiguous = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &proc,
            external_customer_id: Some("cus_a"),
            external_subscription_id: None,
        },
        &mappings,
    );
    assert_eq!(ambiguous, MappingResolution::Ambiguous);

    let second = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &proc,
            external_customer_id: Some("cus_a"),
            external_subscription_id: Some("sub_two"),
        },
        &mappings,
    );
    assert_eq!(
        second,
        MappingResolution::Mapped {
            org_id: id(101),
            branch_id: id(1),
            local_subscription_id: id(12),
        }
    );
}

#[test]
fn inbox_deduplicates_and_only_applies_after_commit_and_retry() {
    let mut inbox = WebhookInbox::default();
    let key = InboxKey::new(stripe("live", "seller-a"), "evt_1");
    assert_eq!(inbox.receive(key.clone()), InboxReceipt::New);
    assert_eq!(inbox.state(&key), Some(InboxState::Received));
    // A crash before commit leaves Received; retry can resume it.
    assert!(inbox.mark_applied_after_commit(&key));
    assert_eq!(inbox.receive(key.clone()), InboxReceipt::AlreadyApplied);
    assert!(!inbox.mark_applied_after_commit(&key));

    let retry_key = InboxKey::new(stripe("live", "seller-a"), "evt_2");
    assert_eq!(inbox.receive(retry_key.clone()), InboxReceipt::New);
    assert!(inbox.mark_retryable(&retry_key));
    assert_eq!(inbox.receive(retry_key.clone()), InboxReceipt::Retryable);
    assert!(inbox.mark_applied_after_commit(&retry_key));

    let review_key = InboxKey::new(stripe("live", "seller-a"), "evt_3");
    assert_eq!(inbox.receive(review_key.clone()), InboxReceipt::New);
    assert!(inbox.mark_needs_review(&review_key));
    assert_eq!(inbox.receive(review_key.clone()), InboxReceipt::NeedsReview);
    assert!(!inbox.mark_applied_after_commit(&review_key));

    // Same event id in another settlement account is a different inbox row.
    let other_account = InboxKey::new(stripe("live", "seller-b"), "evt_1");
    assert_eq!(inbox.receive(other_account), InboxReceipt::New);
}

#[test]
fn effect_ledger_deduplicates_same_payment_and_scopes_identity_by_processor() {
    let mut ledger = EffectLedger::default();
    let target = EffectTarget::for_invoice(id(101), id(1), id(11), id(50));
    let key_a = EffectKey::new(stripe("live", "seller-a"), EffectKind::Payment, "pay_1");
    assert_eq!(ledger.reserve(key_a.clone(), &target), EffectDecision::Post);
    assert_eq!(
        ledger.reserve(key_a.clone(), &target),
        EffectDecision::AlreadyApplied
    );
    // Same external id pointed at another local invoice is a conflict, not a
    // second posting.
    let other_target = EffectTarget::for_invoice(id(101), id(1), id(11), id(51));
    assert_eq!(ledger.reserve(key_a.clone(), &other_target), EffectDecision::Conflict);

    // Same raw id in another account is a different financial identity.
    let key_b = EffectKey::new(stripe("live", "seller-b"), EffectKind::Payment, "pay_1");
    assert_eq!(ledger.reserve(key_b, &target), EffectDecision::Post);

    // A rolled-back transaction can release its reservation for a retry.
    assert!(ledger.release_uncommitted(key_a.as_ref().expect("payment key")));
    assert_eq!(ledger.reserve(key_a, &target), EffectDecision::Post);
}

#[test]
fn renewal_invoice_is_created_once_for_one_external_invoice() {
    let now = Utc::now();
    let evt = issued(now, "in_renewal_1", 399, "usd");
    let ReconciliationDecision::Apply(plan) = reconcile_invoice_event(None, &evt) else {
        panic!("first renewal should create an invoice");
    };
    let renewal = plan.create_renewal_invoice.expect("renewal request");
    assert_eq!(renewal.external_invoice_id, "in_renewal_1");
    assert_eq!(renewal.local_subscription_id, id(11));
    assert_eq!(renewal.amount_minor, 399);
    assert_eq!(renewal.currency, "USD");
    assert!(plan.record_payment.is_none());

    let mut ledger = EffectLedger::default();
    let key = EffectKey::new(stripe("live", "seller-a"), EffectKind::RenewalInvoice, "in_renewal_1");
    let target = EffectTarget::for_subscription(id(101), id(1), id(11));
    assert_eq!(ledger.reserve(key.clone(), &target), EffectDecision::Post);
    assert_eq!(ledger.reserve(key, &target), EffectDecision::AlreadyApplied);

    let existing = LocalInvoiceState {
        local_invoice_id: id(50),
        org_id: id(101),
        branch_id: id(1),
        subscription_id: id(11),
        status: InvoiceLifecycleStatus::Open,
        currency: "USD".to_string(),
        total_minor: 399,
        amount_paid_minor: 0,
        amount_refunded_minor: 0,
        external_invoice_id: Some("in_renewal_1".to_string()),
        last_provider_event_at: Some(now),
    };
    assert_eq!(
        reconcile_invoice_event(Some(&existing), &evt),
        ReconciliationDecision::AlreadyApplied
    );
}

#[test]
fn paid_replay_is_idempotent_and_paid_event_can_bootstrap_missing_draft() {
    let now = Utc::now();
    let existing = LocalInvoiceState {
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
        last_provider_event_at: Some(now),
    };
    let evt = paid(now + Duration::seconds(1), "pi_renewal", 399, "usd");
    let ReconciliationDecision::Apply(plan) = reconcile_invoice_event(Some(&existing), &evt) else {
        panic!("first paid event posts payment");
    };
    assert_eq!(
        plan.record_payment,
        Some(PaymentPosting {
            amount_minor: 399,
            external_reference: "pay-pi_renewal".to_string(),
        })
    );
    assert!(plan.mark_paid);

    let settled = LocalInvoiceState {
        status: InvoiceLifecycleStatus::Paid,
        amount_paid_minor: 399,
        last_provider_event_at: Some(evt.occurred_at),
        ..existing
    };
    assert_eq!(
        reconcile_invoice_event(Some(&settled), &evt),
        ReconciliationDecision::AlreadyApplied
    );

    // Out-of-order paid before local draft creation still creates exactly one
    // renewal invoice and posts the same single payment.
    let ReconciliationDecision::Apply(plan) = reconcile_invoice_event(None, &evt) else {
        panic!("paid event without draft creates renewal");
    };
    assert_eq!(
        plan.create_renewal_invoice
            .as_ref()
            .map(|r| r.external_invoice_id.as_str()),
        Some("pi_renewal")
    );
    assert!(plan.record_payment.is_some());
    assert!(plan.mark_paid);
}

#[test]
fn subscription_id_with_a_foreign_customer_id_never_matches() {
    let mappings = vec![mapping(
        stripe("live", "seller-a"),
        1,
        11,
        "cus_a",
        Some("sub_a"),
        "buyer@example.com",
    )];
    let proc = stripe("live", "seller-a");
    let resolved = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &proc,
            external_customer_id: Some("cus_b"),
            external_subscription_id: Some("sub_a"),
        },
        &mappings,
    );
    assert_eq!(resolved, MappingResolution::Unmatched);

    // With no customer id at all the verified subscription id is authoritative.
    let resolved = resolve_subscription_mapping(
        &SubscriptionLookup {
            processor: &proc,
            external_customer_id: None,
            external_subscription_id: Some(" sub_a "),
        },
        &mappings,
    );
    assert_eq!(
        resolved,
        MappingResolution::Mapped {
            org_id: id(101),
            branch_id: id(1),
            local_subscription_id: id(11),
        }
    );
}

