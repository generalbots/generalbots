//! Public offer projection cache scoped by installation, provider, published
//! revision, locale, currency, term and eligibility. Publishing a seller's new
//! revision invalidates only that provider's entries.

use botbilling::commerce::{BillingPeriod, PublicOffer};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectionScope {
    pub installation_id: String,
    pub provider_branch_id: Uuid,
    pub published_revision: u64,
    pub locale: String,
    pub currency: String,
    pub term: BillingPeriod,
    pub eligibility: String,
}

impl ProjectionScope {
    pub fn new(
        installation_id: &str,
        provider_branch_id: Uuid,
        published_revision: u64,
        locale: &str,
        currency: &str,
        term: BillingPeriod,
        eligibility: &str,
    ) -> Self {
        Self {
            installation_id: installation_id.trim().to_string(),
            provider_branch_id,
            published_revision,
            locale: locale.trim().to_ascii_lowercase(),
            currency: botbilling::commerce::normalize_currency(currency),
            term,
            eligibility: eligibility.trim().to_ascii_lowercase(),
        }
    }

    pub fn cache_control(&self) -> &'static str {
        "public, max-age=60, stale-while-revalidate=30"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderProjectionInvalidation {
    pub seller_branch_id: Uuid,
    pub offer_code: String,
    pub previous_revision: Option<u64>,
    pub new_revision: u64,
    pub retired: bool,
}

#[derive(Debug, Default)]
pub struct OfferProjectionCache {
    entries: HashMap<ProjectionScope, Vec<PublicOffer>>,
    provider_revisions: HashMap<Uuid, u64>,
}

impl OfferProjectionCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn provider_revision(&self, provider_branch_id: Uuid) -> u64 {
        self.provider_revisions
            .get(&provider_branch_id)
            .copied()
            .unwrap_or(0)
    }

    pub fn scope(
        &self,
        installation_id: &str,
        provider_branch_id: Uuid,
        locale: &str,
        currency: &str,
        term: BillingPeriod,
        eligibility: &str,
    ) -> ProjectionScope {
        ProjectionScope::new(
            installation_id,
            provider_branch_id,
            self.provider_revision(provider_branch_id),
            locale,
            currency,
            term,
            eligibility,
        )
    }

    pub fn get(&self, scope: &ProjectionScope) -> Option<&Vec<PublicOffer>> {
        self.entries.get(scope)
    }

    pub fn insert(&mut self, scope: ProjectionScope, offers: Vec<PublicOffer>) {
        self.entries.insert(scope, offers);
    }

    /// Apply one provider's publication change. Other providers' cached
    /// projections remain untouched.
    pub fn invalidate_provider(
        &mut self,
        invalidation: &ProviderProjectionInvalidation,
    ) -> usize {
        let seller = invalidation.seller_branch_id;
        if seller.is_nil() {
            return 0;
        }
        let next_revision = self
            .provider_revision(seller)
            .max(invalidation.previous_revision.unwrap_or(0))
            .max(invalidation.new_revision);
        self.provider_revisions.insert(seller, next_revision);
        let before = self.entries.len();
        self.entries.retain(|scope, _| scope.provider_branch_id != seller);
        before - self.entries.len()
    }
}

/// Quotes are private, immutable snapshots and must never enter a shared cache.
pub fn quote_cache_control() -> &'static str {
    "private, no-store"
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbilling::commerce::{
        FulfillmentMode, OfferAvailability, PublicOffer as Offer,
    };

    fn public_offer(code: &str, revision: u64, amount: i64) -> Offer {
        Offer {
            offer_code: code.into(),
            revision,
            public_name: format!("{code} {revision}"),
            public_benefits: vec!["chat".into()],
            sku: "shared".into(),
            entitlement_plan: "shared".into(),
            interval: BillingPeriod::Monthly,
            currency: "USD".into(),
            unit_amount_minor: amount,
            tax_basis: "exclusive".into(),
            trial_days: 14,
            included_allowances: vec![],
            allowed_addons: vec![],
            fulfillment_mode: FulfillmentMode::Provisioned,
            effective_from: chrono::Utc::now(),
            effective_until: None,
            availability: OfferAvailability::Available,
        }
    }

    #[test]
    fn warm_caches_for_two_providers_and_change_only_b_keeps_a() {
        let a = Uuid::from_bytes([1; 16]);
        let b = Uuid::from_bytes([2; 16]);
        let mut cache = OfferProjectionCache::new();
        let scope_a = cache.scope("install-1", a, "en", "usd", BillingPeriod::Monthly, "public");
        let scope_b = cache.scope("install-1", b, "en", "usd", BillingPeriod::Monthly, "public");
        cache.insert(scope_a.clone(), vec![public_offer("shared-a", 1, 399)]);
        cache.insert(scope_b.clone(), vec![public_offer("shared-b", 1, 699)]);
        assert_eq!(cache.get(&scope_a).map(|v| v[0].unit_amount_minor), Some(399));
        assert_eq!(cache.get(&scope_b).map(|v| v[0].unit_amount_minor), Some(699));

        let removed = cache.invalidate_provider(&ProviderProjectionInvalidation {
            seller_branch_id: b,
            offer_code: "shared-b".into(),
            previous_revision: Some(1),
            new_revision: 2,
            retired: false,
        });
        assert_eq!(removed, 1);
        assert_eq!(cache.provider_revision(b), 2);
        assert_eq!(cache.provider_revision(a), 0);
        // A's cached projection is still warm and unchanged.
        assert_eq!(cache.get(&scope_a).map(|v| v[0].unit_amount_minor), Some(399));

        let new_scope_b = cache.scope("install-1", b, "en", "usd", BillingPeriod::Monthly, "public");
        assert_eq!(new_scope_b.published_revision, 2);
        assert!(cache.get(&new_scope_b).is_none());
        cache.insert(new_scope_b.clone(), vec![public_offer("shared-b", 2, 799)]);
        assert_eq!(cache.get(&new_scope_b).map(|v| v[0].unit_amount_minor), Some(799));
        assert_eq!(
            cache.get(&scope_a).map(|v| v[0].unit_amount_minor),
            Some(399)
        );
    }

    #[test]
    fn scope_separates_installation_revision_locale_currency_term_and_eligibility() {
        let provider = Uuid::from_bytes([1; 16]);
        let base = ProjectionScope::new(
            "install-1",
            provider,
            1,
            "en",
            "usd",
            BillingPeriod::Monthly,
            "public",
        );
        assert_ne!(base, ProjectionScope::new("install-2", provider, 1, "en", "usd", BillingPeriod::Monthly, "public"));
        assert_ne!(base, ProjectionScope::new("install-1", provider, 2, "en", "usd", BillingPeriod::Monthly, "public"));
        assert_ne!(base, ProjectionScope::new("install-1", provider, 1, "de", "usd", BillingPeriod::Monthly, "public"));
        assert_ne!(base, ProjectionScope::new("install-1", provider, 1, "en", "eur", BillingPeriod::Monthly, "public"));
        assert_ne!(base, ProjectionScope::new("install-1", provider, 1, "en", "usd", BillingPeriod::Yearly, "public"));
        assert_ne!(base, ProjectionScope::new("install-1", provider, 1, "en", "usd", BillingPeriod::Monthly, "vip"));
    }

    #[test]
    fn private_quotes_are_not_publicly_cacheable() {
        assert_eq!(quote_cache_control(), "private, no-store");
    }
}
