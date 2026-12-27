//! Bind a partner quota policy snapshot to a published commerce offer
//! revision (#4655).

use botbilling::commerce::PublishedOfferRevision;
use botbilling::partner_quota::{
    build_offer_snapshot, validate_offer_plan_slug, OfferRevisionQuotaSnapshot,
    OperatorOverride, PartnerQuotaError, QuotaPolicy,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Immutable commerce offer revision plus its structured partner quota policy.
///
/// The wrapper avoids changing the existing `PublishedOfferRevision` shape
/// while giving checkout/quote code the exact snapshot to pin on activation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartnerCommerceOfferRevision {
    pub seller_branch_id: Uuid,
    pub offer_id: Uuid,
    pub revision: u64,
    pub entitlement_plan: String,
    pub quota_snapshot: OfferRevisionQuotaSnapshot,
}

impl PartnerCommerceOfferRevision {
    pub fn policy(&self) -> &QuotaPolicy {
        &self.quota_snapshot.policy
    }

    pub fn policy_sha256(&self) -> &str {
        &self.quota_snapshot.policy_sha256
    }
}

/// Validate and attach a partner quota policy to an immutable commerce offer
/// revision. The seller branch must match the provider branch scope.
pub fn attach_partner_quota_policy(
    revision: &PublishedOfferRevision,
    provider_org_id: Uuid,
    provider_branch_id: Uuid,
    policy: QuotaPolicy,
    operator_override: Option<OperatorOverride>,
) -> Result<PartnerCommerceOfferRevision, PartnerQuotaError> {
    if provider_branch_id != revision.seller_branch_id {
        return Err(PartnerQuotaError::CrossBranchPolicy {
            expected: revision.seller_branch_id,
            actual: provider_branch_id,
        });
    }
    let plan = revision.entitlement_plan.trim().to_ascii_lowercase();
    validate_offer_plan_slug(&plan)?;
    let snapshot = build_offer_snapshot(
        provider_org_id,
        provider_branch_id,
        revision.offer_id,
        revision.revision,
        &plan,
        policy,
        operator_override,
        Some(revision.published_at),
    )?;
    Ok(PartnerCommerceOfferRevision {
        seller_branch_id: revision.seller_branch_id,
        offer_id: revision.offer_id,
        revision: revision.revision,
        entitlement_plan: plan,
        quota_snapshot: snapshot,
    })
}

/// Verify that a previously pinned partner snapshot still matches the exact
/// commerce offer revision the customer accepted.
pub fn validate_pinned_partner_snapshot(
    pinned: &OfferRevisionQuotaSnapshot,
    revision: &PublishedOfferRevision,
    provider_org_id: Uuid,
) -> Result<(), PartnerQuotaError> {
    if pinned.provider_org_id != provider_org_id {
        return Err(PartnerQuotaError::CrossProviderPolicy {
            expected: provider_org_id,
            actual: pinned.provider_org_id,
        });
    }
    if pinned.provider_branch_id != revision.seller_branch_id {
        return Err(PartnerQuotaError::CrossBranchPolicy {
            expected: revision.seller_branch_id,
            actual: pinned.provider_branch_id,
        });
    }
    if pinned.offer_id != revision.offer_id || pinned.offer_revision != revision.revision {
        return Err(PartnerQuotaError::AmbiguousPolicy(
            "pinned quota snapshot does not belong to the accepted offer revision".to_string(),
        ));
    }
    pinned.validate_shape()?;
    let computed = botbilling::partner_quota::policy_sha256(&pinned.policy)?;
    if computed != pinned.policy_sha256 {
        return Err(PartnerQuotaError::SnapshotHashMismatch);
    }
    Ok(())
}
