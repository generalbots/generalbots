//! JSON projection and filtering for the SaaS provider admin API (#4224).

use super::*;

use crate::saas_provider_policy::{
    evaluate_provider_readiness, evaluate_sale_readiness, DomainRecord, OfferReadinessInput,
    ProviderRecord, ProviderRegistrySnapshot,
};

pub(crate) fn provider_json(
    snapshot: &ProviderRegistrySnapshot,
    record: &ProviderRecord,
    offers: &[OfferReadinessInput],
) -> serde_json::Value {
    let org = snapshot.organization(record.operating_org_id);
    let branch = snapshot.branch(record.commercial_branch_id);
    let provider_domains: Vec<&DomainRecord> = snapshot
        .domains
        .iter()
        .filter(|domain| domain.provider_id == record.id)
        .collect();
    let verified_domains: Vec<String> = provider_domains
        .iter()
        .filter(|domain| domain.verified && !domain.revoked)
        .map(|domain| domain.normalized_host.clone())
        .collect();
    let provider_offers: Vec<&OfferReadinessInput> = offers
        .iter()
        .filter(|offer| offer.provider_id == record.id)
        .collect();
    let readiness = evaluate_provider_readiness(record, &snapshot.domains, offers);
    let missing: Vec<&str> = readiness.missing.iter().map(|code| code.as_str()).collect();
    let offer_json: Vec<serde_json::Value> = provider_offers
        .iter()
        .map(|offer| {
            let sale = evaluate_sale_readiness(
                record,
                &snapshot.domains,
                &offer.status,
                offer.price_cents,
                offer.delivery_host.as_deref(),
                true,
            );
            let offer_missing: Vec<&str> =
                sale.missing.iter().map(|code| code.as_str()).collect();
            serde_json::json!({
                "id": offer.id,
                "slug": offer.slug,
                "display_name": offer.display_name,
                "status": offer.status,
                "price_cents": offer.price_cents,
                "currency": offer.currency,
                "delivery_host": offer.delivery_host,
                "revision": offer.revision,
                "sale_ready": sale.ready,
                "uses_platform_url": sale.uses_platform_url,
                "missing": offer_missing,
            })
        })
        .collect();
    serde_json::json!({
        "id": record.id,
        "installation_id": record.installation_id,
        "operating_org_id": record.operating_org_id,
        "operating_org_name": org.map(|value| value.name.clone()),
        "operating_org_slug": org.map(|value| value.slug.clone()),
        "commercial_branch_id": record.commercial_branch_id,
        "commercial_branch_name": branch.map(|value| value.name.clone()),
        "commercial_branch_slug": branch.map(|value| value.slug.clone()),
        "slug": record.slug,
        "display_name": record.display_name,
        "status": record.status.as_str(),
        "revision": record.revision,
        "settlement_status": record.settlement_status,
        "offers_published": readiness.published_offer_count > 0,
        "is_default": snapshot.default_provider_id == Some(record.id),
        "verified_domains": verified_domains,
        "domains": provider_domains.iter().map(|domain| serde_json::json!({
            "host": domain.normalized_host.clone(),
            "verified": domain.verified,
            "revoked": domain.revoked,
        })).collect::<Vec<_>>(),
        "offers": offer_json,
        "offer_ready": readiness.ready,
        "readiness": {
            "ready": readiness.ready,
            "missing": missing,
            "published_offer_count": readiness.published_offer_count,
            "ready_offer_count": readiness.ready_offer_count,
        },
        "preview_url": format!("/cloud/store?seller={}", record.slug),
    })
}

pub(crate) fn filter_providers(
    snapshot: &ProviderRegistrySnapshot,
    query: &super::saas_providers::ProviderQuery,
) -> Result<Vec<ProviderRecord>, (StatusCode, String)> {
    let status = super::saas_providers::parse_status(query.status.as_deref())?;
    let needle = query.q.as_deref().map(|value| value.trim().to_ascii_lowercase());
    let mut rows: Vec<ProviderRecord> = snapshot
        .providers
        .iter()
        .filter(|provider| status.map_or(true, |wanted| provider.status == wanted))
        .filter(|provider| match &needle {
            Some(q) if !q.is_empty() => {
                let org = snapshot.organization(provider.operating_org_id);
                let branch = snapshot.branch(provider.commercial_branch_id);
                let host_match = snapshot.domains.iter().any(|domain| {
                    domain.provider_id == provider.id && domain.normalized_host.contains(q)
                });
                provider.slug.to_ascii_lowercase().contains(q)
                    || provider.display_name.to_ascii_lowercase().contains(q)
                    || org.is_some_and(|value| {
                        value.name.to_ascii_lowercase().contains(q)
                            || value.slug.to_ascii_lowercase().contains(q)
                    })
                    || branch.is_some_and(|value| {
                        value.name.to_ascii_lowercase().contains(q)
                            || value.slug.to_ascii_lowercase().contains(q)
                    })
                    || host_match
            }
            _ => true,
        })
        .cloned()
        .collect();
    rows.sort_by(|a, b| a.display_name.cmp(&b.display_name).then_with(|| a.id.cmp(&b.id)));
    Ok(rows)
}
