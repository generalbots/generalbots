//! One-time seed of a legacy seller's draft offers from the default plan
//! configuration. Seeding is idempotent per seller; callers record that the
//! seller was seeded so a later edit is never overwritten.

use super::money::from_minor_units;
use super::offer::{BillingPeriod, FulfillmentMode, TrialPolicy};
use bigdecimal::BigDecimal;

#[derive(Debug, Clone, PartialEq)]
pub struct LegacyOfferSeed {
    pub offer_code: String,
    pub public_name: String,
    pub public_benefits: Vec<String>,
    pub sku: String,
    pub entitlement_plan: String,
    pub period: BillingPeriod,
    pub currency: String,
    pub unit_price: BigDecimal,
    pub trial: TrialPolicy,
    pub included_allowances: Vec<String>,
    pub allowed_addons: Vec<String>,
    pub fulfillment_mode: FulfillmentMode,
    pub tax_basis: String,
}

/// Seeds are derived from `default_product_config()`: only paid fixed-price
/// plans become drafts; free/custom plans are not sellable offers.
pub fn legacy_offer_seeds() -> Vec<LegacyOfferSeed> {
    let config = crate::default_product_config();
    let mut seeds = Vec::new();
    for (code, plan) in config.plans {
        let (amount_minor, currency, period) = match &plan.price {
            crate::PlanPrice::Fixed {
                amount,
                currency,
                period,
            } => {
                let Ok(amount_minor) = i64::try_from(*amount) else {
                    continue;
                };
                let period = match period {
                    crate::BillingPeriod::Monthly => BillingPeriod::Monthly,
                    crate::BillingPeriod::Yearly => BillingPeriod::Yearly,
                };
                (amount_minor, currency.clone(), period)
            }
            crate::PlanPrice::Free | crate::PlanPrice::Custom => continue,
        };
        let Ok(unit_price) = from_minor_units(amount_minor, &currency) else {
            continue;
        };
        seeds.push(LegacyOfferSeed {
            offer_code: code.clone(),
            public_name: plan.name.clone(),
            public_benefits: plan.features.clone(),
            sku: code.clone(),
            entitlement_plan: code,
            period,
            currency,
            unit_price,
            trial: TrialPolicy {
                days: plan.trial_days.unwrap_or(0),
                requires_payment_method: false,
            },
            included_allowances: Vec::new(),
            allowed_addons: Vec::new(),
            fulfillment_mode: FulfillmentMode::Provisioned,
            tax_basis: "exclusive".into(),
        });
    }
    seeds.sort_by(|a, b| a.offer_code.cmp(&b.offer_code));
    seeds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_seed_contains_shared_plan_price_and_trial() {
        let seeds = legacy_offer_seeds();
        let shared = seeds
            .iter()
            .find(|s| s.offer_code == "shared")
            .expect("shared seed");
        assert_eq!(shared.unit_price.to_string(), "3.99");
        assert_eq!(shared.currency, "usd");
        assert_eq!(shared.period, BillingPeriod::Monthly);
        assert_eq!(shared.trial.days, 14);
        assert!(!seeds.iter().any(|s| s.offer_code == "free"));
        assert!(!seeds.iter().any(|s| s.offer_code == "private-cloud"));
    }
}
