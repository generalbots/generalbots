//! Immutable quote snapshot and its pure validation helpers.

use super::quote::{QuoteError, QuoteLine, QuoteStatus, TaxStatus};
use super::offer::BillingPeriod;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuoteSnapshot {
    pub quote_id: Uuid,
    pub quote_revision: u32,
    pub customer_account_branch_id: Uuid,
    pub customer_account_org_id: Uuid,
    pub customer_email: String,
    pub seller_branch_id: Uuid,
    pub seller_name: String,
    pub legal_issuer: String,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub offer_code: String,
    pub sku: String,
    pub entitlement_plan: String,
    pub product_id: Uuid,
    pub price_list_id: Uuid,
    pub price_list_item_id: Uuid,
    pub period: BillingPeriod,
    pub quantity: i64,
    pub currency: String,
    pub unit_amount_minor: i64,
    pub subtotal_minor: i64,
    pub discount_minor: i64,
    pub tax_minor: i64,
    pub total_minor: i64,
    pub due_now_minor: i64,
    pub recurring_amount_minor: i64,
    pub next_charge_date: Option<NaiveDate>,
    pub trial_days: u32,
    pub tax_status: TaxStatus,
    pub tax_basis: String,
    pub region: Option<String>,
    pub promotion_code: Option<String>,
    pub lines: Vec<QuoteLine>,
    pub terms_version: String,
    pub issued_at: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub status: QuoteStatus,
    pub accepted_at: Option<DateTime<Utc>>,
    pub idempotency_key: Option<String>,
}

impl QuoteSnapshot {
    pub fn is_expired(&self, now: DateTime<Utc>) -> bool {
        now > self.valid_until
    }

    pub fn validate_for_review(&self, now: DateTime<Utc>) -> Result<(), QuoteError> {
        if self.is_expired(now) {
            return Err(QuoteError::InvalidValidityWindow);
        }
        if self.status != QuoteStatus::Draft && self.status != QuoteStatus::Review {
            return Err(QuoteError::OfferNotActiveAtInstant);
        }
        Ok(())
    }

    pub fn requires_renewed_consent_for(&self, updated: &QuoteSnapshot) -> bool {
        self.offer_id != updated.offer_id
            || self.offer_revision != updated.offer_revision
            || self.currency != updated.currency
            || self.quantity != updated.quantity
            || self.period != updated.period
            || self.subtotal_minor != updated.subtotal_minor
            || self.discount_minor != updated.discount_minor
            || self.tax_minor != updated.tax_minor
            || self.total_minor != updated.total_minor
            || self.due_now_minor != updated.due_now_minor
            || self.recurring_amount_minor != updated.recurring_amount_minor
            || self.next_charge_date != updated.next_charge_date
            || self.trial_days != updated.trial_days
            || self.tax_status != updated.tax_status
            || self.terms_version != updated.terms_version
    }

    pub fn is_zero_value(&self) -> bool {
        self.total_minor == 0
    }
}

