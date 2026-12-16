use crate::ai_subscription::errors::{
    AiAuthorizationError, AiQuotaError, AiSubscriptionError,
};
use crate::ai_subscription::policy::{
    advertised_unlimited, allocate_reservation, allowance_meter, compute_expiry, next_use_charge,
    period_for, quote_total_micros, resolve_key_ownership, settle_reservation, validate_credit_pack,
    validate_offer, AiReservationPlan, MAX_EXPIRY_DAYS,
};
use crate::ai_subscription::types::{
    AiAdjustmentKind, AiAllowanceMode, AiBillableUnit, AiExpiryPolicy, AiNextUseCharge,
    AiResetPeriod, BillableSourceType, CreateCreditPackRequest, KeyOwnership, OfferDefinition,
    ProviderUsageCurrencyTotal, ProviderUsageSummary,
};
use chrono::{TimeZone, Utc};
use uuid::Uuid;

fn sample_offer() -> OfferDefinition {
    OfferDefinition {
        provider_org_id: Uuid::from_u128(1),
        provider_branch_id: Uuid::from_u128(2),
        product_id: Some(Uuid::from_u128(3)),
        sku: "hosted-ai-1m".to_string(),
        name: "Hosted AI 1M".to_string(),
        description: Some("Provider-sold hosted AI".to_string()),
        billable_unit: AiBillableUnit::TokenInput,
        model_class: "frontier-chat".to_string(),
        measure_input: true,
        measure_output: true,
        allowance_mode: AiAllowanceMode::Limited,
        included_units: Some(100),
        reset_period: AiResetPeriod::Monthly,
        reset_timezone: "UTC".to_string(),
        prepaid_pack_units: Some(50),
        prepaid_pack_sku: Some("hosted-ai-pack-50".to_string()),
        prepaid_pack_price_micros: Some(250_000),
        prepaid_expiry_days: Some(30),
        prepaid_expiry_policy: AiExpiryPolicy::FixedDaysFromPurchase,
        hard_cap_units: Some(500),
        overage_opt_in_allowed: true,
        overage_rate_micros_per_unit: Some(1_000),
        wholesale_cost_micros_per_unit: 600,
        retail_price_micros_per_unit: 1_000,
        platform_fee_micros_per_unit: 50,
        currency: "usd".to_string(),
        entitlement: "hosted-ai".to_string(),
    }
}

#[test]
fn included_then_topup_then_overage_order_and_retry_remain_stable() {
    // 100 included + 50 top-up, spend 120: included 100, prepaid 20, 30 remains.
    let plan = allocate_reservation(100, 50, false, None, None, 120)
        .expect("allocates included then prepaid");
    assert_eq!(
        plan,
        AiReservationPlan {
            included_units: 100,
            prepaid_units: 20,
            overage_units: 0,
            overage_charge_micros: 0,
        }
    );
    let settled = settle_reservation(&plan, Some(120)).expect("settles actual usage");
    assert_eq!(settled.included_units, 100);
    assert_eq!(settled.prepaid_units, 20);
    assert_eq!(settled.released_prepaid, 0);
    let remaining_prepaid = 50 - settled.prepaid_units;
    assert_eq!(remaining_prepaid, 30);
    // Replaying the same operation cannot charge again: no leftover reservation.
    let replay = settle_reservation(&plan, Some(120)).expect("same input is replay-safe");
    assert_eq!(replay.prepaid_units, 20);
    assert_eq!(remaining_prepaid, 30);
    // A full release from a cancelled stream returns every reserved unit.
    let cancelled = settle_reservation(&plan, Some(0)).expect("cancel releases");
    assert_eq!(cancelled.released_included, 100);
    assert_eq!(cancelled.released_prepaid, 20);
    assert_eq!(cancelled.released_overage, 0);
}

#[test]
fn opt_out_cannot_incur_overage_and_explicit_consent_can() {
    let err = allocate_reservation(10, 0, false, Some(500), None, 11).expect_err("no overage");
    assert_eq!(
        err,
        AiQuotaError::OverageNotConsented {
            requested: 11,
            available: 10,
        }
    );
    let plan = allocate_reservation(10, 0, true, Some(500), None, 11).expect("consented overage");
    assert_eq!(plan.overage_units, 1);
    assert_eq!(plan.overage_charge_micros, 500);

    let capped = allocate_reservation(100, 100, true, Some(500), Some(50), 51)
        .expect_err("hard cap blocks before overage");
    assert_eq!(
        capped,
        AiQuotaError::HardCapExceeded {
            requested: 51,
            remaining_cap: 50,
        }
    );
}

#[test]
fn settlement_releases_over_reservation_and_rejects_under_reservation() {
    let reserved = AiReservationPlan {
        included_units: 80,
        prepaid_units: 20,
        overage_units: 10,
        overage_charge_micros: 5_000,
    };
    let partial = settle_reservation(&reserved, Some(95)).expect("partial stream");
    assert_eq!(partial.included_units, 80);
    assert_eq!(partial.prepaid_units, 15);
    assert_eq!(partial.overage_units, 0);
    assert_eq!(partial.released_prepaid, 5);
    assert_eq!(partial.released_overage, 10);

    let over = settle_reservation(&reserved, Some(111)).expect_err("bounded reservation");
    assert_eq!(
        over,
        AiQuotaError::ReservationExceeded {
            reserved: 110,
            actual: 111,
        }
    );
    let negative = settle_reservation(&reserved, Some(-1)).expect_err("negative rejected");
    assert_eq!(negative, AiQuotaError::InvalidAmount { requested: -1 });
}

#[test]
fn byok_is_resolved_separately_and_never_consumes_hosted_credits() {
    assert_eq!(
        resolve_key_ownership(true, true).ok(),
        Some(KeyOwnership::Byok)
    );
    assert_eq!(
        resolve_key_ownership(false, true).ok(),
        Some(KeyOwnership::ProviderPaid)
    );
    assert!(matches!(
        resolve_key_ownership(false, false),
        Err(AiAuthorizationError::KeyOwnershipUnavailable { .. })
    ));
    assert!(!KeyOwnership::Byok.consumes_hosted_credits());
    assert!(KeyOwnership::ProviderPaid.consumes_hosted_credits());
    assert_eq!(KeyOwnership::Byok.as_source_type(), BillableSourceType::Byok);
    assert_eq!(
        KeyOwnership::ProviderPaid.as_source_type(),
        BillableSourceType::ProviderPaid
    );
    let byok_charge = next_use_charge(
        KeyOwnership::Byok,
        100,
        50,
        false,
        Some(1_000),
        None,
        "USD",
        75,
    );
    assert_eq!(
        byok_charge,
        AiNextUseCharge::Byok {
            platform_fee_micros: 75,
            currency: "USD".to_string(),
        }
    );
}

#[test]
fn meter_renders_only_for_known_positive_limit_and_next_use_is_visible() {
    let meter = allowance_meter(AiAllowanceMode::Limited, Some(100), 40)
        .expect("known positive limit has meter");
    assert_eq!(meter.limit_units, 100);
    assert_eq!(meter.used_units, 40);
    assert_eq!(meter.remaining_units, 60);
    assert!(allowance_meter(AiAllowanceMode::Limited, Some(0), 0).is_none());
    assert!(allowance_meter(AiAllowanceMode::Unlimited, None, 10).is_none());
    assert!(allowance_meter(AiAllowanceMode::Unknown, None, 0).is_none());
    assert!(allowance_meter(AiAllowanceMode::Limited, None, 0).is_none());

    assert_eq!(
        next_use_charge(
            KeyOwnership::ProviderPaid,
            1,
            0,
            false,
            Some(1_000),
            None,
            "USD",
            0,
        ),
        AiNextUseCharge::Included
    );
    assert_eq!(
        next_use_charge(
            KeyOwnership::ProviderPaid,
            0,
            5,
            false,
            Some(1_000),
            None,
            "USD",
            0,
        ),
        AiNextUseCharge::Prepaid
    );
    assert_eq!(
        next_use_charge(
            KeyOwnership::ProviderPaid,
            0,
            0,
            false,
            Some(1_000),
            None,
            "USD",
            0,
        ),
        AiNextUseCharge::OverageRequiresConsent {
            quoted_micros: 1_000,
            currency: "USD".to_string(),
        }
    );
    assert_eq!(
        next_use_charge(
            KeyOwnership::ProviderPaid,
            0,
            0,
            true,
            Some(1_000),
            Some(0),
            "USD",
            0,
        ),
        AiNextUseCharge::Blocked {
            reason: "hard_cap_reached".to_string(),
        }
    );
}

#[test]
fn capped_offer_is_never_advertised_as_unlimited() {
    assert!(!advertised_unlimited(
        AiAllowanceMode::Unlimited,
        Some(1_000)
    ));
    assert!(advertised_unlimited(AiAllowanceMode::Unlimited, None));
    assert!(!advertised_unlimited(
        AiAllowanceMode::Limited,
        Some(100)
    ));
}

#[test]
fn period_boundaries_respect_reset_timezone_and_month_rollover() {
    let utc = Utc;
    let jan = utc
        .with_ymd_and_hms(2026, 1, 31, 23, 30, 0)
        .single()
        .expect("valid instant");
    let (start, end) = period_for(jan, AiResetPeriod::Monthly, "UTC").expect("period");
    assert_eq!(start, utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).single().unwrap_or(start));
    assert_eq!(end, utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).single().unwrap_or(end));
    let rollover = utc
        .with_ymd_and_hms(2026, 2, 1, 0, 0, 0)
        .single()
        .expect("valid instant");
    let (feb_start, mar_end) =
        period_for(rollover, AiResetPeriod::Monthly, "UTC").expect("period");
    assert_eq!(feb_start, end);
    assert_eq!(
        mar_end,
        utc.with_ymd_and_hms(2026, 3, 1, 0, 0, 0).single().unwrap_or(mar_end)
    );

    let before_ny_month = utc
        .with_ymd_and_hms(2026, 2, 1, 4, 30, 0)
        .single()
        .expect("valid instant");
    let (ny_start, ny_end) =
        period_for(before_ny_month, AiResetPeriod::Monthly, "America/New_York")
            .expect("NY period");
    assert_eq!(
        ny_start,
        utc.with_ymd_and_hms(2026, 1, 1, 5, 0, 0).single().unwrap_or(ny_start)
    );
    assert_eq!(
        ny_end,
        utc.with_ymd_and_hms(2026, 2, 1, 5, 0, 0).single().unwrap_or(ny_end)
    );
    let dst_end = period_for(
        utc.with_ymd_and_hms(2026, 3, 15, 12, 0, 0)
            .single()
            .expect("valid instant"),
        AiResetPeriod::Monthly,
        "America/New_York",
    )
    .expect("DST period")
    .1;
    assert_eq!(
        dst_end,
        utc.with_ymd_and_hms(2026, 4, 1, 4, 0, 0)
            .single()
            .unwrap_or(dst_end)
    );
    assert!(period_for(jan, AiResetPeriod::Monthly, "Not/AZone").is_err());
}

#[test]
fn expiry_and_quote_pricing_are_exact() {
    let paid = Utc
        .with_ymd_and_hms(2026, 1, 10, 0, 0, 0)
        .single()
        .expect("valid instant");
    assert_eq!(
        compute_expiry(paid, AiExpiryPolicy::Never, None, paid).ok().flatten(),
        None
    );
    assert_eq!(
        compute_expiry(paid, AiExpiryPolicy::FixedDaysFromPurchase, Some(30), paid)
            .ok()
            .flatten(),
        Some(paid + chrono::Duration::days(30))
    );
    assert_eq!(
        compute_expiry(
            paid,
            AiExpiryPolicy::EndOfBillingPeriod,
            None,
            paid + chrono::Duration::days(20)
        )
        .ok()
        .flatten(),
        Some(paid + chrono::Duration::days(20))
    );
    assert!(compute_expiry(
        paid,
        AiExpiryPolicy::FixedDaysFromPurchase,
        None,
        paid
    )
    .is_err());
    assert_eq!(quote_total_micros(25, 1_000).ok(), Some(25_000));
    assert!(quote_total_micros(0, 1_000).is_err());
}

#[test]
fn offer_and_pack_validation_separates_cost_price_entitlement_and_terms() {
    let offer = sample_offer();
    assert!(validate_offer(&offer).is_ok());
    assert!(offer.currency == "usd");

    let mut bad_measurement = offer.clone();
    bad_measurement.measure_input = false;
    assert!(validate_offer(&bad_measurement).is_err());

    let mut bad_overage = offer.clone();
    bad_overage.overage_opt_in_allowed = false;
    assert!(validate_offer(&bad_overage).is_err());

    let mut bad_timezone = offer.clone();
    bad_timezone.reset_timezone = "Mars/Olympus".to_string();
    assert!(validate_offer(&bad_timezone).is_err());

    let mut unlimited_capped = offer.clone();
    unlimited_capped.allowance_mode = AiAllowanceMode::Unlimited;
    unlimited_capped.included_units = None;
    assert!(validate_offer(&unlimited_capped).is_ok());
    assert!(!advertised_unlimited(
        unlimited_capped.allowance_mode,
        unlimited_capped.hard_cap_units
    ));

    let pack_req = CreateCreditPackRequest {
        offer_id: offer.product_id.unwrap_or_else(Uuid::nil),
        provider_org_id: offer.provider_org_id,
        sku: "pack-50".to_string(),
        name: "50 credits".to_string(),
        units: 50,
        price_micros: 250_000,
        currency: "usd".to_string(),
        expiry_days: Some(30),
        expiry_policy: AiExpiryPolicy::FixedDaysFromPurchase,
    };
    let pack = validate_credit_pack(&pack_req, "USD").expect("valid pack");
    assert_eq!(pack.currency, "USD");
    assert_eq!(pack.units, 50);
    let mut wrong_currency = pack_req.clone();
    wrong_currency.currency = "EUR".to_string();
    assert!(validate_credit_pack(&wrong_currency, "USD").is_err());
}

#[test]
fn finance_and_provider_views_never_include_prompt_content() {
    let summary = ProviderUsageSummary {
        seller_org_id: Uuid::from_u128(1),
        as_of: Utc::now(),
        period_start: Utc::now() - chrono::Duration::days(30),
        period_end: Utc::now(),
        rows: Vec::new(),
        totals_by_currency: vec![ProviderUsageCurrencyTotal {
            currency: "USD".to_string(),
            accepted_units: 120,
            charge_micros: 0,
            platform_fee_micros: 50,
        }],
        includes_prompt_content: false,
    };
    let serialized = serde_json::to_string(&summary).unwrap_or_default();
    assert!(serialized.contains("\"includes_prompt_content\":false"));
    for forbidden in [
        "\"prompt\"",
        "\"response\"",
        "\"message\"",
        "\"attachment\"",
        "\"api_key\"",
        "\"secret\"",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "finance view leaked forbidden key {forbidden}"
        );
    }
    let adjustment = AiAdjustmentKind::parse("refund").ok();
    assert_eq!(adjustment, Some(AiAdjustmentKind::Refund));
    let err = AiSubscriptionError::Validation("must fail closed");
    assert_eq!(err.code(), "ai_validation_failed");
}

#[test]
fn migration_carries_durable_idempotency_and_safeguards() {
    let migration =
        include_str!("../../../../migrations/6.9.100-ai-subscriptions/up.sql");
    for required in [
        "CREATE TABLE IF NOT EXISTS ai_offers",
        "CREATE TABLE IF NOT EXISTS ai_offer_revisions",
        "CREATE TABLE IF NOT EXISTS ai_credit_packs",
        "CREATE TABLE IF NOT EXISTS ai_subscriptions",
        "CREATE TABLE IF NOT EXISTS ai_quotes",
        "CREATE TABLE IF NOT EXISTS ai_credit_buckets",
        "CREATE TABLE IF NOT EXISTS ai_usage_ledger",
        "CREATE TABLE IF NOT EXISTS ai_usage_allocations",
        "allocation_order INTEGER NOT NULL DEFAULT 0",
        "CHECK (allocation_order >= 0)",
        "CREATE TABLE IF NOT EXISTS ai_topup_settlements",
        "CREATE TABLE IF NOT EXISTS ai_credit_adjustments",
        "UNIQUE (operation_id, metric_component)",
        "UNIQUE\n        (processor, environment, settlement_account, payment_id)",
        "CHECK (NOT (hard_cap_units IS NOT NULL AND advertised_unlimited))",
        "CHECK (total_units >= 0 AND remaining_units >= 0",
        "CHECK (state IN ('reserved', 'settled', 'released', 'cancelled', 'pending_review'))",
        "CHECK (billable_source_type IN ('byok', 'provider_paid', 'platform_fee'))",
    ] {
        assert!(migration.contains(required), "migration missing: {required}");
    }
}

#[test]
fn prepaid_expiry_days_are_bounded_without_panicking() {
    let paid = Utc
        .with_ymd_and_hms(2026, 1, 10, 0, 0, 0)
        .single()
        .expect("valid instant");
    assert!(compute_expiry(
        paid,
        AiExpiryPolicy::FixedDaysFromPurchase,
        Some(i32::MAX),
        paid
    )
    .is_err());
    assert!(compute_expiry(
        paid,
        AiExpiryPolicy::FixedDaysFromPurchase,
        Some(MAX_EXPIRY_DAYS + 1),
        paid
    )
    .is_err());
    assert_eq!(
        compute_expiry(
            paid,
            AiExpiryPolicy::FixedDaysFromPurchase,
            Some(MAX_EXPIRY_DAYS),
            paid
        )
        .ok()
        .flatten(),
        Some(paid + chrono::Duration::days(i64::from(MAX_EXPIRY_DAYS)))
    );

    let mut offer = sample_offer();
    offer.prepaid_expiry_days = Some(i32::MAX);
    assert!(validate_offer(&offer).is_err());

    let mut non_fixed = sample_offer();
    non_fixed.prepaid_expiry_policy = AiExpiryPolicy::Never;
    non_fixed.prepaid_expiry_days = Some(30);
    assert!(validate_offer(&non_fixed).is_err());

    let mut pack = CreateCreditPackRequest {
        offer_id: Uuid::from_u128(1),
        provider_org_id: Uuid::from_u128(2),
        sku: "pack-50".to_string(),
        name: "50 credits".to_string(),
        units: 50,
        price_micros: 250_000,
        currency: "USD".to_string(),
        expiry_days: Some(i32::MAX),
        expiry_policy: AiExpiryPolicy::FixedDaysFromPurchase,
    };
    assert!(validate_credit_pack(&pack, "USD").is_err());
    pack.expiry_days = Some(MAX_EXPIRY_DAYS);
    assert!(validate_credit_pack(&pack, "USD").is_ok());
}

#[test]
fn exhausted_hard_cap_blocks_next_use_even_when_buckets_remain() {
    assert_eq!(
        next_use_charge(
            KeyOwnership::ProviderPaid,
            100,
            50,
            true,
            Some(1_000),
            Some(0),
            "USD",
            0,
        ),
        AiNextUseCharge::Blocked {
            reason: "hard_cap_reached".to_string(),
        }
    );
    assert_eq!(
        next_use_charge(
            KeyOwnership::ProviderPaid,
            100,
            50,
            true,
            Some(1_000),
            Some(10),
            "USD",
            0,
        ),
        AiNextUseCharge::Included
    );
    assert!(!KeyOwnership::PlatformFee.consumes_hosted_credits());
}

#[test]
fn dst_midnight_gaps_and_folds_keep_period_boundaries_monotonic() {
    let utc = Utc;
    // America/Sao_Paulo skipped 2018-11-04 00:00 (clocks jumped to 01:00).
    let sao_paulo_day = period_for(
        utc.with_ymd_and_hms(2018, 11, 4, 12, 0, 0)
            .single()
            .expect("valid instant"),
        AiResetPeriod::Daily,
        "America/Sao_Paulo",
    )
    .expect("gap midnight");
    assert_eq!(
        sao_paulo_day.0,
        utc.with_ymd_and_hms(2018, 11, 4, 3, 0, 0)
            .single()
            .unwrap_or(sao_paulo_day.0)
    );
    assert_eq!(
        sao_paulo_day.1,
        utc.with_ymd_and_hms(2018, 11, 5, 2, 0, 0)
            .single()
            .unwrap_or(sao_paulo_day.1)
    );
    assert!(sao_paulo_day.1 > sao_paulo_day.0);

    // America/Havana repeats 2020-11-01 00:00; earliest occurrence is chosen.
    let havana_day = period_for(
        utc.with_ymd_and_hms(2020, 11, 1, 12, 0, 0)
            .single()
            .expect("valid instant"),
        AiResetPeriod::Daily,
        "America/Havana",
    )
    .expect("fold midnight");
    assert_eq!(
        havana_day.0,
        utc.with_ymd_and_hms(2020, 11, 1, 4, 0, 0)
            .single()
            .unwrap_or(havana_day.0)
    );
    assert_eq!(
        havana_day.1,
        utc.with_ymd_and_hms(2020, 11, 2, 5, 0, 0)
            .single()
            .unwrap_or(havana_day.1)
    );
    assert_eq!(havana_day.1 - havana_day.0, chrono::Duration::hours(25));
}

#[test]
fn ledger_topup_and_expiry_invariants_remain_enforced() {
    let policy = include_str!("policy.rs");
    assert!(policy.contains("MAX_EXPIRY_DAYS"));
    assert!(policy.contains("checked_add_signed"));

    let ledger = include_str!("store_ledger.rs");
    assert!(ledger.contains("existing.reserved_units != req.requested_units"));
    assert!(ledger.contains("AiSubscriptionStatus::Active"));
    assert!(ledger.contains("allocation_order"));
    assert!(ledger.contains("status = 'active'"));

    let settlement = include_str!("store_settlement.rs");
    assert!(settlement.contains("ORDER BY allocation_order ASC, id ASC"));
    assert!(settlement.contains("status IN ('active', 'expired')"));
    assert!(settlement.contains("state = 'released'"));

    let subscriptions = include_str!("store_subscriptions.rs");
    assert!(subscriptions.contains("billable_source_type = 'provider_paid'"));
    assert!(subscriptions.contains("total_units = total_units - remaining_units"));
    assert!(subscriptions.contains("remaining_units = 0"));
    let hard_cap_bindings = subscriptions.matches("billable_source_type = 'provider_paid'").count();
    assert!(hard_cap_bindings >= 1);

    let summary = include_str!("store_summary.rs");
    assert!(summary.contains("billable_source_type = 'provider_paid'"));
    assert!(summary.contains("source_timestamp >= $2 AND source_timestamp < $3"));

    let topup = include_str!("store_topup.rs");
    assert!(topup.contains("existing.pack_id != payment.pack_id"));
    assert!(topup.contains("adjustment_replay_matches"));
    assert!(topup.contains("FROM ai_topup_settlements WHERE id = $1 FOR UPDATE"));
    assert!(topup.contains("WHERE id = $1 AND bucket_id = $2"));
    assert!(topup.contains("adjustment currency must match the credit bucket"));

    let offers = include_str!("store_offers.rs");
    assert!(offers.contains("pub fn offer_provider_branch"));
}
