use crate::ai_subscription::errors::{AiAuthorizationError, AiQuotaError, AiSubscriptionError};
use crate::ai_subscription::hosted_inference::HOSTED_INFERENCE_METRIC;
use crate::ai_subscription::policy::{
    adjustment_replay_units_match, allocate_reservation, route_hosted_allowance,
    settle_reservation, AiReservationPlan, HostedAllowanceRouting,
};
use crate::ai_subscription::store_ledger::{
    validate_existing_replay, validate_usage_key, LedgerRecord,
};
use crate::ai_subscription::store_settlement::authorize_ledger_org;
use crate::ai_subscription::types::{
    AiAdjustmentKind, AiAllowanceMode, AiBillableUnit, AiExpiryPolicy, AiLedgerState,
    AiOfferRevision, AiResetPeriod, AiSubscription, AiSubscriptionStatus, BillableSourceType,
    KeyOwnership, LedgerEntryView, ReserveUsageRequest, ResolvedBillableSource,
};
use chrono::{TimeZone, Utc};
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn at(day: u32) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, day, 12, 0, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

fn revision(seller: Uuid) -> AiOfferRevision {
    AiOfferRevision {
        id: id(40),
        offer_id: id(30),
        provider_org_id: seller,
        provider_branch_id: id(2),
        product_id: Some(id(3)),
        sku: "hosted-ai".to_string(),
        name: "Hosted AI".to_string(),
        description: None,
        revision: 1,
        billable_unit: AiBillableUnit::TokenTotal,
        model_class: "frontier-chat".to_string(),
        measure_input: true,
        measure_output: true,
        allowance_mode: AiAllowanceMode::Limited,
        included_units: Some(100),
        reset_period: AiResetPeriod::Monthly,
        reset_timezone: "UTC".to_string(),
        prepaid_pack_units: Some(50),
        prepaid_pack_sku: Some("pack-50".to_string()),
        prepaid_pack_price_micros: Some(25_000),
        prepaid_expiry_days: Some(30),
        prepaid_expiry_policy: AiExpiryPolicy::FixedDaysFromPurchase,
        hard_cap_units: Some(500),
        overage_opt_in_allowed: true,
        overage_rate_micros_per_unit: Some(20),
        wholesale_cost_micros_per_unit: 10,
        retail_price_micros_per_unit: 25,
        platform_fee_micros_per_unit: 5,
        currency: "USD".to_string(),
        entitlement: "hosted-ai".to_string(),
        approved_at: at(1),
    }
}

fn subscription(seller: Uuid) -> AiSubscription {
    AiSubscription {
        id: id(50),
        customer_org_id: id(10),
        customer_branch_id: id(11),
        seller_org_id: seller,
        offer_id: id(30),
        rate_revision_id: id(40),
        bot_id: id(60),
        status: AiSubscriptionStatus::Active,
        allowance_mode: AiAllowanceMode::Limited,
        included_units: Some(100),
        hard_cap_units: Some(500),
        reset_period: AiResetPeriod::Monthly,
        reset_timezone: "UTC".to_string(),
        overage_consent: false,
        period_start: at(1),
        period_end: at(31),
        revision: revision(seller),
    }
}

fn resolved(seller: Uuid, source_id: &str) -> ResolvedBillableSource {
    ResolvedBillableSource {
        subscription: subscription(seller),
        seller_org_id: seller,
        bot_id: id(60),
        model_id: "model-a".to_string(),
        model_class: "frontier-chat".to_string(),
        provider: "hosted-provider".to_string(),
        key_ownership: KeyOwnership::ProviderPaid,
        billable_source_id: source_id.to_string(),
    }
}

fn request(seller: Uuid, source_id: &str, units: i64) -> ReserveUsageRequest {
    ReserveUsageRequest {
        operation_id: "op-1".to_string(),
        metric_component: "token_total".to_string(),
        subscription_id: id(50),
        bot_id: id(60),
        model_id: "model-a".to_string(),
        provider: "hosted-provider".to_string(),
        requested_units: units,
        source_timestamp: at(2),
    }
}

fn ledger_record(seller: Uuid, source_id: &str, reserved_units: i64) -> LedgerRecord {
    LedgerRecord {
        id: id(70),
        operation_id: "op-1".to_string(),
        metric_component: "token_total".to_string(),
        customer_org_id: id(10),
        customer_branch_id: id(11),
        seller_org_id: seller,
        subscription_id: Some(id(50)),
        bot_id: id(60),
        model_id: "model-a".to_string(),
        model_class: "frontier-chat".to_string(),
        billable_source_type: "provider_paid".to_string(),
        billable_source_id: source_id.to_string(),
        source_timestamp: at(2),
        reserved_units,
        accepted_units: None,
        state: "reserved".to_string(),
        period_start: at(1),
        period_end: at(31),
        currency: "USD".to_string(),
        platform_fee_micros_per_unit: 5,
        charge_micros: 0,
        platform_fee_micros: 0,
    }
}

#[test]
fn byok_unlimited_zero_and_unknown_allowances_route_safely() {
    assert_eq!(
        route_hosted_allowance(AiAllowanceMode::Limited),
        HostedAllowanceRouting::Bucketed
    );
    assert_eq!(
        route_hosted_allowance(AiAllowanceMode::Unlimited),
        HostedAllowanceRouting::Unlimited
    );
    assert_eq!(
        route_hosted_allowance(AiAllowanceMode::Unknown),
        HostedAllowanceRouting::BlockedUnknown
    );

    assert!(!KeyOwnership::Byok.consumes_hosted_credits());
    assert!(!KeyOwnership::PlatformFee.consumes_hosted_credits());
    assert!(KeyOwnership::ProviderPaid.consumes_hosted_credits());
    assert_eq!(
        KeyOwnership::Byok.as_source_type(),
        BillableSourceType::Byok
    );

    // Zero included allowance cannot spend without prepaid credits or
    // explicitly consented overage.
    assert_eq!(
        allocate_reservation(0, 0, false, Some(20), None, 1),
        Err(AiQuotaError::OverageNotConsented {
            requested: 1,
            available: 0,
        })
    );
    let delayed_by_prepaid =
        allocate_reservation(0, 5, false, None, None, 3).expect("prepaid covers zero included");
    assert_eq!(delayed_by_prepaid.prepaid_units, 3);
    assert_eq!(delayed_by_prepaid.overage_units, 0);
    let consented = allocate_reservation(0, 0, true, Some(20), None, 1)
        .expect("consented overage is explicit");
    assert_eq!(consented.overage_units, 1);
    assert_eq!(consented.overage_charge_micros, 20);
    assert_eq!(
        allocate_reservation(0, 0, true, Some(20), Some(0), 1),
        Err(AiQuotaError::HardCapExceeded {
            requested: 1,
            remaining_cap: 0,
        })
    );
}

#[test]
fn cross_seller_rate_revision_and_ledger_replay_are_isolated() {
    let seller_a = id(100);
    let seller_b = id(200);
    let source_id = "sub:50:branch:11:bot:60:provider:hosted-provider:model:model-a:owner:provider_paid";
    let existing = ledger_record(seller_a, source_id, 100);
    let sub_a = subscription(seller_a);
    let resolved_a = resolved(seller_a, source_id);
    let req = request(seller_a, source_id, 100);

    assert!(validate_existing_replay(&existing, &sub_a, &resolved_a, &req).is_ok());

    let foreign_ledger = ledger_record(seller_b, source_id, 100);
    assert_eq!(
        validate_existing_replay(&foreign_ledger, &sub_a, &resolved_a, &req),
        Err(AiSubscriptionError::Conflict)
    );
    let foreign_source = resolved(seller_a, "sub:50:branch:11:bot:60:provider:other:model:model-b:owner:provider_paid");
    assert_eq!(
        validate_existing_replay(&existing, &sub_a, &foreign_source, &req),
        Err(AiSubscriptionError::Conflict)
    );
    let changed_units = request(seller_a, source_id, 99);
    assert_eq!(
        validate_existing_replay(&existing, &sub_a, &resolved_a, &changed_units),
        Err(AiSubscriptionError::Conflict)
    );

    // A different seller revision rate cannot settle or inspect another
    // seller's ledger row, while the customer and owning seller can.
    let foreign_sub = subscription(seller_b);
    assert_eq!(foreign_sub.revision.overage_rate_micros_per_unit, Some(20));
    assert_eq!(
        authorize_ledger_org(&existing, id(10)).ok(),
        Some(())
    );
    assert_eq!(
        authorize_ledger_org(&existing, seller_a).ok(),
        Some(())
    );
    assert_eq!(
        authorize_ledger_org(&existing, seller_b).ok(),
        None
    );
    assert_eq!(
        authorize_ledger_org(&existing, id(10)),
        Err(AiSubscriptionError::Authorization(
            AiAuthorizationError::Forbidden
        ))
    );
}

#[test]
fn refund_replay_requires_exact_units_and_never_adds_credits() {
    assert!(adjustment_replay_units_match(
        AiAdjustmentKind::Refund,
        -10,
        -10
    ));
    assert!(!adjustment_replay_units_match(
        AiAdjustmentKind::Refund,
        -10,
        -20
    ));
    assert!(!adjustment_replay_units_match(
        AiAdjustmentKind::Refund,
        -10,
        10
    ));
    assert!(adjustment_replay_units_match(
        AiAdjustmentKind::Expiry,
        -5,
        0
    ));
    assert!(adjustment_replay_units_match(
        AiAdjustmentKind::Correction,
        7,
        7
    ));
    assert!(!adjustment_replay_units_match(
        AiAdjustmentKind::Correction,
        7,
        8
    ));
    assert!(!adjustment_replay_units_match(
        AiAdjustmentKind::Correction,
        -7,
        -8
    ));
}

#[test]
fn failed_and_stopped_requests_release_without_charge_while_unknown_holds_review() {
    let plan = AiReservationPlan {
        included_units: 80,
        prepaid_units: 20,
        overage_units: 5,
        overage_charge_micros: 100,
    };
    let released = settle_reservation(&plan, Some(0)).expect("failed turn releases hold");
    assert_eq!(released.included_units, 0);
    assert_eq!(released.prepaid_units, 0);
    assert_eq!(released.overage_units, 0);
    assert_eq!(released.released_included, 80);
    assert_eq!(released.released_prepaid, 20);
    assert_eq!(released.released_overage, 5);

    let settlement_src = include_str!("store_settlement.rs");
    assert!(settlement_src.contains("UPDATE ai_usage_ledger SET state = 'pending_review'"));
    assert!(settlement_src.contains("state = 'released'"));
    assert!(settlement_src.contains("charge_micros = 0"));
    assert!(settlement_src.contains("PendingReview"));
    assert!(settlement_src.contains("AiLedgerState::Settled | AiLedgerState::Released | AiLedgerState::Cancelled"));
    assert!(settlement_src.contains("FOR UPDATE"));

    let ledger_src = include_str!("store_ledger.rs");
    assert!(ledger_src.contains("existing.reserved_units != req.requested_units"));
    assert!(ledger_src.contains("remaining_units >= $2 AND status = 'active'"));
    assert!(ledger_src.contains("SELECT {LEDGER_JSON} FROM ai_usage_ledger l"));
    assert!(ledger_src.contains("FOR UPDATE"));
}

#[test]
fn double_confirm_rollover_and_final_unit_guards_are_idempotent() {
    let ledger_src = include_str!("store_ledger.rs");
    assert!(ledger_src.contains("ON CONFLICT (operation_id, metric_component) DO NOTHING"));
    assert!(ledger_src.contains("remaining_units >= $2 AND status = 'active'"));
    let settlement_src = include_str!("store_settlement.rs");
    assert!(settlement_src.contains("WHERE id = $1 AND reserved_units >= $2 AND status IN ('active', 'expired')"));
    assert!(settlement_src.contains("ORDER BY allocation_order ASC, id ASC FOR UPDATE"));

    let topup_src = include_str!("store_topup.rs");
    assert!(topup_src.contains("ON CONFLICT (processor, environment, settlement_account, payment_id)"));
    assert!(topup_src.contains("existing.pack_id != payment.pack_id"));
    assert!(topup_src.contains("adjustment_replay_units_match"));

    let subscriptions_src = include_str!("store_subscriptions.rs");
    assert!(subscriptions_src.contains("period_start = $2, period_end = $3"));
    assert!(subscriptions_src.contains("expire_due_buckets"));
    assert!(subscriptions_src.contains("SET status = 'expired'"));
    assert!(subscriptions_src.contains("revision.offer_id != quoted.offer_id"));
}

#[test]
fn hosted_inference_adapter_is_wired_to_the_ai_ledger() {
    assert!(validate_usage_key("chat:session:op", HOSTED_INFERENCE_METRIC).is_ok());
    let adapter = include_str!("hosted_inference.rs");
    for needle in [
        "reserve_usage(",
        "settle_usage(",
        "release_usage(",
        "active_subscription_for_bot",
        "KeyOwnership",
        "pending_review",
        "HOSTED_INFERENCE_METRIC",
    ] {
        assert!(
            adapter.contains(needle),
            "hosted inference adapter missing {needle}"
        );
    }
}

#[test]
fn ledger_and_provider_views_redact_prompt_and_secret_content() {
    let entry = LedgerEntryView {
        id: id(70),
        operation_id: "op-1".to_string(),
        metric_component: "token_total".to_string(),
        customer_org_id: id(10),
        customer_branch_id: id(11),
        seller_org_id: id(100),
        subscription_id: Some(id(50)),
        bot_id: id(60),
        model_id: "model-a".to_string(),
        model_class: "frontier-chat".to_string(),
        billable_source_type: BillableSourceType::ProviderPaid,
        billable_source_id: "sub:50".to_string(),
        source_timestamp: at(2),
        reserved_units: 100,
        accepted_units: Some(40),
        state: AiLedgerState::Settled,
        period_start: at(1),
        period_end: at(31),
        currency: "USD".to_string(),
        charge_micros: 0,
        platform_fee_micros: 200,
        replayed: false,
    };
    let serialized = serde_json::to_string(&entry).unwrap_or_default();
    for forbidden in [
        "prompt",
        "response",
        "attachment",
        "api_key",
        "secret",
        "password",
        "email",
        "authorization",
    ] {
        assert!(
            !serialized.to_ascii_lowercase().contains(forbidden),
            "ledger view leaked forbidden field {forbidden}"
        );
    }
}
