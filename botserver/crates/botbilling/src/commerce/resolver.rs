//! Single offer resolver shared by store, signup, plan comparison, quotes and checkout.

use super::money::{currency_exponent, normalize_currency, to_minor_units, MoneyError};
use super::offer::{list_is_current, BillingPeriod, PublishedOfferRevision};
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferResolutionRequest {
    pub seller_branch_id: Uuid,
    pub sku: String,
    pub period: BillingPeriod,
    pub quantity: i64,
    pub currency: String,
    pub effective_at: DateTime<Utc>,
    /// Server-derived eligibility group. Never accept this from a browser.
    pub customer_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedOffer {
    pub revision: PublishedOfferRevision,
    pub unit_amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferResolutionError {
    MissingSellerContext,
    OfferNotFound,
    Unavailable,
    CurrencyMismatch { expected: String, found: String },
    Expired,
    NotYetEffective,
    QuantityBelowMinimum { minimum: i32, requested: i64 },
    AmbiguousTie { offer_codes: Vec<String> },
    PriceMissing,
    UnsupportedCurrency(String),
    InvalidMoney(String),
}

impl OfferResolutionError {
    pub(crate) fn from_money(error: MoneyError) -> Self {
        match error {
            MoneyError::UnsupportedCurrency(c) => Self::UnsupportedCurrency(c),
            other => Self::InvalidMoney(other.to_string()),
        }
    }
}

fn group_key(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
}

/// The single resolver for every commercial surface.
///
/// * only the verified seller's revisions are considered — there is no
///   cross-seller fallback;
/// * a customer-specific published list wins over the public list;
/// * ties at the winning specificity/priority are refused;
/// * unpublished, expired, inactive and wrong-currency records never price.
pub fn resolve_offer(
    revisions: &[PublishedOfferRevision],
    request: &OfferResolutionRequest,
) -> Result<ResolvedOffer, OfferResolutionError> {
    if request.seller_branch_id.is_nil() {
        return Err(OfferResolutionError::MissingSellerContext);
    }
    let expected_currency = normalize_currency(&request.currency);
    if currency_exponent(&expected_currency).is_none() {
        return Err(OfferResolutionError::UnsupportedCurrency(expected_currency));
    }
    if request.quantity < 1 {
        return Err(OfferResolutionError::QuantityBelowMinimum {
            minimum: 1,
            requested: request.quantity,
        });
    }

    // Same seller + SKU + period; the latest revision of each offer code wins
    // even when the newest revision changed currency or availability, so an
    // older superseded revision can never keep pricing.
    let mut latest_by_code: std::collections::BTreeMap<String, &PublishedOfferRevision> =
        std::collections::BTreeMap::new();
    let mut any_for_sku = false;
    let mut found_currencies: Vec<String> = Vec::new();
    for revision in revisions {
        if revision.seller_branch_id != request.seller_branch_id {
            continue;
        }
        if !revision.sku.eq_ignore_ascii_case(request.sku.trim()) {
            continue;
        }
        if revision.period != request.period {
            continue;
        }
        any_for_sku = true;
        let currency = normalize_currency(&revision.currency);
        if currency != expected_currency && !found_currencies.contains(&currency) {
            found_currencies.push(currency);
        }
        match latest_by_code.get(&revision.offer_code) {
            Some(existing) if existing.revision >= revision.revision => {}
            _ => {
                latest_by_code.insert(revision.offer_code.clone(), revision);
            }
        }
    }
    if !any_for_sku {
        return Err(OfferResolutionError::OfferNotFound);
    }
    latest_by_code.retain(|_, revision| normalize_currency(&revision.currency) == expected_currency);
    if latest_by_code.is_empty() {
        found_currencies.sort();
        return Err(OfferResolutionError::CurrencyMismatch {
            expected: expected_currency,
            found: found_currencies.join(","),
        });
    }

    let requested_group = group_key(request.customer_group.as_deref());
    let mut eligible: Vec<&PublishedOfferRevision> = Vec::new();
    let mut saw_expired = false;
    let mut saw_not_yet = false;
    let mut saw_quantity = false;
    for revision in latest_by_code.values().copied() {
        if !revision.product_active
            || !revision.price_list_active
            || !list_is_current(revision, request.effective_at)
        {
            continue;
        }
        if request.effective_at < revision.effective_from {
            saw_not_yet = true;
            continue;
        }
        if let Some(until) = revision.effective_until {
            if request.effective_at >= until {
                saw_expired = true;
                continue;
            }
        }
        if request.quantity < i64::from(revision.min_quantity) {
            saw_quantity = true;
            continue;
        }
        let revision_group = group_key(revision.customer_group.as_deref());
        let matches = match (&revision_group, &requested_group) {
            (Some(list_group), Some(customer)) => list_group == customer,
            (None, _) => true,
            (Some(_), None) => false,
        };
        if matches {
            eligible.push(revision);
        }
    }
    if eligible.is_empty() {
        if saw_quantity {
            let minimum = latest_by_code
                .values()
                .map(|r| r.min_quantity)
                .min()
                .unwrap_or(1);
            return Err(OfferResolutionError::QuantityBelowMinimum {
                minimum,
                requested: request.quantity,
            });
        }
        if saw_expired {
            return Err(OfferResolutionError::Expired);
        }
        if saw_not_yet {
            return Err(OfferResolutionError::NotYetEffective);
        }
        return Err(OfferResolutionError::Unavailable);
    }

    let has_customer_specific = eligible
        .iter()
        .any(|r| group_key(r.customer_group.as_deref()).is_some());
    let mut pool: Vec<&PublishedOfferRevision> = if has_customer_specific {
        eligible
            .iter()
            .copied()
            .filter(|r| group_key(r.customer_group.as_deref()).is_some())
            .collect()
    } else {
        eligible
            .iter()
            .copied()
            .filter(|r| group_key(r.customer_group.as_deref()).is_none())
            .collect()
    };
    if pool.is_empty() {
        return Err(OfferResolutionError::OfferNotFound);
    }
    let best_priority = pool.iter().map(|r| r.priority).max().unwrap_or(i32::MIN);
    pool.retain(|r| r.priority == best_priority);
    if pool.len() > 1 {
        let mut codes: Vec<String> = pool.iter().map(|r| r.offer_code.clone()).collect();
        codes.sort();
        codes.dedup();
        return Err(OfferResolutionError::AmbiguousTie { offer_codes: codes });
    }
    let chosen = pool[0];
    let price = chosen
        .unit_price
        .as_ref()
        .ok_or(OfferResolutionError::PriceMissing)?;
    let unit_amount_minor =
        to_minor_units(price, &expected_currency).map_err(OfferResolutionError::from_money)?;
    if unit_amount_minor < 0 {
        return Err(OfferResolutionError::InvalidMoney(
            MoneyError::NegativeAmount.to_string(),
        ));
    }
    Ok(ResolvedOffer {
        revision: chosen.clone(),
        unit_amount_minor,
    })
}

