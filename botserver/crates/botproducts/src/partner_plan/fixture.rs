//! Deterministic, tenant/branch-scoped Products partner-plan fixtures (#4655).

use botbilling::commerce::{
    BillingPeriod, FulfillmentMode, PublishedOfferRevision, TrialPolicy,
};
use botbilling::partner_quota::{fixture_policy_a, PartnerQuotaFixture};
use bigdecimal::BigDecimal;
use uuid::Uuid;

use super::binding::{attach_partner_quota_policy, PartnerCommerceOfferRevision};

pub const PARTNER_COMMERCE_PLAN: &str = "growth";

/// Deterministic published commerce offer revision bound to the provider A
/// fixture organization/branch. Seeding or attaching it twice yields the same
/// snapshot hash and does not mutate the revision.
pub fn partner_commerce_offer_revision_fixture() -> PublishedOfferRevision {
    let fixture = PartnerQuotaFixture::deterministic();
    PublishedOfferRevision {
        id: Uuid::from_u128(0x4655_0401),
        offer_id: fixture.offer_a_id,
        seller_branch_id: fixture.provider_a_branch_id,
        offer_code: "growth-offer".to_string(),
        revision: 1,
        published_at: fixture.now,
        public_name: "Partner Growth".to_string(),
        public_benefits: vec!["Partner plan".to_string()],
        sku: PARTNER_COMMERCE_PLAN.to_string(),
        product_id: Uuid::from_u128(0x4655_0501),
        price_list_id: Uuid::from_u128(0x4655_0502),
        price_list_item_id: Uuid::from_u128(0x4655_0503),
        entitlement_plan: PARTNER_COMMERCE_PLAN.to_string(),
        period: BillingPeriod::Monthly,
        currency: "USD".to_string(),
        unit_price: Some(BigDecimal::from(0)),
        min_quantity: 1,
        effective_from: fixture.now,
        effective_until: None,
        trial: TrialPolicy::default(),
        included_allowances: vec!["5 bots".to_string()],
        allowed_addons: Vec::new(),
        fulfillment_mode: FulfillmentMode::Provisioned,
        tax_rate: BigDecimal::from(0),
        tax_basis: "exclusive".to_string(),
        customer_group: None,
        priority: 0,
        price_list_valid_from: None,
        price_list_valid_until: None,
        product_active: true,
        price_list_active: true,
    }
}

pub fn partner_commerce_offer_fixture(
) -> Result<PartnerCommerceOfferRevision, botbilling::partner_quota::PartnerQuotaError> {
    let fixture = PartnerQuotaFixture::deterministic();
    let revision = partner_commerce_offer_revision_fixture();
    attach_partner_quota_policy(
        &revision,
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        fixture_policy_a(),
        None,
    )
}
