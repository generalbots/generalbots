use super::*;
use crate::plans::{canonical_plan_id, display_label_for_plan, PlanManager};
use crate::{default_product_config, BillingPeriod, PlanConfig, PlanPrice};
use chrono::{Duration, Utc};
use uuid::Uuid;

fn shared_plan(amount: u64, currency: &str, period: BillingPeriod, trial_days: Option<u32>) -> PlanConfig {
    PlanConfig {
        name: "Standard".to_string(),
        description: Some("Standard plan".to_string()),
        price: PlanPrice::Fixed {
            amount,
            currency: currency.to_string(),
            period,
        },
        limits: crate::PlanLimits {
            messages_per_day: crate::LimitValue::Unlimited,
            storage_mb: crate::LimitValue::Limited(51200),
            bots: crate::LimitValue::Limited(5),
            users: crate::LimitValue::Limited(5),
            api_calls_per_day: crate::LimitValue::Unlimited,
            signups_per_day: None,
            kb_documents: crate::LimitValue::Limited(100),
            apps: crate::LimitValue::Limited(5),
            emails_per_day: crate::LimitValue::Limited(500),
            builds_per_day: crate::LimitValue::Limited(50),
            uploads_per_hour: crate::LimitValue::Limited(50),
            llm_tokens_per_day: crate::LimitValue::Unlimited,
            llm_tokens_per_month: crate::LimitValue::Unlimited,
            llm_spend_micros_per_day: crate::LimitValue::Unlimited,
            llm_spend_micros_per_month: crate::LimitValue::Unlimited,
        },
        features: vec!["basic_chat".to_string()],
        stripe_price_id: None,
        trial_days,
    }
}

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

fn request(now: chrono::DateTime<Utc>) -> StandardUpgradeRequest {
    StandardUpgradeRequest {
        account_branch_id: Uuid::from_bytes([1; 16]),
        subscription_id: Uuid::from_bytes([11; 16]),
        expected_revision: now,
        requested_plan_id: "standard".to_string(),
        term: BillingPeriod::Monthly,
        currency: "usd".to_string(),
        quote_id: Some(Uuid::from_bytes([77; 16])),
        quote_expires_at: Some(now + Duration::minutes(15)),
        idempotency_key: "upgrade-key-1".to_string(),
        now,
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
fn free_to_standard_eligible_trial_uses_server_price_and_preserves_identity() {
    let now = Utc::now();
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let before = snapshot("free", now);
    let req = request(now);

    let decision = plan_standard_upgrade(&plan, &before, &req);
    let StandardUpgradeDecision::Apply(mutation) = decision.clone() else {
        panic!("expected an in-place mutation, got {decision:?}");
    };
    assert_eq!(mutation.subscription_id, before.subscription_id);
    assert_eq!(mutation.org_id, before.org_id);
    assert_eq!(mutation.branch_id, before.branch_id);
    assert_eq!(mutation.from_plan_id, "free");
    assert_eq!(mutation.to_plan_id, "shared");
    assert_eq!(mutation.amount_minor, 399);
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
fn expired_or_used_trial_never_grants_another_trial() {
    let now = Utc::now();
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));

    for mut prior in [snapshot("free", now), snapshot("free", now)] {
        prior.previous_trial_end = Some(now - Duration::days(90));
        if prior.previous_trial_end.is_some() && prior.trial_end.is_none() {
            prior.trial_end = Some(now - Duration::days(60));
        }
        let req = request(now);
        let eligibility = evaluate_standard_upgrade(&plan, &prior, &req);
        let UpgradeEligibility::PaidEligible {
            quote,
            trial_decision,
        } = eligibility
        else {
            panic!("previous trial must fall through to paid upgrade");
        };
        assert_eq!(quote.trial_days, None);
        assert_eq!(quote.amount_due_today_minor, 399);
        assert!(matches!(
            trial_decision,
            TrialDecision::NotEligible {
                reason: TrialIneligibility::PreviouslyUsed { .. }
            }
        ));

        let decision = plan_standard_upgrade(&plan, &prior, &req);
        let StandardUpgradeDecision::Apply(mutation) = decision else {
            panic!("paid upgrade applies");
        };
        assert_eq!(mutation.status, "active");
        assert!(matches!(
            mutation.activation,
            ActivationBasis::SettlementConfirmed {
                amount_due_today_minor: 399,
                ..
            }
        ));
    }
}

#[test]
fn existing_standard_customer_keeps_continuity_without_charge_or_trial() {
    let now = Utc::now();
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let mut existing = snapshot("shared", now - Duration::days(200));
    existing.amount_minor = 299;
    existing.currency = "EUR".to_string();
    existing.trial_end = Some(now + Duration::days(5));
    existing.revision = now - Duration::days(100);
    let mut req = request(now);
    req.term = BillingPeriod::Yearly;
    req.currency = "USD".to_string();

    let decision = plan_standard_upgrade(&plan, &existing, &req);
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
        plan_standard_upgrade(&plan, &legacy, &req),
        StandardUpgradeDecision::AlreadyStandard(_)
    ));
}

#[test]
fn upgrade_rejects_stale_revision_expired_quote_and_wrong_subscription() {
    let now = Utc::now();
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let before = snapshot("free", now);

    let mut stale = request(now);
    stale.expected_revision = now - Duration::seconds(1);
    assert!(matches!(
        plan_standard_upgrade(&plan, &before, &stale),
        StandardUpgradeDecision::Rejected(UpgradeRejection::RevisionConflict { .. })
    ));

    let mut expired = request(now);
    expired.quote_expires_at = Some(now - Duration::seconds(1));
    assert!(matches!(
        plan_standard_upgrade(&plan, &before, &expired),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteExpired { .. })
    ));

    let mut other_subscription = request(now);
    other_subscription.subscription_id = Uuid::from_bytes([12; 16]);
    assert_eq!(
        plan_standard_upgrade(&plan, &before, &other_subscription),
        StandardUpgradeDecision::Rejected(UpgradeRejection::SubscriptionIdMismatch)
    );

    let mut other_branch = request(now);
    other_branch.account_branch_id = Uuid::from_bytes([2; 16]);
    assert!(matches!(
        plan_standard_upgrade(&plan, &before, &other_branch),
        StandardUpgradeDecision::Rejected(UpgradeRejection::SubscriptionOutsideAccount { .. })
    ));
}

#[test]
fn only_the_target_subscription_changes_and_two_tabs_apply_once() {
    let now = Utc::now();
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let target = snapshot("free", now);
    let mut unrelated = snapshot("free", now);
    unrelated.subscription_id = Uuid::from_bytes([12; 16]);
    unrelated.branch_id = Uuid::from_bytes([1; 16]);
    let unrelated_before = unrelated.clone();

    let req = request(now);
    let decision = plan_standard_upgrade(&plan, &target, &req);
    let updated = apply_upgrade_mutation(&target, &decision).expect("target upgraded");
    assert_eq!(updated.subscription_id, target.subscription_id);
    assert_eq!(unrelated, unrelated_before);

    let mut ledger = StandardUpgradeLedger::default();
    let first = ledger.execute(&req, decision.clone());
    let replay = ledger.execute(&req, plan_standard_upgrade(&plan, &target, &req));
    assert_eq!(first, replay);
    assert_eq!(ledger.receipt("upgrade-key-1"), Some(&first));

    // A second tab that already knows the new revision sees Standard and
    // returns continuity instead of posting a second charge/trial.
    let second_tab = plan_standard_upgrade(&plan, &updated, &req);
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
    let monthly_only = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let mut annual_request = request(now);
    annual_request.term = BillingPeriod::Yearly;
    assert!(matches!(
        plan_standard_upgrade(&monthly_only, &free, &annual_request),
        StandardUpgradeDecision::Rejected(UpgradeRejection::PriceNotPublished { .. })
    ));

    let annual_seller = shared_plan(3990, "eur", BillingPeriod::Yearly, None);
    let mut annual = request(now);
    annual.term = BillingPeriod::Yearly;
    annual.currency = "EUR".to_string();
    let decision = plan_standard_upgrade(&annual_seller, &free, &annual);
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
        plan_standard_upgrade(&annual_seller, &free, &wrong_currency),
        StandardUpgradeDecision::Rejected(UpgradeRejection::PriceNotPublished { .. })
    ));
}

#[test]
fn revisions_always_advance_and_paid_upgrades_clear_the_old_trial() {
    let now = Utc::now();
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let mut free = snapshot("free", now);
    // Snapshot revision equal to request.now must still produce a newer revision.
    let req = request(now);
    let trial = plan_standard_upgrade(&plan, &free, &req);
    let after_trial = apply_upgrade_mutation(&free, &trial).expect("trial applies");
    assert!(after_trial.revision > free.revision);
    assert_eq!(after_trial.trial_end, Some(now + Duration::days(14)));

    free.trial_end = Some(now - Duration::days(30));
    let paid = plan_standard_upgrade(&plan, &free, &req);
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
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let free = snapshot("free", now);

    let mut missing = request(now);
    missing.quote_id = None;
    assert_eq!(
        plan_standard_upgrade(&plan, &free, &missing),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteMismatch)
    );

    let mut nil = request(now);
    nil.quote_id = Some(Uuid::nil());
    assert_eq!(
        plan_standard_upgrade(&plan, &free, &nil),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteMismatch)
    );
}

#[test]
fn quote_expiry_is_inclusive_and_idempotency_is_branch_scoped_and_retryable() {
    let now = Utc::now();
    let plan = shared_plan(399, "usd", BillingPeriod::Monthly, Some(14));
    let free = snapshot("free", now);

    let mut at_expiry = request(now);
    at_expiry.quote_expires_at = Some(now);
    assert!(matches!(
        plan_standard_upgrade(&plan, &free, &at_expiry),
        StandardUpgradeDecision::Rejected(UpgradeRejection::QuoteExpired { .. })
    ));

    let req = request(now);
    let mut ledger = StandardUpgradeLedger::default();
    // A validation rejection must not consume the idempotency key.
    let rejected = StandardUpgradeDecision::Rejected(UpgradeRejection::RevisionConflict {
        expected: req.expected_revision,
        actual: free.revision,
    });
    assert_eq!(ledger.execute(&req, rejected.clone()), rejected);
    assert_eq!(ledger.receipt(&req.idempotency_key), None);
    let accepted = plan_standard_upgrade(&plan, &free, &req);
    assert_eq!(ledger.execute(&req, accepted.clone()), accepted);
    assert_eq!(ledger.receipt(&req.idempotency_key), Some(&accepted));

    // Another seller may use the same idempotency key independently.
    let mut other_branch = req.clone();
    other_branch.account_branch_id = Uuid::from_bytes([2; 16]);
    let mut other_seller = snapshot("free", now);
    other_seller.branch_id = other_branch.account_branch_id;
    other_seller.org_id = Uuid::from_bytes([20; 16]);
    let other_decision = plan_standard_upgrade(&plan, &other_seller, &other_branch);
    assert!(matches!(
        ledger.execute(&other_branch, other_decision),
        StandardUpgradeDecision::Apply(_)
    ));
}

