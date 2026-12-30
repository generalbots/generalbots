//! In-memory immutable partner offer-revision registry and contract pins (#4655).

use chrono::{DateTime, Utc};
use std::collections::HashMap;
use uuid::Uuid;

use super::ceilings::PlatformCeilings;
use super::resolver::*;
use super::snapshot::snapshot_from_requirements;
use super::types::*;

#[derive(Debug, Clone, Default)]
pub struct PartnerPlanRegistry {
    revisions: HashMap<(Uuid, Uuid, u64), OfferRevisionQuotaSnapshot>,
    by_plan_revision: HashMap<(Uuid, String, u64), Uuid>,
    pinned: HashMap<Uuid, (ContractQuotaScope, OfferRevisionQuotaSnapshot)>,
}

impl PartnerPlanRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Publish one immutable offer revision policy. Re-publishing the exact
    /// same snapshot is idempotent; changing an existing revision is refused.
    pub fn publish_revision(
        &mut self,
        snapshot: OfferRevisionQuotaSnapshot,
    ) -> Result<bool, PartnerQuotaError> {
        validate_snapshot(&snapshot)?;
        let key = (
            snapshot.provider_org_id,
            snapshot.offer_id,
            snapshot.offer_revision,
        );
        if let Some(existing) = self.revisions.get(&key) {
            if existing == &snapshot {
                return Ok(false);
            }
            return Err(PartnerQuotaError::OfferRevisionConflict {
                provider_org_id: snapshot.provider_org_id,
                offer_id: snapshot.offer_id,
                revision: snapshot.offer_revision,
            });
        }
        let plan_key = (
            snapshot.provider_org_id,
            snapshot.plan.clone(),
            snapshot.offer_revision,
        );
        if let Some(other) = self.by_plan_revision.get(&plan_key) {
            if *other != snapshot.offer_id {
                return Err(PartnerQuotaError::AmbiguousPolicy(format!(
                    "provider {} plan {} revision {} already maps to offer {}",
                    snapshot.provider_org_id, snapshot.plan, snapshot.offer_revision, other
                )));
            }
        }
        self.by_plan_revision.insert(plan_key, snapshot.offer_id);
        self.revisions.insert(key, snapshot);
        Ok(true)
    }

    pub fn revision(
        &self,
        provider_org_id: Uuid,
        offer_id: Uuid,
        revision: u64,
    ) -> Option<&OfferRevisionQuotaSnapshot> {
        self.revisions
            .get(&(provider_org_id, offer_id, revision))
    }

    pub fn revision_by_plan(
        &self,
        provider_org_id: Uuid,
        plan: &str,
        revision: u64,
    ) -> Option<&OfferRevisionQuotaSnapshot> {
        let offer_id = self
            .by_plan_revision
            .get(&(provider_org_id, plan.trim().to_string(), revision))?;
        self.revision(provider_org_id, *offer_id, revision)
    }

    /// Pin an offer revision snapshot to a customer contract. The offer must
    /// already be published for the same provider and branch; a contract can
    /// never be moved to a different pinned snapshot.
    pub fn pin_contract_snapshot(
        &mut self,
        contract: &ContractQuotaScope,
        snapshot: &OfferRevisionQuotaSnapshot,
    ) -> Result<PinOutcome, PartnerQuotaError> {
        validate_snapshot(snapshot)?;
        if contract.provider_org_id.is_nil() {
            return Err(PartnerQuotaError::ContractProviderMissing);
        }
        if contract.provider_org_id != snapshot.provider_org_id {
            return Err(PartnerQuotaError::CrossProviderPolicy {
                expected: contract.provider_org_id,
                actual: snapshot.provider_org_id,
            });
        }
        if contract.provider_branch_id != snapshot.provider_branch_id {
            return Err(PartnerQuotaError::CrossBranchPolicy {
                expected: contract.provider_branch_id,
                actual: snapshot.provider_branch_id,
            });
        }
        let published = self
            .revision(
                snapshot.provider_org_id,
                snapshot.offer_id,
                snapshot.offer_revision,
            )
            .ok_or(PartnerQuotaError::OfferRevisionNotFound {
                provider_org_id: snapshot.provider_org_id,
                offer_id: snapshot.offer_id,
                revision: snapshot.offer_revision,
            })?;
        if published != snapshot {
            return Err(PartnerQuotaError::OfferRevisionConflict {
                provider_org_id: snapshot.provider_org_id,
                offer_id: snapshot.offer_id,
                revision: snapshot.offer_revision,
            });
        }
        if let Some((owner, existing)) = self.pinned.get(&contract.contract_id) {
            if owner != contract {
                return Err(PartnerQuotaError::ContractScopeMismatch);
            }
            if existing == snapshot {
                return Ok(PinOutcome::AlreadyPinned);
            }
            return Err(PartnerQuotaError::PinnedSnapshotConflict(contract.contract_id));
        }
        self.pinned.insert(contract.contract_id, (contract.clone(), snapshot.clone()));
        Ok(PinOutcome::Pinned)
    }

    pub fn contract_snapshot(&self, contract_id: Uuid) -> Option<&OfferRevisionQuotaSnapshot> {
        self.pinned.get(&contract_id).map(|(_, snapshot)| snapshot)
    }

    pub fn resolve(
        &self,
        request: &QuotaResolutionRequest,
    ) -> Result<ResolvedQuotaPolicy, PartnerQuotaError> {
        let Some(contract) = &request.contract else {
            let plan_id = request
                .platform_plan_id
                .as_deref()
                .unwrap_or("free");
            let (key, policy) = resolve_platform_policy(plan_id)?;
            return Ok(ResolvedQuotaPolicy {
                plan_id: key,
                source: QuotaPolicySource::PlatformDefaultPlan,
                policy,
                provider_org_id: request.provider_org_id,
                provider_branch_id: None,
                offer_id: None,
                offer_revision: None,
                policy_sha256: None,
            });
        };

        if contract.customer_org_id != request.customer_org_id
            || (contract.customer_branch_id.is_some()
                && contract.customer_branch_id != request.customer_branch_id)
            || self.pinned.get(&contract.contract_id).is_some_and(|(owner, _)| {
                owner.customer_org_id != contract.customer_org_id
                    || owner.customer_branch_id != contract.customer_branch_id
            })
        {
            return Err(PartnerQuotaError::ContractScopeMismatch);
        }
        let pinned_registry = self.contract_snapshot(contract.contract_id).cloned();
        let pinned = match (&contract.pinned_snapshot, pinned_registry) {
            (Some(left), Some(right)) if left != &right => {
                return Err(PartnerQuotaError::AmbiguousPolicy(
                    "contract has two different pinned quota snapshots".to_string(),
                ));
            }
            (Some(left), _) => Some(left.clone()),
            (None, Some(right)) => Some(right),
            (None, None) => None,
        };

        if let Some(snapshot) = pinned {
            check_snapshot_scope(
                &snapshot,
                request.provider_org_id,
                contract.provider_org_id,
                contract.provider_branch_id,
            )?;
            if let Some(reference) = &contract.offer_reference {
                if reference.provider_org_id != snapshot.provider_org_id
                    || reference.offer_id != snapshot.offer_id
                    || reference.revision != snapshot.offer_revision
                {
                    return Err(PartnerQuotaError::AmbiguousPolicy(
                        "contract offer reference disagrees with its pinned snapshot".to_string(),
                    ));
                }
            }
            if let Some(plan_key) = contract.plan_key.as_deref() {
                if let Some((offer_id, revision)) = decode_partner_plan_key(plan_key) {
                    if offer_id != snapshot.offer_id || revision != snapshot.offer_revision {
                        return Err(PartnerQuotaError::AmbiguousPolicy(
                            "contract plan key disagrees with its pinned snapshot".to_string(),
                        ));
                    }
                }
            }
            return resolved_from_snapshot(&snapshot, QuotaPolicySource::ActiveContractPinned);
        }

        if let Some(reference) = &contract.offer_reference {
            if let Some(expected) = contract.provider_org_id {
                if expected != reference.provider_org_id {
                    return Err(PartnerQuotaError::CrossProviderPolicy {
                        expected,
                        actual: reference.provider_org_id,
                    });
                }
            } else {
                return Err(PartnerQuotaError::ContractProviderMissing);
            }
            let snapshot = self
                .revision(
                    reference.provider_org_id,
                    reference.offer_id,
                    reference.revision,
                )
                .ok_or(PartnerQuotaError::OfferRevisionNotFound {
                    provider_org_id: reference.provider_org_id,
                    offer_id: reference.offer_id,
                    revision: reference.revision,
                })?;
            check_snapshot_scope(
                snapshot,
                request.provider_org_id,
                contract.provider_org_id,
                contract.provider_branch_id.or(reference.provider_branch_id),
            )?;
            if !snapshot.plan.eq_ignore_ascii_case(reference.plan.trim()) {
                return Err(PartnerQuotaError::AmbiguousPolicy(
                    "offer reference plan disagrees with the published revision".to_string(),
                ));
            }
            return resolved_from_snapshot(snapshot, QuotaPolicySource::PinnedOfferRevision);
        }

        match contract.plan_key.as_deref() {
            Some(plan_key) if is_partner_plan_key(Some(plan_key)) => {
                Err(PartnerQuotaError::PinnedSnapshotMissing(contract.contract_id))
            }
            Some(plan_key) => {
                let (key, policy) = resolve_platform_policy(plan_key)?;
                Ok(ResolvedQuotaPolicy {
                    plan_id: key,
                    source: QuotaPolicySource::PlatformDefaultPlan,
                    policy,
                    provider_org_id: request.provider_org_id,
                    provider_branch_id: None,
                    offer_id: None,
                    offer_revision: None,
                    policy_sha256: None,
                })
            }
            None => Err(PartnerQuotaError::UnknownPlan(
                "contract has no plan_key".to_string(),
            )),
        }
    }

    /// Resolve one published offer revision directly (operator tooling and tests).
    pub fn snapshot_from_offer_requirements(
        &self,
        provider_org_id: Uuid,
        provider_branch_id: Uuid,
        offer_id: Uuid,
        plan: &str,
        revision: u64,
        published_at: Option<DateTime<Utc>>,
        requirements: &serde_json::Value,
    ) -> Result<Option<OfferRevisionQuotaSnapshot>, PartnerQuotaError> {
        snapshot_from_requirements(
            provider_org_id,
            provider_branch_id,
            offer_id,
            plan,
            revision,
            published_at,
            requirements,
        )
    }

    /// Convenience for tests/seed: publish then resolve a contract against it.
    pub fn resolve_with_ceilings(
        &self,
        request: &QuotaResolutionRequest,
        ceilings: &PlatformCeilings,
    ) -> Result<ResolvedQuotaPolicy, PartnerQuotaError> {
        let resolved = self.resolve(request)?;
        Ok(ResolvedQuotaPolicy {
            policy: ceilings.clamp_policy(&resolved.policy),
            ..resolved
        })
    }
}
