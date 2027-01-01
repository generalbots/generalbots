use super::*;
use crate::plans::{canonical_plan_id, display_label_for_plan, PlanManager};
use crate::{default_product_config, BillingPeriod};
use chrono::{Duration, Utc};
use uuid::Uuid;

fn snapshot(plan: &str, now: chrono::DateTime<Utc>) -> SubscriptionSnapshot {
    SubscriptionSnapshot {
        subscription_id: Uuid::from_bytes([11; 16]),
        org_id: Uuid::from_bytes([10; 16]),
        branch_id: Uuid::from_bytes([1; 16]),
        plan_id: plan.to_string(),
        status: "active".to_string(),
        revision: now,
        amount_minor: 0,
        currency: "USD".to_string(),
        term: BillingPeriod::Monthly,
        trial_end: None,
        previous_trial_end: None,
    }
}

fn quote(now: chrono::DateTime<Utc>) -> ServerPriceQuote {
    ServerPriceQuote {
        quote_id: Uuid::from_bytes([77; 16]),
        quote_revision: 1,
        customer_account_branch_id: Uuid::from_bytes([1; 16]),
        seller_branch_id: Uuid::from_bytes([2; 16]),
        offer_id: Uuid::from_bytes([33; 16]),
        offer_revision: 4,
        offer_code: "standard-provider-a".to_string(),
        technical_plan_id: "shared".to_string(),
        sku: "shared".to_string(),
        display_name: "Standard".to_string(),
        term: BillingPeriod::Monthly,
        currency: "USD".to_string(),
        unit_amount_minor: 399,
        recurring_amount_minor: 429,
        amount_due_today_minor: 0,
        total_minor: 429,
        trial_days: Some(14),
        expires_at: now + Duration::minutes(15),
        issued_at: now,
        terms_version: "2026-12".to_string(),
        status: "review".to_string(),
    }
}

fn request(now: chrono::DateTime<Utc>) -> StandardUpgradeRequest {
    StandardUpgradeRequest {
        account_branch_id: Uuid::from_bytes([1; 16]),
        subscription_id: Uuid::from_bytes([11; 16]),
        expected_revision: now,
        requested_plan_id: "standard".to_string(),
        term: BillingPeriod::Monthly,
        currency: "usd".to_string(),
        quote_id: Some(Uuid::from_bytes([77; 16])),
        idempotency_key: "upgrade-key-1".to_string(),
        now,
    }
}

fn voucher(now: chrono::DateTime<Utc>, days: u32) -> UpgradeEvidence {
    UpgradeEvidence {
        settlement: None,
        trial_voucher: Some(TrialVoucherEvidence {
            reference: "TRIAL-14".to_string(),
            voucher_id: Some(Uuid::from_bytes([9; 16])),
            trial_days: days,
            redeemed_at: now - Duration::seconds(5),
        }),
    }
}

fn settlement(now: chrono::DateTime<Utc>, amount: u64, currency: &str) -> UpgradeEvidence {
    UpgradeEvidence {
        settlement: Some(SettlementEvidence::Confirmed {
            reference: "cs_settled".to_string(),
            amount_minor: amount,
            currency: currency.to_string(),
            recorded_at: now - Duration::seconds(5),
        }),
        trial_voucher: None,
    }
}

fn declined(now: chrono::DateTime<Utc>) -> UpgradeEvidence {
    UpgradeEvidence {
        settlement: Some(SettlementEvidence::Declined {
            reference: "cs_declined".to_string(),
            reason: Some("card_declined".to_string()),
            recorded_at: now - Duration::seconds(5),
        }),
        trial_voucher: None,
    }
}

#[test]
fn standard_is_the_public_alias_of_the_persisted_shared_tier() {
    assert_eq!(canonical_plan_id("standard"), Some("shared"));
    assert_eq!(canonical_plan_id(" Standard "), Some("shared"));
    assert_eq!(canonical_plan_id("shared"), Some("shared"));
    assert_eq!(display_label_for_plan("shared"), Some("Standard"));

    let config = default_product_config();
    let shared = config.plans.get("shared").expect("shared plan exists");
    assert_eq!(shared.name, "Standard");
    assert!(!config.plans.contains_key("standard"));
    assert_eq!(config.plans.len(), 3);

    let manager = PlanManager::new(config.plans);
    assert_eq!(
        manager.get_plan("standard").map(|plan| plan.name.as_str()),
        Some("Standard")
    );
    assert!(manager.can_upgrade("free", "standard"));
    assert!(!manager.can_upgrade("standard", "free"));
    let comparison = manager
        .compare_plans("free", "standard")
        .expect("free -> standard comparison");
    assert_eq!(comparison.from_plan, "free");
    assert_eq!(comparison.to_plan, "shared");
    assert_cast_plan_id_alias(&manager);
}

fn assert_cast_plan_id_alias(manager: &PlanManager) {
    assert!(manager.get_limit("standard", crate::UsageMetric::Bots).is_some());
    assert!(manager.calculate_proration("free", "standard", 15, 30).is_some());
}

#[test]
fn durable_published_quote_price_drives_trial_and_preserves_identity() {
    let now = Utc::now();
    let before = snapshot("free", now);
    let q = quote(now);
    let req = request(now);

    let decision = plan_standard_upgrade(&before, &req, &q, &voucher(now, 14));
    let StandardUpgradeDecision::Apply(mutation) = decision.clone() else {
        panic!("expected an in-place mutation, got {decision:?}");
    };
    assert_eq!(mutation.subscription_id, before.subscription_id);
    assert_eq!(mutation.org_id, before.org_id);
    assert_eq!(mutation.branch_id, before.branch_id);
    assert_eq!(mutation.from_plan_id, "free");
    assert_eq!(mutation.to_plan_id, "shared");
    // 429 comes from the durable server quote, never the default plan price.
    assert_eq!(mutation.amount_minor, 429);
    assert_eq!(mutation.currency, "USD");
    assert_eq!(mutation.status, "trialing");
    assert_eq!(mutation.next_invoice_at, now + Duration::days(14));
    assert!(matches!(
        mutation.activation,
        ActivationBasis::EligibleTrial {
            trial_days: 14,
            ..
        }
    ));

    let after = apply_upgrade_mutation(&before, &decision).expect("apply mutation");
    assert_eq!(after.subscription_id, before.subscription_id);
    assert_eq!(after.org_id, before.org_id);
    assert_eq!(after.branch_id, before.branch_id);
    assert_eq!(after.plan_id, "shared");
    assert_eq!(after.status, "trialing");
    assert_eq!(after.trial_end, Some(now + Duration::days(14)));
}

#[test]
fn trial_needs_a_recorded_voucher_and_paid_path_needs_confirmed_settlement() {
    let now = Utc::now();
    let before = snapshot("free", now);
    let q = quote(now);
    let req = request(now);

    assert_eq!(
        plan_standard_upgrade(&before, &req, &q, &UpgradeEvidence::default()),
        StandardUpgradeDecision::Rejected(UpgradeRejection::TrialVoucherRequired)
    );

    let mut prior = snapshot("free", now);
    prior.previous_trial_end = Some(now - Duration::days(90));
    prior.trial_end = Some(now - Duration::days(60));
    assert_eq!(
        plan_standard_upgrade(&prior, &req, &q, &voucher(now, 14)),
        StandardUpgradeDecision::Rejected(UpgradeRejection::SettlementRequired)
    );
    assert_eq!(
        plan_standard_upgrade(&prior, &req, &q, &declined(now)),
        StandardUpgradeDecision::Rejected(UpgradeRejection::PaymentDeclined)
    );
    let paid_quote = ServerPriceQuote {
        trial_days: Some(14),
        amount_due_today_minor: 429,
        total_minor: 429,
        ..q.clone()
    };
    let evidence = settlement(now, 429, "USD");
    let decision = plan_standard_upgrade(&prior, &req, &paid_quote, &evidence);
    let StandardUpgradeDecision::Apply(mutation) = decision else {
        panic!("settled paid upgrade applies");
    };
    assert_eq!(mutation.status, "active");
    assert_eq!(mutation.amount_minor, 429);
    assert!(matches!(
        mutation.activation,
        ActivationBasis::SettlementConfirmed {
            amount_due_today_minor: 429,
            ..
        }
    ));
    // A mismatched settled amount/currency never activates a quote.
    assert_eq!(
        plan_standard_upgrade(&prior, &req, &paid_quote, &settlement(now, 399, "USD")),
        StandardUpgradeDecision::Rejected(UpgradeRejection::SettlementMismatch)
    );
    assert_eq!(
        plan_standard_upgrade(&prior, &req, &paid_quote, &settlement(now, 429, "EUR")),
        StandardUpgradeDecision::Rejected(UpgradeRejection::SettlementMismatch)
    );
}

#[test]
fn existing_standard_customer_keeps_continuity_without_charge_or_trial() {
    let now = Utc::now();
    let q = quote(now);
    let mut existing = snapshot("shared", now - Duration::days(200));
    existing.amount_minor = 299;
    existing.currency = "EUR".to_string();
    existing.trial_end = Some(now + Duration::days(5));
    existing.revision = now - Duration::days(100);
    let mut req = request(now);
    req.term = BillingPeriod::Yearly;
    req.currency = "USD".to_string();

    let decision = plan_standard_upgrade(&existing, &req, &q, &UpgradeEvidence::default());
    assert_eq!(
        decision,
        StandardUpgradeDecision::AlreadyStandard(existing.clone())
    );
    assert_eq!(apply_upgrade_mutation(&existing, &decision), None);
    assert_eq!(existing.amount_minor, 299);
    assert_eq!(existing.currency, "EUR");
    assert_eq!(existing.subscription_id, Uuid::from_bytes([11; 16]));

    // A legacy stored alias also resolves to the same continuity result.
    let mut legacy = existing.clone();
    legacy.plan_id = "standard".to_string();
    assert!(matches!(
        plan_standard_upgrade(&legacy, &req, &q, &UpgradeEvidence::default()),
        StandardUpgradeDecision::AlreadyStandard(_)
    ));
}

#[test]
fn upgrade_rejects_stale_revision_expired_quote_and_wrong_subscription() {
    let now = Utc::now();
    let before = snapshot("free", now);
    let q = quote(now);
    let evidence = voucher(now, 14);

    let mut stale = request(now);
    stale.expected_revision = now - Duration::seconds(1);
    assert!(matches!(
        plan_standard_upgrade(&before, &stale, &q, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::RevisionConflict { .. })
    ));

    let mut expired_quote = q.clone();
    expired_quote.expires_at = now - Duration::seconds(1);
    assert!(matches!(
        plan_standard_upgrade(&before, &request(now), &expired_quote, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteExpired { .. })
    ));
    let mut at_expiry = q.clone();
    at_expiry.expires_at = now;
    assert!(matches!(
        plan_standard_upgrade(&before, &request(now), &at_expiry, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteExpired { .. })
    ));

    let mut other_subscription = request(now);
    other_subscription.subscription_id = Uuid::from_bytes([12; 16]);
    assert_eq!(
        plan_standard_upgrade(&before, &other_subscription, &q, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::SubscriptionIdMismatch)
    );

    let mut other_branch = request(now);
    other_branch.account_branch_id = Uuid::from_bytes([2; 16]);
    assert!(matches!(
        plan_standard_upgrade(&before, &other_branch, &q, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::SubscriptionOutsideAccount { .. })
    ));

    let mut wrong_quote = q.clone();
    wrong_quote.customer_account_branch_id = Uuid::from_bytes([2; 16]);
    assert_eq!(
        plan_standard_upgrade(&before, &request(now), &wrong_quote, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteMismatch)
    );
    let mut wrong_sku = q.clone();
    wrong_sku.sku = "private-cloud".to_string();
    assert_eq!(
        plan_standard_upgrade(&before, &request(now), &wrong_sku, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteMismatch)
    );
    let mut nil_seller = q.clone();
    nil_seller.seller_branch_id = Uuid::nil();
    assert_eq!(
        plan_standard_upgrade(&before, &request(now), &nil_seller, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteMismatch)
    );
}

#[test]
fn only_the_target_subscription_changes_and_two_tabs_apply_once() {
    let now = Utc::now();
    let target = snapshot("free", now);
    let q = quote(now);
    let evidence = voucher(now, 14);
    let mut unrelated = snapshot("free", now);
    unrelated.subscription_id = Uuid::from_bytes([12; 16]);
    unrelated.branch_id = Uuid::from_bytes([1; 16]);
    let unrelated_before = unrelated.clone();

    let req = request(now);
    let decision = plan_standard_upgrade(&target, &req, &q, &evidence);
    let updated = apply_upgrade_mutation(&target, &decision).expect("target upgraded");
    assert_eq!(updated.subscription_id, target.subscription_id);
    assert_eq!(unrelated, unrelated_before);

    let mut ledger = StandardUpgradeLedger::default();
    let first = ledger.execute(&req, decision.clone());
    let replay = ledger.execute(
        &req,
        plan_standard_upgrade(&target, &req, &q, &evidence),
    );
    assert_eq!(first, replay);
    assert_eq!(ledger.receipt("upgrade-key-1"), Some(&first));

    // A second tab that already knows the new revision sees Standard and
    // returns continuity instead of posting a second charge/trial.
    let second_tab = plan_standard_upgrade(&updated, &req, &q, &evidence);
    assert!(matches!(
        second_tab,
        StandardUpgradeDecision::AlreadyStandard(_)
    ));
    assert_eq!(apply_upgrade_mutation(&updated, &second_tab), None);

    let mut wrong_subscription = req.clone();
    wrong_subscription.subscription_id = unrelated.subscription_id;
    assert!(matches!(
        ledger.execute(&wrong_subscription, decision),
        StandardUpgradeDecision::Rejected(UpgradeRejection::IdempotencyKeyReused { .. })
    ));
}

#[test]
fn published_monthly_or_yearly_term_and_currency_are_enforced_per_seller() {
    let now = Utc::now();
    let free = snapshot("free", now);
    let monthly = quote(now);
    let mut annual_request = request(now);
    annual_request.term = BillingPeriod::Yearly;
    assert!(matches!(
        plan_standard_upgrade(&free, &annual_request, &monthly, &voucher(now, 14)),
        StandardUpgradeDecision::Rejected(UpgradeRejection::PriceNotPublished { .. })
    ));

    let mut annual_quote = quote(now);
    annual_quote.seller_branch_id = Uuid::from_bytes([3; 16]);
    annual_quote.offer_revision = 9;
    annual_quote.term = BillingPeriod::Yearly;
    annual_quote.currency = "EUR".to_string();
    annual_quote.unit_amount_minor = 3990;
    annual_quote.recurring_amount_minor = 3990;
    annual_quote.total_minor = 3990;
    annual_quote.trial_days = None;
    annual_quote.amount_due_today_minor = 3990;
    let mut annual = request(now);
    annual.term = BillingPeriod::Yearly;
    annual.currency = "EUR".to_string();
    let evidence = settlement(now, 3990, "EUR");
    let decision = plan_standard_upgrade(&free, &annual, &annual_quote, &evidence);
    let StandardUpgradeDecision::Apply(mutation) = decision else {
        panic!("published annual price applies");
    };
    assert_eq!(mutation.amount_minor, 3990);
    assert_eq!(mutation.currency, "EUR");
    assert_eq!(mutation.term, BillingPeriod::Yearly);
    assert!(mutation.next_invoice_at > now + Duration::days(364));

    let mut wrong_currency = request(now);
    wrong_currency.currency = "USD".to_string();
    assert!(matches!(
        plan_standard_upgrade(&free, &wrong_currency, &annual_quote, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::PriceNotPublished { .. })
    ));
}

#[test]
fn revisions_always_advance_and_paid_upgrades_clear_the_old_trial() {
    let now = Utc::now();
    let mut free = snapshot("free", now);
    let q = quote(now);
    let req = request(now);
    let trial = plan_standard_upgrade(&free, &req, &q, &voucher(now, 14));
    let after_trial = apply_upgrade_mutation(&free, &trial).expect("trial applies");
    assert!(after_trial.revision > free.revision);
    assert_eq!(after_trial.trial_end, Some(now + Duration::days(14)));

    free.trial_end = Some(now - Duration::days(30));
    let paid_quote = ServerPriceQuote {
        trial_days: None,
        amount_due_today_minor: 429,
        ..q.clone()
    };
    let paid = plan_standard_upgrade(
        &free,
        &req,
        &paid_quote,
        &settlement(now, 429, "USD"),
    );
    let StandardUpgradeDecision::Apply(mutation) = paid.clone() else {
        panic!("paid upgrade applies");
    };
    assert_eq!(mutation.status, "active");
    assert_eq!(mutation.trial_end, None);
    assert!(mutation.new_revision > free.revision);
    let after_paid = apply_upgrade_mutation(&free, &paid).expect("paid applies");
    assert_eq!(after_paid.trial_end, None);
    assert_eq!(after_paid.previous_trial_end, free.trial_end);
    // Replaying the same mutation against the already-upgraded snapshot is a no-op.
    assert_eq!(apply_upgrade_mutation(&after_paid, &paid), None);
}

#[test]
fn upgrade_requires_a_non_nil_server_quote_id() {
    let now = Utc::now();
    let free = snapshot("free", now);
    let q = quote(now);
    let evidence = voucher(now, 14);

    let mut missing = request(now);
    missing.quote_id = None;
    assert_eq!(
        plan_standard_upgrade(&free, &missing, &q, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteMismatch)
    );

    let mut nil = request(now);
    nil.quote_id = Some(Uuid::nil());
    assert_eq!(
        plan_standard_upgrade(&free, &nil, &q, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteMismatch)
    );
}

#[test]
fn quote_expiry_is_inclusive_and_idempotency_is_branch_scoped_and_retryable() {
    let now = Utc::now();
    let free = snapshot("free", now);
    let q = quote(now);
    let evidence = voucher(now, 14);
    let req = request(now);

    let mut at_expiry = q.clone();
    at_expiry.expires_at = now;
    assert!(matches!(
        plan_standard_upgrade(&free, &req, &at_expiry, &evidence),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteExpired { .. })
    ));

    let mut ledger = StandardUpgradeLedger::default();
    // A validation rejection must not consume the idempotency key.
    let rejected = StandardUpgradeDecision::Rejected(UpgradeRejection::RevisionConflict {
        expected: req.expected_revision,
        actual: free.revision,
    });
    assert_eq!(ledger.execute(&req, rejected.clone()), rejected);
    assert_eq!(ledger.receipt(&req.idempotency_key), None);
    let accepted = plan_standard_upgrade(&free, &req, &q, &evidence);
    assert_eq!(ledger.execute(&req, accepted.clone()), accepted);
    assert_eq!(ledger.receipt(&req.idempotency_key), Some(&accepted));

    // Another seller may use the same idempotency key independently.
    let mut other_branch = req.clone();
    other_branch.account_branch_id = Uuid::from_bytes([2; 16]);
    let mut other_seller = snapshot("free", now);
    other_seller.branch_id = other_branch.account_branch_id;
    other_seller.org_id = Uuid::from_bytes([20; 16]);
    let mut other_quote = q.clone();
    other_quote.customer_account_branch_id = other_branch.account_branch_id;
    let other_decision =
        plan_standard_upgrade(&other_seller, &other_branch, &other_quote, &evidence);
    assert!(matches!(
        ledger.execute(&other_branch, other_decision),
        StandardUpgradeDecision::Apply(_)
    ));
}
