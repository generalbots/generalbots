//! Authorization policy for the shared commercial context (#4225).

use crate::commercial_types::*;

pub fn authorize_operation(
    ctx: &CommercialContext,
    operation: CommercialOperation,
) -> Result<(), CommercialRefusal> {
    ctx.validate_integrity()?;

    if operation.requires_customer_account() && ctx.customer_account.is_none() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No active customer account relationship resolves this commercial request.",
        ));
    }

    if operation.is_seller_write() && !ctx.multi_seller_enabled {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::FeatureDisabled,
            "Multi-seller writes are disabled for this installation; existing mappings stay readable.",
        ));
    }

    match operation {
        CommercialOperation::ReadPublic => {
            if !ctx.seller.status.accepts_new_sales() {
                return Err(refusal_for_provider_status(ctx.seller.status));
            }
        }
        CommercialOperation::CreateSale => {
            if !ctx.seller.status.accepts_new_sales() {
                return Err(refusal_for_provider_status(ctx.seller.status));
            }
        }
        CommercialOperation::RenewContract => {
            if !ctx.seller.status.preserves_existing_access() {
                return Err(refusal_for_provider_status(ctx.seller.status));
            }
        }
        _ => {}
    }

    match operation.required_permission() {
        Permission::PublicRead => Ok(()),
        Permission::PlatformAdmin => match ctx.actor.kind {
            ActorKind::PlatformAdmin => Ok(()),
            _ => Err(forbidden("Platform administrator access is required.")),
        },
        Permission::ManageProviderOffers => match ctx.actor.kind {
            ActorKind::PlatformAdmin => Ok(()),
            ActorKind::ProviderStaff => {
                if ctx.actor.grant_active && ctx.actor.provider_id == Some(ctx.seller.id) {
                    if ctx.seller.status == ProviderStatus::Retired {
                        return Err(refusal_for_provider_status(ctx.seller.status));
                    }
                    Ok(())
                } else {
                    Err(forbidden(
                        "A delegated grant only grants access to its own provider.",
                    ))
                }
            }
            ActorKind::CustomerAdmin | ActorKind::EndUser => {
                Err(forbidden("Provider operator access is required."))
            }
        },
        Permission::ReadCommercial => match ctx.actor.kind {
            ActorKind::PlatformAdmin => Ok(()),
            ActorKind::CustomerAdmin | ActorKind::EndUser => {
                ensure_customer_scope(ctx)?;
                if ctx.seller.status.preserves_existing_access() {
                    Ok(())
                } else {
                    Err(refusal_for_provider_status(ctx.seller.status))
                }
            }
            ActorKind::ProviderStaff => Err(forbidden(
                "Provider staff cannot read customer documents or conversations.",
            )),
        },
        Permission::WriteCommercial => match ctx.actor.kind {
            ActorKind::PlatformAdmin => Ok(()),
            ActorKind::CustomerAdmin => {
                ensure_customer_scope(ctx)?;
                if ctx.seller.status.preserves_existing_access() {
                    Ok(())
                } else {
                    Err(refusal_for_provider_status(ctx.seller.status))
                }
            }
            ActorKind::EndUser => Err(forbidden(
                "End users cannot mutate or export commercial records.",
            )),
            ActorKind::ProviderStaff => Err(forbidden(
                "Provider staff cannot mutate customer commercial records.",
            )),
        },
    }
}

fn ensure_customer_scope(ctx: &CommercialContext) -> Result<(), CommercialRefusal> {
    let Some(account) = ctx.customer_account.as_ref() else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No active customer account relationship resolves this commercial request.",
        ));
    };
    if account.status != CustomerAccountStatus::Active {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "The customer account is not active.",
        ));
    }
    let Some(actor_org) = ctx.actor.customer_org_id else {
        return Err(forbidden("The actor is not a member of this customer organization."));
    };
    if actor_org != account.customer_org_id
        || Some(actor_org) != ctx.customer_org_id
        || Some(account.customer_branch_id) != ctx.customer_branch_id
    {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::CrossProviderAccess,
            "The actor is not a member of the resolved customer organization and branch.",
        ));
    }
    if let Some(actor_branch) = ctx.actor.customer_branch_id {
        if actor_branch != account.customer_branch_id {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::CrossProviderAccess,
                "The actor's verified branch does not match the resolved account branch.",
            ));
        }
    }
    if ctx.relationship_id.is_none() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer service binding relationship exists for this context.",
        ));
    }
    Ok(())
}

pub(crate) fn forbidden(message: &str) -> CommercialRefusal {
    CommercialRefusal::new(CommercialRefusalCode::Forbidden, message)
}

fn refusal_for_provider_status(status: ProviderStatus) -> CommercialRefusal {
    match status {
        ProviderStatus::Paused => CommercialRefusal::new(
            CommercialRefusalCode::ProviderPaused,
            "The provider is paused: new sales are stopped while existing access is preserved.",
        ),
        ProviderStatus::Retired => CommercialRefusal::new(
            CommercialRefusalCode::ProviderRetired,
            "The provider is retired; only historic, disposition-approved access remains.",
        ),
        ProviderStatus::Draft | ProviderStatus::Active => CommercialRefusal::new(
            CommercialRefusalCode::ProviderNotActive,
            "The provider is not active for this operation.",
        ),
    }
}
