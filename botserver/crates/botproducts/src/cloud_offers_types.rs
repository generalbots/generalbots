//! Types for Products-owned Cloud offer publication.

use botbilling::commerce::{
    BillingPeriod, CloudOfferDraft, OfferSourceSnapshot, OfferValidationError, PublishedOfferRevision,
};
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OfferLifecycleState {
    Draft,
    Published,
    Retired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloudOfferStoreError {
    NotFound,
    NotPublished,
    AlreadyRetired,
    Conflict { expected: u64, current: u64 },
    Validation(OfferValidationError),
}

impl From<OfferValidationError> for CloudOfferStoreError {
    fn from(error: OfferValidationError) -> Self {
        Self::Validation(error)
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OfferDraftRecord {
    pub offer_id: Uuid,
    pub seller_branch_id: Uuid,
    pub draft_version: Uuid,
    pub draft: CloudOfferDraft,
    pub source: OfferSourceSnapshot,
    pub current_revision: u64,
    pub state: OfferLifecycleState,
    pub has_unpublished_changes: bool,
    pub updated_at: DateTime<Utc>,
    pub retired_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlapFlag {
    pub offer_code: String,
    pub other_offer_code: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OfferPreview {
    pub offer_code: String,
    pub next_revision: u64,
    pub public_name: String,
    pub public_benefits: Vec<String>,
    pub period: BillingPeriod,
    pub selling_branch_id: Uuid,
    pub affected_customer_group: Option<String>,
    pub currency: String,
    pub final_unit_amount_minor: i64,
    pub tax_basis: String,
    pub effective_from: DateTime<Utc>,
    pub effective_until: Option<DateTime<Utc>>,
    pub trial_days: u32,
    pub overlaps: Vec<OverlapFlag>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionInvalidation {
    pub seller_branch_id: Uuid,
    pub offer_code: String,
    pub previous_revision: Option<u64>,
    pub new_revision: u64,
    pub retired: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PublishOutcome {
    pub revision: PublishedOfferRevision,
    pub invalidation: ProjectionInvalidation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LegacySeedBinding {
    pub draft: CloudOfferDraft,
    pub source: OfferSourceSnapshot,
}

