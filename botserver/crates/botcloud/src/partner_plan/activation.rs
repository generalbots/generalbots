//! Partner offer-revision quota snapshot pinning on activation (#4655).

use std::collections::HashMap;

use botbilling::partner_quota::{
    contract_exists_for_customer, encode_partner_plan_key, load_offer_revision_snapshot,
    pin_contract_snapshot, ContractQuotaScope, OfferRevisionQuotaSnapshot, PartnerPlanRegistry,
    PinOutcome,
};
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use diesel::OptionalExtension;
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


#[derive(QueryableByName)]
struct BranchOrgRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

fn branch_org_id(conn: &mut PgConnection, branch_id: Uuid) -> Result<Option<Uuid>, ProviderError> {
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<BranchOrgRow>(conn)
        .optional()
        .map(|row| row.map(|r| r.org_id))
        .map_err(|_| ProviderError::Database)
}

/// Verified commercial scope for a quote checkout that may reference a
/// partner offer revision. Built only from signed Stripe metadata plus the
/// server-side branch lookup, never from browser input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteActivationContext {
    pub seller_branch_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub offer_id: Uuid,
    pub offer_revision: u64,
}

/// Resolve a partner activation context from quote checkout session metadata.
/// Legacy checkout sessions without quote/offer markers return `None`.
pub fn resolve_quote_activation_context(
    conn: &mut PgConnection,
    metadata: &HashMap<String, String>,
    customer_branch_id: Option<Uuid>,
) -> Result<Option<QuoteActivationContext>, ProviderError> {
    if !metadata.contains_key("quote_id") {
        return Ok(None);
    }
    let (Some(seller_branch_id), Some(offer_id), Some(offer_revision), Some(customer_branch_id)) = (
        metadata
            .get("seller_branch_id")
            .and_then(|value| Uuid::parse_str(value.trim()).ok()),
        metadata
            .get("offer_id")
            .and_then(|value| Uuid::parse_str(value.trim()).ok()),
        metadata
            .get("offer_revision")
            .and_then(|value| value.trim().parse::<u64>().ok()),
        customer_branch_id,
    ) else {
        return Ok(None);
    };
    if seller_branch_id.is_nil() || offer_id.is_nil() || offer_revision == 0 {
        return Ok(None);
    }
    let Some(customer_org_id) = branch_org_id(conn, customer_branch_id)? else {
        return Ok(None);
    };
    Ok(Some(QuoteActivationContext {
        seller_branch_id,
        customer_org_id,
        customer_branch_id,
        offer_id,
        offer_revision,
    }))
}

fn load_partner_snapshot(
    conn: &mut PgConnection,
    context: &QuoteActivationContext,
) -> Result<Option<OfferRevisionQuotaSnapshot>, ProviderError> {
    let Some(provider_org_id) = branch_org_id(conn, context.seller_branch_id)? else {
        return Ok(None);
    };
    let snapshot = load_offer_revision_snapshot(
        conn,
        provider_org_id,
        context.offer_id,
        context.offer_revision,
    )
    .map_err(map_partner_quota_error)?;
    if let Some(snapshot) = &snapshot {
        if snapshot.provider_branch_id != context.seller_branch_id {
            return Err(ProviderError::Forbidden);
        }
    }
    Ok(snapshot)
}

/// Plan key to store on the subscription before it is inserted. Partner
/// offers use `partner:<offer_id>:<revision>` so runtime quota resolution
/// reads the pinned snapshot instead of falling back to the platform catalog.
pub fn quote_partner_plan_key(
    conn: &mut PgConnection,
    context: &QuoteActivationContext,
) -> Result<Option<String>, ProviderError> {
    if load_partner_snapshot(conn, context)?.is_none() {
        return Ok(None);
    }
    Ok(Some(encode_partner_plan_key(
        context.offer_id,
        context.offer_revision,
    )))
}

/// Pin the accepted offer revision snapshot onto a freshly created customer
/// contract. Used by both browser return and webhook settlement; repeating
/// settlement is idempotent and never changes an existing pin.
pub fn activate_quote_contract(
    conn: &mut PgConnection,
    contract_id: Uuid,
    context: &QuoteActivationContext,
) -> Result<Option<PinOutcome>, ProviderError> {
    let Some(provider_org_id) = branch_org_id(conn, context.seller_branch_id)? else {
        return Ok(None);
    };
    let snapshot = load_offer_revision_snapshot(
        conn,
        provider_org_id,
        context.offer_id,
        context.offer_revision,
    )
    .map_err(map_partner_quota_error)?;
    let Some(snapshot) = snapshot else {
        return Ok(None);
    };
    if snapshot.provider_branch_id != context.seller_branch_id {
        return Err(ProviderError::Forbidden);
    }
    let actor = ProviderActor {
        user_id: None,
        email: "system:checkout".to_string(),
    };
    let outcome = pin_provider_offer_to_contract(
        conn,
        &actor,
        provider_org_id,
        snapshot.provider_branch_id,
        context.customer_org_id,
        Some(context.customer_branch_id),
        contract_id,
        context.offer_id,
        context.offer_revision,
    )?;
    Ok(Some(outcome))
}
