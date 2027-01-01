use super::*;
use std::sync::Arc;
use tokio::sync::Mutex;

#[test]
fn free_plan_has_explicit_bounded_llm_allowance() {
    let (key, allowance) = LlmAllowance::for_plan(Some("free"));
    assert_eq!(key, "free");
    assert_eq!(allowance.tokens_per_day, crate::LimitValue::Limited(FREE_LLM_TOKENS_PER_DAY));
    assert_eq!(allowance.tokens_per_month, crate::LimitValue::Limited(FREE_LLM_TOKENS_PER_MONTH));
    assert_eq!(
        allowance.spend_micros_per_day,
        crate::LimitValue::Limited(FREE_LLM_SPEND_MICROS_PER_DAY)
    );
    assert_eq!(
        allowance.spend_micros_per_month,
        crate::LimitValue::Limited(FREE_LLM_SPEND_MICROS_PER_MONTH)
    );
}

#[test]
fn standard_and_private_policies_are_explicit() {
    let (standard_key, standard) = LlmAllowance::for_plan(Some("Standard"));
    assert_eq!(standard_key, "shared");
    assert_eq!(
        standard.tokens_per_day,
        crate::LimitValue::Limited(STANDARD_LLM_TOKENS_PER_DAY)
    );
    assert_eq!(
        standard.spend_micros_per_month,
        crate::LimitValue::Limited(STANDARD_LLM_SPEND_MICROS_PER_MONTH)
    );

    let (private_key, private) = LlmAllowance::for_plan(Some("private-cloud"));
    assert_eq!(private_key, "private-cloud");
    assert!(private.tokens_per_day.is_unlimited());
    assert!(private.spend_micros_per_month.is_unlimited());

    // Unknown plans fail closed to Free.
    let (unknown_key, unknown) = LlmAllowance::for_plan(Some("unknown-tier"));
    assert_eq!(unknown_key, "free");
    assert_eq!(unknown.tokens_per_day, crate::LimitValue::Limited(FREE_LLM_TOKENS_PER_DAY));
}

#[test]
fn pinned_partner_llm_limits_override_platform_catalog_allowance() {
    let fx = crate::partner_quota::PartnerQuotaFixture::deterministic();
    let mut registry = crate::partner_quota::PartnerPlanRegistry::new();
    crate::partner_quota::seed_partner_quota_fixture(&mut registry, &fx).expect("fixture seeds");
    let resolved = registry
        .resolve(&fx.contract_a_request(None))
        .expect("pinned partner contract resolves");
    let allowance = resolved.llm_allowance();
    // 100k/day is below Standard's 200k/day but above Free's 50k/day.
    assert_eq!(allowance.tokens_per_day, crate::LimitValue::Limited(100_000));
    assert_eq!(
        allowance.spend_micros_per_month,
        crate::LimitValue::Limited(10_000_000)
    );
    let mut state = LlmBudgetSnapshot::default();
    state
        .reserve(&allowance, &resolved.plan_id, 100_000, 1_000_000)
        .expect("exact pinned cap is allowed");
    let err = state
        .reserve(&allowance, &resolved.plan_id, 1, 0)
        .expect_err("pinned partner cap refuses the next turn");
    match err {
        LlmBudgetError::Exceeded {
            plan_id,
            window,
            metric,
            limit,
            ..
        } => {
            assert_eq!(plan_id, resolved.plan_id);
            assert_eq!(window, LlmBudgetWindow::Day);
            assert_eq!(metric, LlmBudgetMetric::Tokens);
            assert_eq!(limit, 100_000);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn byok_and_user_subscription_do_not_consume_platform_allowance() {
    assert_eq!(classify_llm_billing_mode(true, false), LlmBillingMode::Byok);
    assert_eq!(
        classify_llm_billing_mode(false, true),
        LlmBillingMode::UserSubscription
    );
    assert_eq!(
        classify_llm_billing_mode(false, false),
        LlmBillingMode::Platform
    );
    assert!(!LlmBillingMode::Byok.consumes_platform_allowance());
    assert!(!LlmBillingMode::UserSubscription.consumes_platform_allowance());
    assert!(LlmBillingMode::Platform.consumes_platform_allowance());
}

#[test]
fn free_cap_refuses_the_turn_after_the_limit_is_reached() {
    let (_, allowance) = LlmAllowance::for_plan(Some("free"));
    let mut state = LlmBudgetSnapshot::default();
    state
        .reserve(&allowance, "free", FREE_LLM_TOKENS_PER_DAY, 0)
        .expect("exact cap is allowed once");
    let err = state
        .reserve(&allowance, "free", 1, 0)
        .expect_err("next turn is refused");
    match err {
        LlmBudgetError::Exceeded {
            window,
            metric,
            requested,
            limit,
            ..
        } => {
            assert_eq!(window, LlmBudgetWindow::Day);
            assert_eq!(metric, LlmBudgetMetric::Tokens);
            assert_eq!(requested, 1);
            assert_eq!(limit, FREE_LLM_TOKENS_PER_DAY);
        }
        other => panic!("unexpected error: {other:?}"),
    }
    // Settlement releases the unused reservation and records real usage.
    state.settle(FREE_LLM_TOKENS_PER_DAY, 0, 1_000, 0);
    assert_eq!(state.tokens_reserved_day, 0);
    assert_eq!(state.tokens_used_day, 1_000);
    assert_eq!(state.tokens_used_month, 1_000);
}

#[test]
fn standard_is_bounded_and_private_unlimited_policy_never_blocks() {
    let (_, standard) = LlmAllowance::for_plan(Some("shared"));
    let mut standard_state = LlmBudgetSnapshot::default();
    assert!(standard_state
        .reserve(&standard, "shared", STANDARD_LLM_TOKENS_PER_DAY, 1_000)
        .is_ok());
    assert!(matches!(
        standard_state.reserve(&standard, "shared", 1, 0),
        Err(LlmBudgetError::Exceeded { .. })
    ));
    let (_, private) = LlmAllowance::for_plan(Some("private-cloud"));
    let mut private_state = LlmBudgetSnapshot::default();
    assert!(private_state
        .reserve(&private, "private-cloud", 10_000_000, 10_000_000)
        .is_ok());
}

#[test]
fn spend_cap_blocks_even_when_tokens_remain() {
    let (_, allowance) = LlmAllowance::for_plan(Some("free"));
    let mut state = LlmBudgetSnapshot::default();
    let err = state
        .reserve(&allowance, "free", 1, FREE_LLM_SPEND_MICROS_PER_DAY + 1)
        .expect_err("spend cap must refuse");
    assert!(matches!(
        err,
        LlmBudgetError::Exceeded {
            metric: LlmBudgetMetric::SpendMicros,
            window: LlmBudgetWindow::Day,
            ..
        }
    ));
}

#[tokio::test]
async fn concurrent_reservations_cannot_bypass_the_free_cap() {
    let (_, allowance) = LlmAllowance::for_plan(Some("free"));
    let state = Arc::new(Mutex::new(LlmBudgetSnapshot::default()));
    let each = 1_000u64;
    let callers = 200usize;
    let mut handles = Vec::with_capacity(callers);
    for _ in 0..callers {
        let state = Arc::clone(&state);
        handles.push(tokio::spawn(async move {
            state.lock().await.reserve(&allowance, "free", each, 0).is_ok()
        }));
    }
    let mut admitted = 0usize;
    for handle in handles {
        if handle.await.unwrap_or(false) {
            admitted += 1;
        }
    }
    let expected = (FREE_LLM_TOKENS_PER_DAY / each) as usize;
    assert_eq!(admitted, expected);
    let state = state.lock().await;
    assert_eq!(state.tokens_reserved_day, FREE_LLM_TOKENS_PER_DAY);
}

#[test]
fn alert_thresholds_cover_runaway_spend() {
    assert_eq!(llm_alert_severity(79, 100), None);
    assert_eq!(llm_alert_severity(80, 100), Some("warning"));
    assert_eq!(llm_alert_severity(95, 100), Some("critical"));
    assert_eq!(llm_alert_severity(100, 100), Some("exceeded"));
    assert_eq!(llm_alert_severity(1, 0), None);
}

#[test]
fn migration_declares_durable_org_bot_day_month_ledger() {
    let sql = include_str!("../../../../migrations/7.0.1-llm-budget/up.sql");
    for token in [
        "CREATE TABLE IF NOT EXISTS llm_budget_accounts",
        "CREATE TABLE IF NOT EXISTS llm_budget_reservations",
        "operation_id VARCHAR(128) NOT NULL UNIQUE",
        "bot_id UUID NOT NULL",
        "usage_day DATE NOT NULL",
        "usage_month DATE NOT NULL",
        "tokens_reserved_day",
        "tokens_used_month",
        "spend_micros_reserved_month",
    ] {
        assert!(sql.contains(token), "migration missing {token}");
    }
}
