//! Deterministic provider-side partner-plan fixtures (#4655).

use botbilling::partner_quota::{
    seed_partner_quota_fixture, PartnerFixtureSeedReport, PartnerPlanRegistry,
    PartnerQuotaFixture,
};

pub fn provider_partner_plan_fixture() -> PartnerQuotaFixture {
    PartnerQuotaFixture::deterministic()
}

pub fn seed_provider_partner_plan_registry(
    registry: &mut PartnerPlanRegistry,
) -> Result<PartnerFixtureSeedReport, String> {
    let fixture = provider_partner_plan_fixture();
    seed_partner_quota_fixture(registry, &fixture).map_err(|error| error.to_string())
}

pub fn seeded_provider_partner_plan_registry(
) -> Result<(PartnerPlanRegistry, PartnerQuotaFixture), String> {
    let fixture = provider_partner_plan_fixture();
    let mut registry = PartnerPlanRegistry::new();
    seed_partner_quota_fixture(&mut registry, &fixture).map_err(|error| error.to_string())?;
    Ok((registry, fixture))
}
