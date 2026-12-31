//! Seller-local Cloud offer publication owned by Products.
//!
//! Drafts bind a Products product and price-list item in the same commercial
//! branch. Publishing freezes the draft and its source records into an
//! immutable revision; editing a price or term requires publishing a new
//! revision. Retired and superseded revisions remain readable for quotes and
//! invoices but can no longer produce a public price.

use botbilling::commerce::{
    build_published_revision, resolve_offer, to_minor_units, CloudOfferDraft,
    OfferResolutionError, OfferResolutionRequest, OfferSourceSnapshot, OfferValidationError,
    PublicOffer, PublishedOfferRevision, ResolvedOffer,
};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

#[path = "cloud_offers_types.rs"]
mod cloud_offers_types;
pub use cloud_offers_types::*;

#[derive(Debug, Default)]
pub struct CloudOfferStore {
    offers: HashMap<Uuid, OfferDraftRecord>,
    by_seller_code: HashMap<(Uuid, String), Uuid>,
    revisions: HashMap<Uuid, Vec<PublishedOfferRevision>>,
    legacy_seeded_sellers: HashSet<Uuid>,
}

fn normalized_code(code: &str) -> String {
    code.trim().to_ascii_lowercase()
}

fn normalized_group(group: Option<&str>) -> Option<String> {
    group
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
}

impl CloudOfferStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_draft(
        &mut self,
        seller_branch_id: Uuid,
        draft: CloudOfferDraft,
        source: OfferSourceSnapshot,
        now: DateTime<Utc>,
    ) -> Result<Uuid, CloudOfferStoreError> {
        botbilling::commerce::validate_offer_draft(&draft, seller_branch_id, &source, now)?;
        let key = (seller_branch_id, normalized_code(&draft.offer_code));
        if self.by_seller_code.contains_key(&key) {
            return Err(CloudOfferStoreError::Conflict {
                expected: 0,
                current: 0,
            });
        }
        let offer_id = Uuid::new_v4();
        let record = OfferDraftRecord {
            offer_id,
            seller_branch_id,
            draft_version: Uuid::new_v4(),
            draft,
            source,
            current_revision: 0,
            state: OfferLifecycleState::Draft,
            has_unpublished_changes: true,
            updated_at: now,
            retired_at: None,
        };
        self.by_seller_code.insert(key, offer_id);
        self.revisions.insert(offer_id, Vec::new());
        self.offers.insert(offer_id, record);
        Ok(offer_id)
    }

    pub fn update_draft(
        &mut self,
        seller_branch_id: Uuid,
        offer_id: Uuid,
        expected_revision: u64,
        draft: CloudOfferDraft,
        source: OfferSourceSnapshot,
        now: DateTime<Utc>,
    ) -> Result<(), CloudOfferStoreError> {
        let record = self.offers.get(&offer_id).ok_or(CloudOfferStoreError::NotFound)?;
        if record.seller_branch_id != seller_branch_id {
            return Err(CloudOfferStoreError::NotFound);
        }
        if record.state == OfferLifecycleState::Retired {
            return Err(CloudOfferStoreError::AlreadyRetired);
        }
        if record.current_revision != expected_revision {
            return Err(CloudOfferStoreError::Conflict {
                expected: expected_revision,
                current: record.current_revision,
            });
        }
        botbilling::commerce::validate_offer_draft(&draft, seller_branch_id, &source, now)?;
        let record = self
            .offers
            .get_mut(&offer_id)
            .ok_or(CloudOfferStoreError::NotFound)?;
        let old_key = (record.seller_branch_id, normalized_code(&record.draft.offer_code));
        let new_key = (record.seller_branch_id, normalized_code(&draft.offer_code));
        if old_key != new_key {
            if self.by_seller_code.contains_key(&new_key) {
                return Err(CloudOfferStoreError::Conflict {
                    expected: expected_revision,
                    current: record.current_revision,
                });
            }
            self.by_seller_code.remove(&old_key);
            self.by_seller_code.insert(new_key, offer_id);
        }
        record.draft_version = Uuid::new_v4();
        record.draft = draft;
        record.source = source;
        record.has_unpublished_changes = true;
        record.updated_at = now;
        Ok(())
    }

    pub fn preview(
        &self,
        seller_branch_id: Uuid,
        offer_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<OfferPreview, CloudOfferStoreError> {
        let record = self.offers.get(&offer_id).ok_or(CloudOfferStoreError::NotFound)?;
        if record.seller_branch_id != seller_branch_id {
            return Err(CloudOfferStoreError::NotFound);
        }
        if record.state == OfferLifecycleState::Retired {
            return Err(CloudOfferStoreError::AlreadyRetired);
        }
        botbilling::commerce::validate_offer_draft(
            &record.draft,
            seller_branch_id,
            &record.source,
            now,
        )?;
        let currency = botbilling::commerce::normalize_currency(&record.draft.currency);
        let final_unit_amount_minor = to_minor_units(&record.source.unit_price, &currency)
            .map_err(|_| {
                CloudOfferStoreError::Validation(OfferValidationError::UnsupportedCurrency(
                    currency.clone(),
                ))
            })?;
        let overlaps = self.overlaps_for(record);
        Ok(OfferPreview {
            offer_code: record.draft.offer_code.clone(),
            next_revision: record.current_revision + 1,
            public_name: record.draft.public_name.clone(),
            public_benefits: record.draft.public_benefits.clone(),
            period: record.draft.period,
            selling_branch_id: seller_branch_id,
            affected_customer_group: record.source.price_list_customer_group.clone(),
            currency,
            final_unit_amount_minor,
            tax_basis: record.draft.tax_basis.clone(),
            effective_from: record.draft.effective_from,
            effective_until: record.draft.effective_until,
            trial_days: record.draft.trial.days,
            overlaps,
        })
    }

    /// Replace a draft's cached Products source snapshot with the latest
    /// seller-scoped rows before preview or publication. A changed source is
    /// draft state and never mutates an already-published revision.
    pub fn refresh_source_snapshot(
        &mut self,
        seller_branch_id: Uuid,
        offer_id: Uuid,
        source: OfferSourceSnapshot,
        now: DateTime<Utc>,
    ) -> Result<bool, CloudOfferStoreError> {
        let record = self.offers.get(&offer_id).ok_or(CloudOfferStoreError::NotFound)?;
        if record.seller_branch_id != seller_branch_id {
            return Err(CloudOfferStoreError::NotFound);
        }
        if record.state == OfferLifecycleState::Retired {
            return Err(CloudOfferStoreError::AlreadyRetired);
        }
        botbilling::commerce::validate_offer_draft(
            &record.draft,
            seller_branch_id,
            &source,
            now,
        )?;
        let changed = record.source != source;
        if changed {
            let record = self.offers.get_mut(&offer_id).ok_or(CloudOfferStoreError::NotFound)?;
            record.draft_version = Uuid::new_v4();
            record.source = source;
            record.has_unpublished_changes = true;
            record.updated_at = now;
        }
        Ok(changed)
    }

    fn overlaps_for(&self, record: &OfferDraftRecord) -> Vec<OverlapFlag> {
        let mut flags = Vec::new();
        for other in self.offers.values() {
            if other.offer_id == record.offer_id
                || other.seller_branch_id != record.seller_branch_id
                || other.state == OfferLifecycleState::Retired
            {
                continue;
            }
            if let Err(CloudOfferStoreError::Validation(_)) = self.validate_record_projection(other) {
                continue;
            }
            let same_target = other
                .draft
                .sku
                .trim()
                .eq_ignore_ascii_case(record.draft.sku.trim())
                && other.draft.period == record.draft.period
                && botbilling::commerce::normalize_currency(&other.draft.currency)
                    == botbilling::commerce::normalize_currency(&record.draft.currency);
            let same_group = normalized_group(other.source.price_list_customer_group.as_deref())
                == normalized_group(record.source.price_list_customer_group.as_deref());
            let record_end = record
                .draft
                .effective_until
                .unwrap_or(record.draft.effective_from + chrono::Duration::days(36500));
            let other_end = other
                .draft
                .effective_until
                .unwrap_or(other.draft.effective_from + chrono::Duration::days(36500));
            let overlaps_window = other.draft.effective_from < record_end
                && record.draft.effective_from < other_end;
            if same_target && same_group && overlaps_window {
                flags.push(OverlapFlag {
                    offer_code: record.draft.offer_code.clone(),
                    other_offer_code: other.draft.offer_code.clone(),
                    reason: "same SKU, period, currency, customer group and overlapping effective window".into(),
                });
            }
        }
        flags
    }

    fn validate_record_projection(
        &self,
        record: &OfferDraftRecord,
    ) -> Result<(), CloudOfferStoreError> {
        botbilling::commerce::validate_offer_draft(
            &record.draft,
            record.seller_branch_id,
            &record.source,
            record.updated_at,
        )?;
        Ok(())
    }

    pub fn publish(
        &mut self,
        seller_branch_id: Uuid,
        offer_id: Uuid,
        expected_revision: u64,
        now: DateTime<Utc>,
    ) -> Result<PublishOutcome, CloudOfferStoreError> {
        let record = self.offers.get(&offer_id).ok_or(CloudOfferStoreError::NotFound)?;
        if record.seller_branch_id != seller_branch_id {
            return Err(CloudOfferStoreError::NotFound);
        }
        if record.state == OfferLifecycleState::Retired {
            return Err(CloudOfferStoreError::AlreadyRetired);
        }
        if record.current_revision != expected_revision {
            return Err(CloudOfferStoreError::Conflict {
                expected: expected_revision,
                current: record.current_revision,
            });
        }
        let next_revision = record.current_revision + 1;
        let revision = build_published_revision(
            offer_id,
            seller_branch_id,
            &record.draft,
            &record.source,
            next_revision,
            now,
        )?;
        let previous_revision = if record.current_revision == 0 {
            None
        } else {
            Some(record.current_revision)
        };
        let published = revision.clone();
        self.revisions.entry(offer_id).or_default().push(revision);
        let record = self
            .offers
            .get_mut(&offer_id)
            .ok_or(CloudOfferStoreError::NotFound)?;
        record.current_revision = next_revision;
        record.state = OfferLifecycleState::Published;
        record.has_unpublished_changes = false;
        record.updated_at = now;
        Ok(PublishOutcome {
            revision: published,
            invalidation: ProjectionInvalidation {
                seller_branch_id,
                offer_code: record.draft.offer_code.clone(),
                previous_revision,
                new_revision: next_revision,
                retired: false,
            },
        })
    }

    pub fn retire(
        &mut self,
        seller_branch_id: Uuid,
        offer_id: Uuid,
        expected_revision: u64,
        now: DateTime<Utc>,
    ) -> Result<ProjectionInvalidation, CloudOfferStoreError> {
        let record = self.offers.get(&offer_id).ok_or(CloudOfferStoreError::NotFound)?;
        if record.seller_branch_id != seller_branch_id {
            return Err(CloudOfferStoreError::NotFound);
        }
        if record.current_revision != expected_revision {
            return Err(CloudOfferStoreError::Conflict {
                expected: expected_revision,
                current: record.current_revision,
            });
        }
        if record.state == OfferLifecycleState::Retired {
            return Err(CloudOfferStoreError::AlreadyRetired);
        }
        if record.state != OfferLifecycleState::Published {
            return Err(CloudOfferStoreError::NotPublished);
        }
        let offer_code = record.draft.offer_code.clone();
        let record = self
            .offers
            .get_mut(&offer_id)
            .ok_or(CloudOfferStoreError::NotFound)?;
        record.state = OfferLifecycleState::Retired;
        record.retired_at = Some(now);
        record.updated_at = now;
        Ok(ProjectionInvalidation {
            seller_branch_id,
            offer_code,
            previous_revision: Some(expected_revision),
            new_revision: expected_revision,
            retired: true,
        })
    }

    /// Historical revision lookup. Retired and superseded revisions remain
    /// readable forever; they are immutable. Renaming a draft code does not
    /// hide the revisions published under the previous code.
    pub fn revision(
        &self,
        seller_branch_id: Uuid,
        offer_code: &str,
        revision: u64,
    ) -> Option<&PublishedOfferRevision> {
        let code = normalized_code(offer_code);
        if let Some(offer_id) = self
            .by_seller_code
            .get(&(seller_branch_id, code.clone()))
        {
            if let Some(found) = self.revisions.get(offer_id).and_then(|revisions| {
                revisions.iter().find(|candidate| {
                    candidate.revision == revision
                        && normalized_code(&candidate.offer_code) == code
                })
            }) {
                return Some(found);
            }
        }
        self.offers
            .values()
            .filter(|record| record.seller_branch_id == seller_branch_id)
            .filter_map(|record| self.revisions.get(&record.offer_id))
            .flat_map(|revisions| revisions.iter())
            .find(|candidate| {
                candidate.revision == revision
                    && normalized_code(&candidate.offer_code) == code
            })
    }

    /// Historical revision lookup by immutable offer identity, used by the
    /// authenticated revision endpoint so a draft rename never breaks history.
    pub fn revision_for_offer(
        &self,
        seller_branch_id: Uuid,
        offer_id: Uuid,
        revision: u64,
    ) -> Option<&PublishedOfferRevision> {
        let record = self.offers.get(&offer_id)?;
        if record.seller_branch_id != seller_branch_id {
            return None;
        }
        self.revisions
            .get(&offer_id)?
            .iter()
            .find(|candidate| candidate.revision == revision)
    }

    /// Current published revisions of one seller, including customer-specific
    /// list revisions for the server-side resolver. Never returns drafts.
    pub fn active_revisions(&self, seller_branch_id: Uuid) -> Vec<PublishedOfferRevision> {
        let mut result = Vec::new();
        for record in self.offers.values() {
            if record.seller_branch_id != seller_branch_id
                || record.state != OfferLifecycleState::Published
                || record.current_revision == 0
            {
                continue;
            }
            if let Some(rev) = self
                .revisions
                .get(&record.offer_id)
                .and_then(|revs| {
                    revs.iter()
                        .find(|r| r.revision == record.current_revision)
                })
            {
                result.push(rev.clone());
            }
        }
        result
    }

    pub fn resolve(
        &self,
        request: &OfferResolutionRequest,
    ) -> Result<ResolvedOffer, OfferResolutionError> {
        let revisions = self.active_revisions(request.seller_branch_id);
        resolve_offer(&revisions, request)
    }

    /// Public projection: only public-list published revisions. Private
    /// customer lists, drafts and internal identifiers are never included.
    pub fn public_projection(
        &self,
        seller_branch_id: Uuid,
        now: DateTime<Utc>,
    ) -> Vec<PublicOffer> {
        let mut offers: Vec<PublicOffer> = self
            .active_revisions(seller_branch_id)
            .iter()
            .filter(|rev| rev.customer_group.is_none())
            .filter_map(|rev| PublicOffer::from_revision(rev, now).ok())
            .filter(|offer| offer.availability == botbilling::commerce::OfferAvailability::Available)
            .collect();
        offers.sort_by(|a, b| a.offer_code.cmp(&b.offer_code));
        offers
    }

    pub fn record(&self, offer_id: Uuid) -> Option<&OfferDraftRecord> {
        self.offers.get(&offer_id)
    }

}

pub fn global_cloud_offer_store() -> &'static Mutex<CloudOfferStore> {
    static STORE: OnceLock<Mutex<CloudOfferStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(CloudOfferStore::new()))
}

#[path = "cloud_offers_seed.rs"]
mod cloud_offers_seed;

#[cfg(test)]
#[path = "cloud_offers_tests.rs"]
mod cloud_offers_tests;
