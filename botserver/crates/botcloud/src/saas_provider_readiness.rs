//! Offer sale readiness, pause/retire impact preview and audit payloads (#4224).

use std::collections::HashMap;

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode, ProviderStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::saas_provider_policy::{
    normalize_provider_host, DomainRecord, ProviderRecord,
};


#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleReadiness {
    pub ready: bool,
    pub missing: Vec<CommercialRefusalCode>,
    pub uses_platform_url: bool,
}

pub fn evaluate_sale_readiness(
    provider: &ProviderRecord,
    domains: &[DomainRecord],
    offer_status: &str,
    price_cents: i64,
    custom_link_host: Option<&str>,
    platform_url_available: bool,
) -> SaleReadiness {
    let mut missing = Vec::new();
    if provider.status != ProviderStatus::Active {
        missing.push(match provider.status {
            ProviderStatus::Paused => CommercialRefusalCode::ProviderPaused,
            ProviderStatus::Retired => CommercialRefusalCode::ProviderRetired,
            _ => CommercialRefusalCode::ProviderNotActive,
        });
    }
    if offer_status != "published" {
        missing.push(CommercialRefusalCode::OfferNotPublished);
    }
    let uses_platform_url = custom_link_host.is_none();
    match custom_link_host {
        Some(host) => {
            let normalized = normalize_provider_host(host).ok();
            let verified = normalized.as_deref().is_some_and(|h| {
                domains.iter().any(|d| {
                    d.provider_id == provider.id
                        && d.normalized_host == h
                        && d.verified
                        && !d.revoked
                })
            });
            if !verified {
                missing.push(CommercialRefusalCode::DomainUnverified);
            }
        }
        None => {
            if !platform_url_available {
                missing.push(CommercialRefusalCode::DomainUnverified);
            }
        }
    }
    if price_cents > 0 && provider.settlement_status != "configured" {
        missing.push(CommercialRefusalCode::SettlementUnconfigured);
    }
    SaleReadiness {
        ready: missing.is_empty(),
        missing,
        uses_platform_url,
    }
}


/// Published offer facts needed to project provider sale readiness without
/// trusting the denormalized `saas_providers.offers_published` flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferReadinessInput {
    pub id: Uuid,
    pub provider_id: Uuid,
    pub slug: String,
    pub display_name: String,
    pub status: String,
    pub price_cents: i64,
    pub currency: String,
    pub delivery_host: Option<String>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSaleReadiness {
    pub ready: bool,
    pub missing: Vec<CommercialRefusalCode>,
    pub published_offer_count: usize,
    pub ready_offer_count: usize,
}

/// Aggregates readiness across a provider's published offers. A provider is
/// sale-ready only when it is active and at least one published offer can be
/// sold under the domain and settlement rules. Draft or archived offers never
/// make a provider ready.
#[must_use]
pub fn evaluate_provider_readiness(
    provider: &ProviderRecord,
    domains: &[DomainRecord],
    offers: &[OfferReadinessInput],
) -> ProviderSaleReadiness {
    let published: Vec<&OfferReadinessInput> = offers
        .iter()
        .filter(|offer| offer.provider_id == provider.id && offer.status == "published")
        .collect();
    let mut missing: Vec<CommercialRefusalCode> = Vec::new();
    let mut push_missing = |code: CommercialRefusalCode| {
        if !missing.contains(&code) {
            missing.push(code);
        }
    };
    if provider.status != ProviderStatus::Active {
        push_missing(match provider.status {
            ProviderStatus::Paused => CommercialRefusalCode::ProviderPaused,
            ProviderStatus::Retired => CommercialRefusalCode::ProviderRetired,
            _ => CommercialRefusalCode::ProviderNotActive,
        });
    }
    if published.is_empty() {
        push_missing(CommercialRefusalCode::OfferNotPublished);
    }
    let mut ready_offer_count = 0usize;
    for offer in &published {
        let readiness = evaluate_sale_readiness(
            provider,
            domains,
            &offer.status,
            offer.price_cents,
            offer.delivery_host.as_deref(),
            true,
        );
        if readiness.ready {
            ready_offer_count += 1;
        } else {
            for code in readiness.missing {
                push_missing(code);
            }
        }
    }
    let ready = ready_offer_count > 0;
    ProviderSaleReadiness {
        ready,
        missing: if ready { Vec::new() } else { missing },
        published_offer_count: published.len(),
        ready_offer_count,
    }
}

/// Pause and retirement are the only lifecycle impacts that may be previewed.
pub fn validate_impact_action(raw: Option<&str>) -> Result<String, CommercialRefusal> {
    let action = raw.unwrap_or("pause").trim().to_ascii_lowercase();
    if matches!(action.as_str(), "pause" | "retire") {
        Ok(action)
    } else {
        Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Impact previews support only pause and retire.",
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderImpactCounts {
    pub active_customer_accounts: i64,
    pub active_service_bindings: i64,
    pub existing_invoices: i64,
    pub currency_totals: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderImpactPreview {
    pub provider_id: Uuid,
    pub revision: i64,
    pub action: String,
    pub stops_new_sales: bool,
    pub preserves_existing_access: bool,
    pub reassigns_contracts: bool,
    pub active_customer_accounts: i64,
    pub active_service_bindings: i64,
    pub existing_invoices_preserved: i64,
    pub currency_totals: HashMap<String, String>,
}

#[must_use]
pub fn impact_preview(
    provider: &ProviderRecord,
    action: &str,
    counts: &ProviderImpactCounts,
) -> ProviderImpactPreview {
    let normalized = action.trim().to_ascii_lowercase();
    ProviderImpactPreview {
        provider_id: provider.id,
        revision: provider.revision,
        action: normalized.clone(),
        stops_new_sales: matches!(normalized.as_str(), "pause" | "retire"),
        preserves_existing_access: matches!(normalized.as_str(), "pause" | "retire"),
        reassigns_contracts: false,
        active_customer_accounts: counts.active_customer_accounts,
        active_service_bindings: counts.active_service_bindings,
        existing_invoices_preserved: counts.existing_invoices,
        currency_totals: counts.currency_totals.clone(),
    }
}

#[must_use]
pub fn audit_details(
    actor: &str,
    operation: &str,
    installation_id: Uuid,
    provider_id: Option<Uuid>,
    operating_org_id: Option<Uuid>,
    commercial_branch_id: Option<Uuid>,
    revision: i64,
    reason: Option<&str>,
) -> String {
    serde_json::json!({
        "actor": actor,
        "operation": operation,
        "installation_id": installation_id,
        "provider_id": provider_id,
        "operating_org_id": operating_org_id,
        "commercial_branch_id": commercial_branch_id,
        "revision": revision,
        "reason": reason.unwrap_or_default(),
    })
    .to_string()
}



#[cfg(test)]
#[path = "saas_provider_readiness_tests.rs"]
mod saas_provider_readiness_tests;
