//! Deterministic, idempotent partner quota fixtures (#4655).
//!
//! Every identifier is fixed and every row is scoped to a provider
//! organization/branch and customer organization/branch. Seeding the same
//! fixture twice publishes no duplicate revisions and creates no duplicate
//! contract pins.

use chrono::{DateTime, TimeZone, Utc};
use uuid::Uuid;

use super::registry::PartnerPlanRegistry;
use super::resolver::{ContractQuotaInput, ContractQuotaScope, PinOutcome, QuotaResolutionRequest};
use super::snapshot::build_offer_snapshot;
use super::types::{
    OfferRevisionQuotaSnapshot, PartnerQuotaError, QuotaPolicy, ResetPeriod, ResetSchedule,
};

const GIB: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerQuotaFixture {
    pub provider_a_org_id: Uuid,
    pub provider_a_branch_id: Uuid,
    pub provider_b_org_id: Uuid,
    pub provider_b_branch_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub offer_a_id: Uuid,
    pub offer_b_id: Uuid,
    pub contract_a_id: Uuid,
    pub contract_b_id: Uuid,
    pub now: DateTime<Utc>,
}

impl PartnerQuotaFixture {
    pub fn deterministic() -> Self {
        let now = Utc
            .with_ymd_and_hms(2026, 12, 20, 12, 0, 0)
            .single()
            .unwrap_or(DateTime::<Utc>::UNIX_EPOCH);
        Self {
            provider_a_org_id: Uuid::from_u128(0x4655_0001),
            provider_a_branch_id: Uuid::from_u128(0x4655_0011),
            provider_b_org_id: Uuid::from_u128(0x4655_0002),
            provider_b_branch_id: Uuid::from_u128(0x4655_0012),
            customer_org_id: Uuid::from_u128(0x4655_0100),
            customer_branch_id: Uuid::from_u128(0x4655_0111),
            offer_a_id: Uuid::from_u128(0x4655_0201),
            offer_b_id: Uuid::from_u128(0x4655_0202),
            contract_a_id: Uuid::from_u128(0x4655_0301),
            contract_b_id: Uuid::from_u128(0x4655_0302),
            now,
        }
    }

    pub fn contract_a_scope(&self) -> ContractQuotaScope {
        ContractQuotaScope {
            contract_id: self.contract_a_id,
            provider_org_id: self.provider_a_org_id,
            provider_branch_id: self.provider_a_branch_id,
            customer_org_id: self.customer_org_id,
            customer_branch_id: Some(self.customer_branch_id),
        }
    }

    pub fn contract_b_scope(&self) -> ContractQuotaScope {
        ContractQuotaScope {
            contract_id: self.contract_b_id,
            provider_org_id: self.provider_b_org_id,
            provider_branch_id: self.provider_b_branch_id,
            customer_org_id: self.customer_org_id,
            customer_branch_id: Some(self.customer_branch_id),
        }
    }

    pub fn contract_b_request(&self, snapshot: Option<OfferRevisionQuotaSnapshot>) -> QuotaResolutionRequest {
        QuotaResolutionRequest {
            customer_org_id: self.customer_org_id,
            customer_branch_id: Some(self.customer_branch_id),
            provider_org_id: Some(self.provider_b_org_id),
            platform_plan_id: None,
            contract: Some(ContractQuotaInput {
                contract_id: self.contract_b_id,
                provider_org_id: Some(self.provider_b_org_id),
                provider_branch_id: Some(self.provider_b_branch_id),
                customer_org_id: self.customer_org_id,
                customer_branch_id: Some(self.customer_branch_id),
                plan_key: snapshot.as_ref().map(|value| {
                    super::types::encode_partner_plan_key(value.offer_id, value.offer_revision)
                }),
                pinned_snapshot: snapshot,
                offer_reference: None,
            }),
        }
    }

    pub fn contract_a_request(&self, snapshot: Option<OfferRevisionQuotaSnapshot>) -> QuotaResolutionRequest {
        QuotaResolutionRequest {
            customer_org_id: self.customer_org_id,
            customer_branch_id: Some(self.customer_branch_id),
            provider_org_id: Some(self.provider_a_org_id),
            platform_plan_id: None,
            contract: Some(ContractQuotaInput {
                contract_id: self.contract_a_id,
                provider_org_id: Some(self.provider_a_org_id),
                provider_branch_id: Some(self.provider_a_branch_id),
                customer_org_id: self.customer_org_id,
                customer_branch_id: Some(self.customer_branch_id),
                plan_key: snapshot.as_ref().map(|value| {
                    super::types::encode_partner_plan_key(value.offer_id, value.offer_revision)
                }),
                pinned_snapshot: snapshot,
                offer_reference: None,
            }),
        }
    }
}

fn base_reset() -> ResetSchedule {
    ResetSchedule {
        period: ResetPeriod::Daily,
        timezone: "UTC".to_string(),
    }
}

/// Partner A's "growth" plan: bounded limits inside the platform ceilings.
pub fn fixture_policy_a() -> QuotaPolicy {
    QuotaPolicy {
        schema_version: super::types::PARTNER_QUOTA_SCHEMA_VERSION,
        storage_bytes: crate::LimitValue::Limited(5 * GIB),
        bots: crate::LimitValue::Limited(5),
        users: crate::LimitValue::Limited(5),
        apps: crate::LimitValue::Limited(5),
        kb_documents: crate::LimitValue::Limited(50),
        messages_per_day: crate::LimitValue::Limited(200),
        api_calls_per_day: crate::LimitValue::Limited(2_000),
        emails_per_day: crate::LimitValue::Limited(100),
        builds_per_day: crate::LimitValue::Limited(20),
        uploads_per_hour: crate::LimitValue::Limited(30),
        llm_tokens_per_day: crate::LimitValue::Limited(100_000),
        llm_tokens_per_month: crate::LimitValue::Limited(2_000_000),
        llm_spend_micros_per_day: crate::LimitValue::Limited(1_000_000),
        llm_spend_micros_per_month: crate::LimitValue::Limited(10_000_000),
        throughput_per_minute: crate::LimitValue::Limited(120),
        concurrency: crate::LimitValue::Limited(5),
        reset: base_reset(),
    }
}

/// Partner B offers the same tier with different limits.
pub fn fixture_policy_b() -> QuotaPolicy {
    QuotaPolicy {
        schema_version: super::types::PARTNER_QUOTA_SCHEMA_VERSION,
        storage_bytes: crate::LimitValue::Limited(10 * GIB),
        bots: crate::LimitValue::Limited(8),
        users: crate::LimitValue::Limited(10),
        apps: crate::LimitValue::Limited(8),
        kb_documents: crate::LimitValue::Limited(100),
        messages_per_day: crate::LimitValue::Limited(400),
        api_calls_per_day: crate::LimitValue::Limited(4_000),
        emails_per_day: crate::LimitValue::Limited(200),
        builds_per_day: crate::LimitValue::Limited(40),
        uploads_per_hour: crate::LimitValue::Limited(60),
        llm_tokens_per_day: crate::LimitValue::Limited(200_000),
        llm_tokens_per_month: crate::LimitValue::Limited(4_000_000),
        llm_spend_micros_per_day: crate::LimitValue::Limited(2_000_000),
        llm_spend_micros_per_month: crate::LimitValue::Limited(20_000_000),
        throughput_per_minute: crate::LimitValue::Limited(240),
        concurrency: crate::LimitValue::Limited(8),
        reset: ResetSchedule {
            period: ResetPeriod::Daily,
            timezone: "America/Sao_Paulo".to_string(),
        },
    }
}

/// A policy that exceeds the default platform safety ceilings.
pub fn fixture_policy_over_ceiling() -> QuotaPolicy {
    let mut policy = fixture_policy_b();
    policy.bots = crate::LimitValue::Limited(20_000);
    policy.concurrency = crate::LimitValue::Limited(5_000);
    policy
}

pub fn fixture_offer_snapshot(
    fixture: &PartnerQuotaFixture,
    provider: char,
    offer_id: Uuid,
    plan: &str,
    revision: u64,
    policy: QuotaPolicy,
) -> Result<OfferRevisionQuotaSnapshot, PartnerQuotaError> {
    let (provider_org_id, provider_branch_id) = match provider {
        'a' => (fixture.provider_a_org_id, fixture.provider_a_branch_id),
        'b' => (fixture.provider_b_org_id, fixture.provider_b_branch_id),
        _ => {
            return Err(PartnerQuotaError::InvalidProviderScope(format!(
                "unknown fixture provider '{provider}'"
            )))
        }
    };
    build_offer_snapshot(
        provider_org_id,
        provider_branch_id,
        offer_id,
        revision,
        plan,
        policy,
        None,
        Some(fixture.now),
    )
}

pub fn fixture_contract_a_snapshot(
    fixture: &PartnerQuotaFixture,
) -> Result<OfferRevisionQuotaSnapshot, PartnerQuotaError> {
    fixture_offer_snapshot(
        fixture,
        'a',
        fixture.offer_a_id,
        "growth",
        1,
        fixture_policy_a(),
    )
}

pub fn fixture_contract_b_snapshot(
    fixture: &PartnerQuotaFixture,
) -> Result<OfferRevisionQuotaSnapshot, PartnerQuotaError> {
    fixture_offer_snapshot(
        fixture,
        'b',
        fixture.offer_b_id,
        "growth",
        1,
        fixture_policy_b(),
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartnerFixtureSeedReport {
    pub revisions_published: usize,
    pub revisions_skipped: usize,
    pub pins_created: usize,
    pub pins_skipped: usize,
}

/// Seed both provider fixtures into an in-memory registry idempotently.
///
/// Each revision is scoped to its provider organization/branch and each pin
/// is scoped to the customer organization/branch.
pub fn seed_partner_quota_fixture(
    registry: &mut PartnerPlanRegistry,
    fixture: &PartnerQuotaFixture,
) -> Result<PartnerFixtureSeedReport, PartnerQuotaError> {
    let mut report = PartnerFixtureSeedReport::default();
    let snapshots = [
        fixture_contract_a_snapshot(fixture)?,
        fixture_contract_b_snapshot(fixture)?,
    ];
    for snapshot in &snapshots {
        if registry.publish_revision(snapshot.clone())? {
            report.revisions_published += 1;
        } else {
            report.revisions_skipped += 1;
        }
    }
    let scopes = [fixture.contract_a_scope(), fixture.contract_b_scope()];
    for (scope, snapshot) in scopes.iter().zip(snapshots.iter()) {
        match registry.pin_contract_snapshot(scope, snapshot)? {
            PinOutcome::Pinned => report.pins_created += 1,
            PinOutcome::AlreadyPinned => report.pins_skipped += 1,
        }
    }
    Ok(report)
}
