//! Partner offer-revision quota snapshot pinning on activation (#4655).

use botbilling::partner_quota::{
    contract_exists_for_customer, load_offer_revision_snapshot, pin_contract_snapshot,
    ContractQuotaScope, PartnerPlanRegistry, PinOutcome,
};
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use crate::partner_plan::publish::map_partner_quota_error;
use crate::provider_workspace::authz::{record_audit, AuditEntry};
use crate::provider_workspace::model::{ProviderActor, ProviderError};

/// Pin one accepted provider offer revision onto a customer contract.
///
/// The contract must belong to the customer organization/branch, the offer
/// revision must belong to the provider organization/branch, and the exact
/// immutable policy hash is copied into the contract's pinned snapshot.
pub fn pin_provider_offer_to_contract(
    conn: &mut PgConnection,
    actor: &ProviderActor,
    provider_org_id: Uuid,
    provider_branch_id: Uuid,
    customer_org_id: Uuid,
    customer_branch_id: Option<Uuid>,
    contract_id: Uuid,
    offer_id: Uuid,
    offer_revision: u64,
) -> Result<PinOutcome, ProviderError> {
    let contract_present = contract_exists_for_customer(
        conn,
        contract_id,
        customer_org_id,
        customer_branch_id,
    )
    .map_err(map_partner_quota_error)?;
    if !contract_present {
        return Err(ProviderError::NotFound(
            "Contract not found for this customer organization/branch.".to_string(),
        ));
    }
    let snapshot = load_offer_revision_snapshot(conn, provider_org_id, offer_id, offer_revision)
        .map_err(map_partner_quota_error)?
        .ok_or_else(|| {
            ProviderError::NotFound(
                "Offer revision was not found or has no partner quota policy.".to_string(),
            )
        })?;
    if snapshot.provider_branch_id != provider_branch_id {
        return Err(ProviderError::Forbidden);
    }
    let scope = ContractQuotaScope {
        contract_id,
        provider_org_id,
        provider_branch_id,
        customer_org_id,
        customer_branch_id,
    };
    let outcome = pin_contract_snapshot(conn, &scope, &snapshot)
        .map_err(map_partner_quota_error)?;
    record_audit(
        conn,
        AuditEntry {
            provider_org_id,
            actor,
            action: "partner_quota_pin",
            entity: "billing_recurring",
            entity_id: Some(&contract_id.to_string()),
            reason: None,
            details: json!({
                "offer_id": offer_id,
                "offer_revision": offer_revision,
                "provider_branch_id": provider_branch_id,
                "customer_org_id": customer_org_id,
                "customer_branch_id": customer_branch_id,
                "policy_sha256": snapshot.policy_sha256,
                "outcome": match outcome {
                    PinOutcome::Pinned => "pinned",
                    PinOutcome::AlreadyPinned => "already_pinned",
                },
            }),
        },
    )?;
    Ok(outcome)
}

/// Pure activation helper used by offline tests and operator tooling: look up
/// the published revision in the registry and pin it if its scope matches.
pub fn pin_contract_from_registry(
    registry: &mut PartnerPlanRegistry,
    contract: &ContractQuotaScope,
    provider_org_id: Uuid,
    offer_id: Uuid,
    offer_revision: u64,
) -> Result<PinOutcome, ProviderError> {
    if contract.provider_org_id != provider_org_id {
        return Err(ProviderError::Forbidden);
    }
    let snapshot = registry
        .revision(provider_org_id, offer_id, offer_revision)
        .cloned()
        .ok_or_else(|| {
            ProviderError::NotFound(
                "Offer revision was not found or has no partner quota policy.".to_string(),
            )
        })?;
    if snapshot.provider_branch_id != contract.provider_branch_id {
        return Err(ProviderError::Forbidden);
    }
    registry
        .pin_contract_snapshot(contract, &snapshot)
        .map_err(map_partner_quota_error)
}
