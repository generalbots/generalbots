//! Unscoped-to-scoped partner quota resolution (#4655).
//!
//! Precedence for an organization/branch request:
//! 1. active customer contract with a pinned offer-revision snapshot;
//! 2. contract offer reference resolved from the immutable partner registry;
//! 3. platform catalog plan (`free`, `shared`, `private-cloud`).
//!
//! Unknown or ambiguous plans fail closed, cross-provider/cross-branch policy
//! use is refused, and resolved partner policies are clamped to the effective
//! platform ceiling tier.

use crate::{LimitValue, UsageMetric};
use uuid::Uuid;

use super::ceilings::enforce_partner_policy;
use super::snapshot::policy_sha256;
use super::types::{
    encode_partner_plan_key, OfferRevisionQuotaSnapshot, PartnerQuotaError, QuotaPolicy,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinOutcome {
    Pinned,
    AlreadyPinned,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractQuotaScope {
    pub contract_id: Uuid,
    pub provider_org_id: Uuid,
    pub provider_branch_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferRevisionReference {
    pub provider_org_id: Uuid,
    pub provider_branch_id: Option<Uuid>,
    pub offer_id: Uuid,
    pub plan: String,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractQuotaInput {
    pub contract_id: Uuid,
    pub provider_org_id: Option<Uuid>,
    pub provider_branch_id: Option<Uuid>,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Option<Uuid>,
    pub plan_key: Option<String>,
    pub pinned_snapshot: Option<OfferRevisionQuotaSnapshot>,
    pub offer_reference: Option<OfferRevisionReference>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaResolutionRequest {
    pub customer_org_id: Uuid,
    pub customer_branch_id: Option<Uuid>,
    pub provider_org_id: Option<Uuid>,
    pub platform_plan_id: Option<String>,
    pub contract: Option<ContractQuotaInput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaPolicySource {
    ActiveContractPinned,
    PinnedOfferRevision,
    PlatformDefaultPlan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedQuotaPolicy {
    pub plan_id: String,
    pub source: QuotaPolicySource,
    pub policy: QuotaPolicy,
    pub provider_org_id: Option<Uuid>,
    pub provider_branch_id: Option<Uuid>,
    pub offer_id: Option<Uuid>,
    pub offer_revision: Option<u64>,
    pub policy_sha256: Option<String>,
}

impl ResolvedQuotaPolicy {
    pub fn to_quota_limits(&self) -> crate::quotas::QuotaLimits {
        self.policy.to_quota_limits()
    }

    pub fn limits(&self) -> crate::quotas::QuotaLimits {
        self.to_quota_limits()
    }

    pub fn limit_for_metric(&self, metric: UsageMetric) -> LimitValue {
        self.policy.limit_for_metric(metric)
    }

    pub fn llm_allowance(&self) -> crate::llm_budget::LlmAllowance {
        crate::llm_budget::LlmAllowance {
            tokens_per_day: self.policy.llm_tokens_per_day,
            tokens_per_month: self.policy.llm_tokens_per_month,
            spend_micros_per_day: self.policy.llm_spend_micros_per_day,
            spend_micros_per_month: self.policy.llm_spend_micros_per_month,
        }
    }

    pub fn storage_limit(&self) -> LimitValue {
        self.policy.storage_bytes
    }
}

pub(super) fn validate_snapshot(snapshot: &OfferRevisionQuotaSnapshot) -> Result<(), PartnerQuotaError> {
    snapshot.validate_shape()?;
    let computed = policy_sha256(&snapshot.policy)?;
    if computed != snapshot.policy_sha256 {
        return Err(PartnerQuotaError::SnapshotHashMismatch);
    }
    enforce_partner_policy(&snapshot.policy, snapshot.operator_override.as_ref())?;
    Ok(())
}

pub(super) fn check_snapshot_scope(
    snapshot: &OfferRevisionQuotaSnapshot,
    request_provider_org_id: Option<Uuid>,
    contract_provider_org_id: Option<Uuid>,
    contract_provider_branch_id: Option<Uuid>,
) -> Result<(), PartnerQuotaError> {
    if let Some(expected) = request_provider_org_id {
        if expected != snapshot.provider_org_id {
            return Err(PartnerQuotaError::CrossProviderPolicy {
                expected,
                actual: snapshot.provider_org_id,
            });
        }
    }
    if let Some(expected) = contract_provider_org_id {
        if expected != snapshot.provider_org_id {
            return Err(PartnerQuotaError::CrossProviderPolicy {
                expected,
                actual: snapshot.provider_org_id,
            });
        }
    }
    if let Some(expected) = contract_provider_branch_id {
        if expected != snapshot.provider_branch_id {
            return Err(PartnerQuotaError::CrossBranchPolicy {
                expected,
                actual: snapshot.provider_branch_id,
            });
        }
    }
    Ok(())
}

pub(super) fn resolved_from_snapshot(
    snapshot: &OfferRevisionQuotaSnapshot,
    source: QuotaPolicySource,
) -> Result<ResolvedQuotaPolicy, PartnerQuotaError> {
    validate_snapshot(snapshot)?;
    let policy = enforce_partner_policy(&snapshot.policy, snapshot.operator_override.as_ref())?;
    Ok(ResolvedQuotaPolicy {
        plan_id: encode_partner_plan_key(snapshot.offer_id, snapshot.offer_revision),
        source,
        policy,
        provider_org_id: Some(snapshot.provider_org_id),
        provider_branch_id: Some(snapshot.provider_branch_id),
        offer_id: Some(snapshot.offer_id),
        offer_revision: Some(snapshot.offer_revision),
        policy_sha256: Some(snapshot.policy_sha256.clone()),
    })
}

/// Resolve a platform catalog plan through the same structured policy shape.
pub fn resolve_platform_policy(
    plan_id: &str,
) -> Result<(String, QuotaPolicy), PartnerQuotaError> {
    let key = crate::plans::canonical_plan_id(plan_id)
        .ok_or_else(|| PartnerQuotaError::UnknownPlan(plan_id.to_string()))?
        .to_string();
    let config = crate::default_product_config();
    let plan = config
        .plans
        .get(&key)
        .ok_or_else(|| PartnerQuotaError::UnknownPlan(plan_id.to_string()))?;
    Ok((key, QuotaPolicy::from_plan_limits(&plan.limits)))
}

