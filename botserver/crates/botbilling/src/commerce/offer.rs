//! Versioned seller-local SaaS offer model and the single resolver shared by
//! Products publication, storefront projection, signup, plan comparison,
//! quotation and checkout.

use super::money::{currency_exponent, normalize_currency, to_minor_units, MoneyError};
use super::resolver::OfferResolutionError;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingPeriod {
    Monthly,
    Yearly,
    OneTime,
}

impl BillingPeriod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
            Self::OneTime => "one_time",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "monthly" | "month" | "mo" => Some(Self::Monthly),
            "yearly" | "annual" | "year" | "yr" => Some(Self::Yearly),
            "one_time" | "one-time" | "once" | "setup" => Some(Self::OneTime),
            _ => None,
        }
    }

    pub fn is_recurring(self) -> bool {
        !matches!(self, Self::OneTime)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FulfillmentMode {
    Provisioned,
    License,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialPolicy {
    pub days: u32,
    pub requires_payment_method: bool,
}

impl Default for TrialPolicy {
    fn default() -> Self {
        Self {
            days: 0,
            requires_payment_method: false,
        }
    }
}

/// Editable commercial draft owned by a Products branch. Publishing freezes
/// this into an immutable [`PublishedOfferRevision`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloudOfferDraft {
    pub offer_code: String,
    pub public_name: String,
    pub public_benefits: Vec<String>,
    pub sku: String,
    pub product_id: Uuid,
    pub price_list_id: Uuid,
    pub price_list_item_id: Uuid,
    pub entitlement_plan: String,
    pub period: BillingPeriod,
    pub currency: String,
    pub effective_from: DateTime<Utc>,
    pub effective_until: Option<DateTime<Utc>>,
    pub trial: TrialPolicy,
    pub included_allowances: Vec<String>,
    pub allowed_addons: Vec<String>,
    pub fulfillment_mode: FulfillmentMode,
    pub tax_basis: String,
}

/// A point-in-time snapshot of the Products records bound to an offer.
/// Products validates branch ownership and references before creating it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfferSourceSnapshot {
    pub product_id: Uuid,
    pub product_branch_id: Uuid,
    pub product_active: bool,
    pub product_sku: String,
    pub tax_rate: bigdecimal::BigDecimal,
    pub price_list_id: Uuid,
    pub price_list_branch_id: Uuid,
    pub price_list_active: bool,
    pub price_list_currency: String,
    pub price_list_customer_group: Option<String>,
    pub price_list_priority: i32,
    pub price_list_valid_from: Option<NaiveDate>,
    pub price_list_valid_until: Option<NaiveDate>,
    pub price_list_item_id: Uuid,
    pub price_list_item_list_id: Uuid,
    pub price_list_item_product_id: Option<Uuid>,
    pub unit_price: bigdecimal::BigDecimal,
    pub min_quantity: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferValidationError {
    SellerBranchMissing,
    ProductNotInSellerBranch,
    PriceListNotInSellerBranch,
    ListItemNotInPriceList,
    ListItemNotForProduct,
    ProductInactive,
    PriceListInactive,
    UnsupportedCurrency(String),
    CurrencyMismatch { offer: String, price_list: String },
    EmptyOfferCode,
    EmptyPublicName,
    EmptySku,
    EmptyEntitlementPlan,
    EmptyTaxBasis,
    InvalidEffectiveWindow,
    PriceListExpiresBeforeEffective,
    InvalidPrice(MoneyError),
    InvalidMinQuantity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublishedOfferRevision {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub seller_branch_id: Uuid,
    pub offer_code: String,
    pub revision: u64,
    pub published_at: DateTime<Utc>,
    pub public_name: String,
    pub public_benefits: Vec<String>,
    pub sku: String,
    pub product_id: Uuid,
    pub price_list_id: Uuid,
    pub price_list_item_id: Uuid,
    pub entitlement_plan: String,
    pub period: BillingPeriod,
    pub currency: String,
    pub unit_price: Option<bigdecimal::BigDecimal>,
    pub min_quantity: i32,
    pub effective_from: DateTime<Utc>,
    pub effective_until: Option<DateTime<Utc>>,
    pub trial: TrialPolicy,
    pub included_allowances: Vec<String>,
    pub allowed_addons: Vec<String>,
    pub fulfillment_mode: FulfillmentMode,
    pub tax_rate: bigdecimal::BigDecimal,
    pub tax_basis: String,
    pub customer_group: Option<String>,
    pub priority: i32,
    pub price_list_valid_from: Option<NaiveDate>,
    pub price_list_valid_until: Option<NaiveDate>,
    pub product_active: bool,
    pub price_list_active: bool,
}

/// Publish-time validation. It checks that the draft and every referenced
/// Products record belong to the same seller branch and agree on currency.
pub fn validate_offer_draft(
    draft: &CloudOfferDraft,
    seller_branch_id: Uuid,
    source: &OfferSourceSnapshot,
    now: DateTime<Utc>,
) -> Result<(), OfferValidationError> {
    if seller_branch_id.is_nil() {
        return Err(OfferValidationError::SellerBranchMissing);
    }
    if draft.offer_code.trim().is_empty() {
        return Err(OfferValidationError::EmptyOfferCode);
    }
    if draft.public_name.trim().is_empty() {
        return Err(OfferValidationError::EmptyPublicName);
    }
    if draft.sku.trim().is_empty() {
        return Err(OfferValidationError::EmptySku);
    }
    if draft.entitlement_plan.trim().is_empty() {
        return Err(OfferValidationError::EmptyEntitlementPlan);
    }
    if draft.tax_basis.trim().is_empty() {
        return Err(OfferValidationError::EmptyTaxBasis);
    }
    if source.product_branch_id != seller_branch_id {
        return Err(OfferValidationError::ProductNotInSellerBranch);
    }
    if source.price_list_branch_id != seller_branch_id {
        return Err(OfferValidationError::PriceListNotInSellerBranch);
    }
    if source.price_list_id != draft.price_list_id
        || source.price_list_item_list_id != draft.price_list_id
        || source.price_list_item_id != draft.price_list_item_id
    {
        return Err(OfferValidationError::ListItemNotInPriceList);
    }
    if source.price_list_item_product_id != Some(draft.product_id)
        || source.product_id != draft.product_id
    {
        return Err(OfferValidationError::ListItemNotForProduct);
    }
    if !source.product_active {
        return Err(OfferValidationError::ProductInactive);
    }
    if !source.price_list_active {
        return Err(OfferValidationError::PriceListInactive);
    }
    let offer_currency = normalize_currency(&draft.currency);
    let list_currency = normalize_currency(&source.price_list_currency);
    if currency_exponent(&offer_currency).is_none() {
        return Err(OfferValidationError::UnsupportedCurrency(offer_currency));
    }
    if offer_currency != list_currency {
        return Err(OfferValidationError::CurrencyMismatch {
            offer: offer_currency,
            price_list: list_currency,
        });
    }
    if source.min_quantity < 1 {
        return Err(OfferValidationError::InvalidMinQuantity);
    }
    if let Some(until) = draft.effective_until {
        if until <= draft.effective_from {
            return Err(OfferValidationError::InvalidEffectiveWindow);
        }
    }
    if let Some(list_until) = source.price_list_valid_until {
        if list_until < draft.effective_from.date_naive() || list_until < now.date_naive() {
            return Err(OfferValidationError::PriceListExpiresBeforeEffective);
        }
    }
    match to_minor_units(&source.unit_price, &offer_currency) {
        Ok(minor) if minor < 0 => Err(OfferValidationError::InvalidPrice(MoneyError::NegativeAmount)),
        Ok(_) => Ok(()),
        Err(error) => Err(OfferValidationError::InvalidPrice(error)),
    }
}

pub fn build_published_revision(
    offer_id: Uuid,
    seller_branch_id: Uuid,
    draft: &CloudOfferDraft,
    source: &OfferSourceSnapshot,
    revision: u64,
    published_at: DateTime<Utc>,
) -> Result<PublishedOfferRevision, OfferValidationError> {
    validate_offer_draft(draft, seller_branch_id, source, published_at)?;
    Ok(PublishedOfferRevision {
        id: Uuid::new_v4(),
        offer_id,
        seller_branch_id,
        offer_code: draft.offer_code.trim().to_string(),
        revision,
        published_at,
        public_name: draft.public_name.clone(),
        public_benefits: draft.public_benefits.clone(),
        sku: draft.sku.trim().to_string(),
        product_id: draft.product_id,
        price_list_id: draft.price_list_id,
        price_list_item_id: draft.price_list_item_id,
        entitlement_plan: draft.entitlement_plan.trim().to_string(),
        period: draft.period,
        currency: normalize_currency(&draft.currency),
        unit_price: Some(source.unit_price.clone()),
        min_quantity: source.min_quantity,
        effective_from: draft.effective_from,
        effective_until: draft.effective_until,
        trial: draft.trial.clone(),
        included_allowances: draft.included_allowances.clone(),
        allowed_addons: draft.allowed_addons.clone(),
        fulfillment_mode: draft.fulfillment_mode,
        tax_rate: source.tax_rate.clone(),
        tax_basis: draft.tax_basis.trim().to_string(),
        customer_group: source.price_list_customer_group.clone(),
        priority: source.price_list_priority,
        price_list_valid_from: source.price_list_valid_from,
        price_list_valid_until: source.price_list_valid_until,
        product_active: source.product_active,
        price_list_active: source.price_list_active,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfferAvailability {
    Available,
    Scheduled,
    Expired,
    Unavailable,
}

/// Public, cacheable projection. Internal costs, private list identifiers,
/// margins, unpublished rules and processor identifiers never appear here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicOffer {
    pub offer_code: String,
    pub revision: u64,
    pub public_name: String,
    pub public_benefits: Vec<String>,
    pub sku: String,
    pub entitlement_plan: String,
    pub interval: BillingPeriod,
    pub currency: String,
    pub unit_amount_minor: i64,
    pub tax_basis: String,
    pub trial_days: u32,
    pub included_allowances: Vec<String>,
    pub allowed_addons: Vec<String>,
    pub fulfillment_mode: FulfillmentMode,
    pub effective_from: DateTime<Utc>,
    pub effective_until: Option<DateTime<Utc>>,
    pub availability: OfferAvailability,
}

impl PublicOffer {
    pub fn from_revision(
        revision: &PublishedOfferRevision,
        now: DateTime<Utc>,
    ) -> Result<Self, OfferResolutionError> {
        let currency = normalize_currency(&revision.currency);
        currency_exponent(&currency)
            .ok_or_else(|| OfferResolutionError::UnsupportedCurrency(currency.clone()))?;
        let price = revision
            .unit_price
            .as_ref()
            .ok_or(OfferResolutionError::PriceMissing)?;
        let unit_amount_minor =
            to_minor_units(price, &currency).map_err(OfferResolutionError::from_money)?;
        if unit_amount_minor < 0 {
            return Err(OfferResolutionError::InvalidMoney(
                MoneyError::NegativeAmount.to_string(),
            ));
        }
        let availability = availability_of(revision, now);
        Ok(Self {
            offer_code: revision.offer_code.clone(),
            revision: revision.revision,
            public_name: revision.public_name.clone(),
            public_benefits: revision.public_benefits.clone(),
            sku: revision.sku.clone(),
            entitlement_plan: revision.entitlement_plan.clone(),
            interval: revision.period,
            currency,
            unit_amount_minor,
            tax_basis: revision.tax_basis.clone(),
            trial_days: revision.trial.days,
            included_allowances: revision.included_allowances.clone(),
            allowed_addons: revision.allowed_addons.clone(),
            fulfillment_mode: revision.fulfillment_mode,
            effective_from: revision.effective_from,
            effective_until: revision.effective_until,
            availability,
        })
    }
}

pub(super) fn list_is_current(revision: &PublishedOfferRevision, now: DateTime<Utc>) -> bool {
    let day = now.date_naive();
    if let Some(from) = revision.price_list_valid_from {
        if day < from {
            return false;
        }
    }
    if let Some(until) = revision.price_list_valid_until {
        if day > until {
            return false;
        }
    }
    true
}

fn availability_of(revision: &PublishedOfferRevision, now: DateTime<Utc>) -> OfferAvailability {
    if !revision.product_active || !revision.price_list_active || !list_is_current(revision, now) {
        return OfferAvailability::Unavailable;
    }
    if now < revision.effective_from {
        return OfferAvailability::Scheduled;
    }
    if let Some(until) = revision.effective_until {
        if now >= until {
            return OfferAvailability::Expired;
        }
    }
    OfferAvailability::Available
}

#[cfg(test)]
#[path = "offer_tests.rs"]
mod offer_tests;
