//! Offer sale readiness, pause/retire impact preview and audit payloads (#4224).

use std::collections::HashMap;

use botbilling::commercial::{CommercialRefusalCode, ProviderStatus};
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

