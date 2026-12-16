//! Version-checked provider update policy and stale-edit diff (#4224).

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode, ProviderStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::saas_provider_policy::{
    invalid, normalize_provider_slug, validate_seller_not_upstream, ProviderRecord,
    ProviderRegistrySnapshot,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldDiff {
    pub field: String,
    pub current: String,
    pub proposed: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderUpdateInput {
    pub expected_revision: i64,
    pub display_name: Option<String>,
    pub slug: Option<String>,
    pub status: Option<ProviderStatus>,
    pub settlement_status: Option<String>,
    pub offers_published: Option<bool>,
    pub operating_org_id: Option<Uuid>,
    pub commercial_branch_id: Option<Uuid>,
    pub set_default: Option<bool>,
    pub reason: Option<String>,
    pub customer_disposition: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedUpdate {
    pub expected_revision: i64,
    pub display_name: String,
    pub slug: String,
    pub status: ProviderStatus,
    pub settlement_status: String,
    pub offers_published: bool,
    pub set_default: Option<bool>,
    pub reason: String,
    pub customer_disposition: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateDecision {
    Apply(ValidatedUpdate),
    Stale {
        current_revision: i64,
        current: ProviderRecord,
        diff: Vec<FieldDiff>,
    },
}

fn proposed_diff(current: &ProviderRecord, input: &ProviderUpdateInput, normalized_slug: Option<&str>) -> Vec<FieldDiff> {
    let mut diff = Vec::new();
    if let Some(name) = input.display_name.as_deref() {
        let proposed = name.trim().to_string();
        if proposed != current.display_name {
            diff.push(FieldDiff {
                field: "display_name".to_string(),
                current: current.display_name.clone(),
                proposed,
            });
        }
    }
    if let Some(slug) = normalized_slug {
        if slug != current.slug {
            diff.push(FieldDiff {
                field: "slug".to_string(),
                current: current.slug.clone(),
                proposed: slug.to_string(),
            });
        }
    }
    if let Some(status) = input.status {
        if status != current.status {
            diff.push(FieldDiff {
                field: "status".to_string(),
                current: current.status.as_str().to_string(),
                proposed: status.as_str().to_string(),
            });
        }
    }
    if let Some(settlement) = input.settlement_status.as_deref() {
        let proposed = settlement.trim().to_ascii_lowercase();
        if proposed != current.settlement_status {
            diff.push(FieldDiff {
                field: "settlement_status".to_string(),
                current: current.settlement_status.clone(),
                proposed,
            });
        }
    }
    if let Some(published) = input.offers_published {
        if published != current.offers_published {
            diff.push(FieldDiff {
                field: "offers_published".to_string(),
                current: current.offers_published.to_string(),
                proposed: published.to_string(),
            });
        }
    }
    diff
}

pub fn validate_update(
    current: &ProviderRecord,
    input: &ProviderUpdateInput,
    snapshot: &ProviderRegistrySnapshot,
) -> Result<UpdateDecision, CommercialRefusal> {
    let normalized_slug = match input.slug.as_deref() {
        Some(raw) => Some(normalize_provider_slug(raw)?),
        None => None,
    };
    if input.expected_revision != current.revision {
        return Ok(UpdateDecision::Stale {
            current_revision: current.revision,
            current: current.clone(),
            diff: proposed_diff(current, input, normalized_slug.as_deref()),
        });
    }
    if input.operating_org_id.is_some() || input.commercial_branch_id.is_some() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::OperatingOrgTransferRequired,
            "Changing the operating organization or branch requires the audited transfer action.",
        ));
    }
    let slug = normalized_slug.unwrap_or_else(|| current.slug.clone());
    if slug != current.slug {
        validate_seller_not_upstream(snapshot, current.operating_org_id, &slug)?;
        if snapshot.providers.iter().any(|p| {
            p.installation_id == current.installation_id && p.id != current.id && p.slug == slug
        }) {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::ProviderSlugConflict,
                "Another provider in this installation already uses that public slug.",
            ));
        }
    }
    let display_name = input
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| current.display_name.clone());
    if display_name.chars().count() > 255 {
        return Err(invalid("The provider display name must be at most 255 characters."));
    }
    let status = input.status.unwrap_or(current.status);
    let reason = input.reason.as_deref().map(str::trim).unwrap_or_default().to_string();
    let customer_disposition = input
        .customer_disposition
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    validate_status_transition(current.status, status)?;
    if status == ProviderStatus::Paused && reason.is_empty() {
        return Err(invalid("Pausing a provider requires a reason."));
    }
    if status == ProviderStatus::Retired {
        if reason.is_empty() {
            return Err(invalid("Retiring a provider requires a reason."));
        }
        if customer_disposition.is_none() {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::RetiredDispositionRequired,
                "Retiring a provider requires a resolved customer disposition.",
            ));
        }
    }
    if status == ProviderStatus::Active
        && snapshot.providers.iter().any(|p| {
            p.installation_id == current.installation_id
                && p.id != current.id
                && p.operating_org_id == current.operating_org_id
                && p.status == ProviderStatus::Active
        })
    {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::ProviderOrgConflict,
            "This organization already has an active provider registration in this installation.",
        ));
    }
    if input.set_default == Some(true) && status != ProviderStatus::Active {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidStatusTransition,
            "Only an active provider can become the installation default.",
        ));
    }
    let settlement_status = input
        .settlement_status
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| current.settlement_status.clone());
    if !matches!(
        settlement_status.as_str(),
        "unconfigured" | "pending" | "configured" | "suspended"
    ) {
        return Err(invalid("Unknown settlement status."));
    }
    if settlement_status == "configured" && settlement_status != current.settlement_status {
        if let Some(org) = snapshot.organization(current.operating_org_id) {
            if org.slug.is_empty() {
                return Err(invalid("Settlement requires an operating organization."));
            }
        }
    }
    Ok(UpdateDecision::Apply(ValidatedUpdate {
        expected_revision: input.expected_revision,
        display_name,
        slug,
        status,
        settlement_status,
        offers_published: input.offers_published.unwrap_or(current.offers_published),
        set_default: input.set_default,
        reason,
        customer_disposition,
    }))
}

fn validate_status_transition(from: ProviderStatus, to: ProviderStatus) -> Result<(), CommercialRefusal> {
    let allowed = match (from, to) {
        (a, b) if a == b => true,
        (ProviderStatus::Draft, ProviderStatus::Active) => true,
        (ProviderStatus::Draft, ProviderStatus::Retired) => true,
        (ProviderStatus::Active, ProviderStatus::Paused) => true,
        (ProviderStatus::Active, ProviderStatus::Retired) => true,
        (ProviderStatus::Paused, ProviderStatus::Active) => true,
        (ProviderStatus::Paused, ProviderStatus::Retired) => true,
        _ => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidStatusTransition,
            format!(
                "Provider status cannot transition from {} to {}.",
                from.as_str(),
                to.as_str()
            ),
        ))
    }
}

/// Checks the optimistic concurrency guard for changing the single
/// installation default. A stale revision never partially changes it.
pub fn validate_default_change(
    snapshot: &ProviderRegistrySnapshot,
    expected_installation_revision: i64,
    target_provider_id: Option<Uuid>,
) -> Result<(), CommercialRefusal> {
    if expected_installation_revision != snapshot.revision {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::StaleRevision,
            "The installation default changed since it was loaded.",
        ));
    }
    if let Some(provider_id) = target_provider_id {
        let Some(provider) = snapshot.provider(provider_id) else {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::SellerMismatch,
                "The default provider must belong to this installation.",
            ));
        };
        if provider.status != ProviderStatus::Active {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::InvalidStatusTransition,
                "Only an active provider can become the installation default.",
            ));
        }
    }
    Ok(())
}
