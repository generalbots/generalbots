//! One-time legacy seeding and seller-scoped offer listing helpers.

use super::*;
use botbilling::commerce::legacy_offer_seeds;

impl CloudOfferStore {
    /// Seed a legacy seller's drafts from defaults exactly once. Later calls
    /// are no-ops and never overwrite edits the seller made after seeding.
    pub fn seed_legacy_once(
        &mut self,
        seller_branch_id: Uuid,
        bindings: Vec<LegacySeedBinding>,
        now: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, CloudOfferStoreError> {
        if self.legacy_seeded_sellers.contains(&seller_branch_id) {
            return Ok(Vec::new());
        }
        let expected_codes: Vec<String> = legacy_offer_seeds()
            .into_iter()
            .map(|seed| normalized_code(&seed.offer_code))
            .collect();
        let mut created = Vec::new();
        for binding in bindings {
            let code = normalized_code(&binding.draft.offer_code);
            if !expected_codes.iter().any(|expected| expected == &code) {
                continue;
            }
            if self
                .by_seller_code
                .contains_key(&(seller_branch_id, code))
            {
                continue;
            }
            match self.create_draft(seller_branch_id, binding.draft, binding.source, now) {
                Ok(id) => created.push(id),
                Err(error) => {
                    for created_id in created.drain(..) {
                        if let Some(record) = self.offers.remove(&created_id) {
                            let key = (
                                record.seller_branch_id,
                                normalized_code(&record.draft.offer_code),
                            );
                            self.by_seller_code.remove(&key);
                        }
                        self.revisions.remove(&created_id);
                    }
                    return Err(error);
                }
            }
        }
        self.legacy_seeded_sellers.insert(seller_branch_id);
        Ok(created)
    }

    pub fn is_legacy_seeded(&self, seller_branch_id: Uuid) -> bool {
        self.legacy_seeded_sellers.contains(&seller_branch_id)
    }

    pub fn all_public_offers(&self, now: DateTime<Utc>) -> Vec<PublicOffer> {
        self.all_public_offers_with_seller(now)
            .into_iter()
            .map(|(_, offer)| offer)
            .collect()
    }

    /// Public projection paired with the selling branch so checkout can bind
    /// the server quote to the published offer without trusting a browser
    /// supplied seller or price (#4233).
    pub fn all_public_offers_with_seller(
        &self,
        now: DateTime<Utc>,
    ) -> Vec<(Uuid, PublicOffer)> {
        let mut sellers: Vec<Uuid> = self
            .offers
            .values()
            .filter(|record| record.state == OfferLifecycleState::Published)
            .map(|record| record.seller_branch_id)
            .collect();
        sellers.sort();
        sellers.dedup();
        let mut offers: Vec<(Uuid, PublicOffer)> = sellers
            .into_iter()
            .flat_map(|seller| {
                self.public_projection(seller, now)
                    .into_iter()
                    .map(move |offer| (seller, offer))
            })
            .collect();
        offers.sort_by(|a, b| a.1.offer_code.cmp(&b.1.offer_code));
        offers
    }

    pub fn offers_for_seller(&self, seller_branch_id: Uuid) -> Vec<&OfferDraftRecord> {
        let mut offers: Vec<&OfferDraftRecord> = self
            .offers
            .values()
            .filter(|record| record.seller_branch_id == seller_branch_id)
            .collect();
        offers.sort_by(|a, b| a.draft.offer_code.cmp(&b.draft.offer_code));
        offers
    }
}
