//! Quota and plan comparison policy for additional bot creation (#4232).

use super::types::{BotAllowance, PlanSummary, StandardComparison};
use botbilling::quotas::evaluate_bot_slots;
use botbilling::{default_product_config, BillingPeriod, LimitValue, PlanConfig, PlanPrice};

pub const FREE_PLAN_ID: &str = "free";
pub const STANDARD_PLAN_ID: &str = "shared";
pub const PRIVATE_PLAN_ID: &str = "private-cloud";

/// Resolve a contract through its explicit `plan_key`. Description and amount
/// parameters remain in the compatibility signature but are ignored; plan
/// identity cannot be spoofed or perturbed by free text or amounts.
pub fn plan_id_from_contract(
    plan_key: Option<&str>,
    _description: Option<&str>,
    _amount_minor: i64,
) -> Result<String, botbilling::entitlements::PlanIdentityError> {
    botbilling::entitlements::resolve_plan_key_for_contract(plan_key, None, 0)
}

/// Resolve a persisted recurring-subscription plan from its explicit key.
///
/// Free-text descriptions and amounts are ignored so they cannot spoof plan
/// identity; missing/unknown keys are rejected (fail closed).
pub fn plan_id_from_subscription(
    plan_key: Option<&str>,
) -> Result<String, botbilling::entitlements::PlanIdentityError> {
    botbilling::entitlements::resolve_plan_key_for_contract(plan_key, None, 0)
}

fn plan_config(plan_id: &str) -> Option<PlanConfig> {
    default_product_config().plans.get(plan_id).cloned()
}

pub fn plan_display_name(plan_id: &str) -> String {
    match plan_id {
        FREE_PLAN_ID => "Free".to_string(),
        STANDARD_PLAN_ID => "Standard".to_string(),
        PRIVATE_PLAN_ID => "Private Cloud".to_string(),
        other => plan_config(other)
            .map(|plan| plan.name)
            .unwrap_or_else(|| other.to_string()),
    }
}

pub fn plan_summary(plan_id: &str) -> PlanSummary {
    PlanSummary {
        id: plan_id.to_string(),
        display_name: plan_display_name(plan_id),
    }
}

pub fn bot_limit_for_plan(plan_id: &str) -> LimitValue {
    plan_config(plan_id)
        .map(|plan| plan.limits.bots)
        .unwrap_or(LimitValue::Limited(1))
}

/// Computes the allowance from committed bots plus pending reservations.
pub fn allowance_for(plan_id: &str, used: u64, pending: u64) -> BotAllowance {
    allowance_with_limit(plan_id, bot_limit_for_plan(plan_id), used, pending)
}

pub(super) fn allowance_with_limit(
    plan_id: &str,
    limit: LimitValue,
    used: u64,
    pending: u64,
) -> BotAllowance {
    let slots = evaluate_bot_slots(limit, used, pending);
    BotAllowance {
        plan_id: plan_id.to_string(),
        limit: slots.limit,
        used: slots.used,
        pending: slots.pending,
        remaining: slots.remaining,
        at_limit: slots.at_limit,
    }
}

fn billing_period_label(period: BillingPeriod) -> &'static str {
    match period {
        BillingPeriod::Monthly => "monthly",
        BillingPeriod::Yearly => "yearly",
    }
}

/// Eligible Standard comparison for a Free account at its bot limit. Paid and
/// Private plans never receive an upsell, and no automatic upgrade is implied.
pub fn standard_comparison_for(plan_id: &str) -> Option<StandardComparison> {
    if plan_id != FREE_PLAN_ID {
        return None;
    }
    let shared = plan_config(STANDARD_PLAN_ID)?;
    let (price_cents, currency, period) = match &shared.price {
        PlanPrice::Fixed {
            amount,
            currency,
            period,
        } => (*amount, currency.clone(), billing_period_label(*period).to_string()),
        PlanPrice::Free | PlanPrice::Custom => (0, "usd".to_string(), "monthly".to_string()),
    };
    let bots_limit = shared.limits.bots.value();
    let benefit = match bots_limit {
        Some(limit) => format!("Up to {limit} bots in the same workspace"),
        None => "More bots in the same workspace".to_string(),
    };
    Some(StandardComparison {
        plan_id: STANDARD_PLAN_ID.to_string(),
        display_name: "Standard".to_string(),
        bots_limit,
        price_cents,
        currency,
        period,
        benefit,
        compare_url: "/cloud/plans?plan=shared".to_string(),
        checkout_url: "/cloud/checkout?plan=shared".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot_create::types::BotCreateError;

    #[test]
    fn explicit_contract_plan_key_beats_description_and_amount() {
        assert_eq!(
            plan_id_from_contract(Some("free"), Some("Private Cloud"), 999),
            Ok("free".to_string())
        );
        assert_eq!(
            plan_id_from_contract(Some("shared"), Some("Free Plan"), 0),
            Ok("shared".to_string())
        );
        assert!(plan_id_from_contract(Some("enterprise"), None, 399).is_err());
        assert!(
            plan_id_from_contract(None, Some("Shared and Private"), 0).is_err()
        );
        assert!(plan_id_from_contract(None, Some("Free Plan"), 0).is_err());
        assert!(plan_id_from_contract(None, None, 399).is_err());
    }

    #[test]
    fn subscription_plan_identity_requires_explicit_key() {
        assert_eq!(plan_id_from_subscription(Some("free")), Ok("free".to_string()));
        assert_eq!(
            plan_id_from_subscription(Some("shared")),
            Ok("shared".to_string())
        );
        assert_eq!(plan_id_from_subscription(Some("Standard")), Ok("shared".to_string()));
        assert_eq!(
            plan_id_from_subscription(Some("private-cloud")),
            Ok("private-cloud".to_string())
        );
        assert!(plan_id_from_subscription(None).is_err());
        assert!(plan_id_from_subscription(Some("  ")).is_err());
        assert!(plan_id_from_subscription(Some("mystery-plan")).is_err());
        assert!(plan_id_from_subscription(Some("shared - 14 Day Trial")).is_err());
    }

    #[test]
    fn same_tier_uses_each_contracts_pinned_bot_limit() {
        use botbilling::partner_quota::{fixture_policy_a, fixture_policy_b};

        let full = allowance_with_limit("growth", fixture_policy_a().bots, 4, 1);
        let larger = allowance_with_limit("growth", fixture_policy_b().bots, 4, 1);
        assert!(full.at_limit);
        assert_eq!(full.remaining, Some(0));
        assert_eq!(larger.remaining, Some(3));
        assert!(!larger.at_limit);
    }

    #[test]
    fn free_plan_allows_one_bot_then_blocks() {
        let empty = allowance_for("free", 0, 0);
        assert_eq!(empty.limit, Some(1));
        assert_eq!(empty.remaining, Some(1));
        assert!(!empty.at_limit);

        let blocked = allowance_for("free", 1, 0);
        assert!(blocked.at_limit);
        assert_eq!(blocked.remaining, Some(0));

        let pending_block = allowance_for("free", 0, 1);
        assert!(pending_block.at_limit);
        assert_eq!(pending_block.pending, 1);
    }

    #[test]
    fn standard_plan_pools_five_bots_and_never_upsells_itself() {
        let allowance = allowance_for("shared", 4, 0);
        assert_eq!(allowance.limit, Some(5));
        assert_eq!(allowance.remaining, Some(1));
        assert!(!allowance.at_limit);
        assert!(standard_comparison_for("shared").is_none());
        assert!(standard_comparison_for("private-cloud").is_none());
    }

    #[test]
    fn free_limit_offers_eligible_standard_comparison_with_price_and_bots() {
        let comparison = standard_comparison_for("free").expect("eligible comparison");
        assert_eq!(comparison.plan_id, "shared");
        assert_eq!(comparison.display_name, "Standard");
        assert_eq!(comparison.bots_limit, Some(5));
        assert_eq!(comparison.price_cents, 399);
        assert_eq!(comparison.currency, "usd");
        assert!(comparison.benefit.contains("5"));
    }

    #[test]
    fn quota_error_carries_actual_limit_and_comparison() {
        let allowance = allowance_for("free", 1, 0);
        assert!(allowance.at_limit);
        let comparison = standard_comparison_for("free");
        let error = BotCreateError::QuotaExceeded {
            allowance: allowance.clone(),
            comparison,
        };
        let payload = error.payload();
        assert_eq!(payload["limit"], 1);
        assert_eq!(payload["allowance"]["plan_id"], "free");
        assert_eq!(payload["comparison"]["display_name"], "Standard");
    }
}
