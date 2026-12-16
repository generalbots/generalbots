//! Immutable server-computed quote snapshots.

use super::money::{
    apply_tax_rate, checked_add_minor, checked_mul_minor, currency_exponent, normalize_currency,
    MoneyError,
};
use super::offer::{BillingPeriod, PublishedOfferRevision};
use super::resolver::ResolvedOffer;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::quote_snapshot::QuoteSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxStatus {
    Taxable,
    Exempt,
    ReverseCharge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteStatus {
    Draft,
    Review,
    Accepted,
    Consumed,
    Expired,
    Superseded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuoteLineKind {
    Recurring,
    OneTime,
    Addon,
    SetupFee,
    Discount,
    Tax,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuoteLine {
    pub kind: QuoteLineKind,
    pub code: String,
    pub description: String,
    pub quantity: i64,
    pub unit_amount_minor: i64,
    pub amount_minor: i64,
    pub recurring: bool,
    pub tax_basis: String,
    pub source_product_id: Option<Uuid>,
    pub source_price_list_id: Option<Uuid>,
    pub source_price_list_item_id: Option<Uuid>,
    pub applied_rule_revision: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuoteAddon {
    pub code: String,
    pub description: String,
    pub amount_minor: i64,
    pub recurring: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuoteInput {
    pub quote_id: Uuid,
    pub quote_revision: u32,
    pub customer_account_branch_id: Uuid,
    pub customer_account_org_id: Uuid,
    pub customer_email: String,
    pub seller_branch_id: Uuid,
    pub seller_name: String,
    pub legal_issuer: String,
    pub resolved: ResolvedOffer,
    pub quantity: i64,
    pub currency: String,
    pub region: Option<String>,
    pub tax_status: TaxStatus,
    pub addons: Vec<QuoteAddon>,
    pub setup_fee_minor: i64,
    pub discount_minor: i64,
    pub promotion_code: Option<String>,
    pub terms_version: String,
    pub valid_until: DateTime<Utc>,
    pub now: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteError {
    InvalidQuantity,
    MissingAccount,
    MissingSeller,
    MissingTermsVersion,
    CurrencyMismatch { requested: String, offer: String },
    PeriodMismatch,
    OfferNotActiveAtInstant,
    AddonNotAllowed(String),
    NegativeAmount,
    DiscountExceedsSubtotal,
    InvalidValidityWindow,
    UnsupportedCurrency(String),
    Money(String),
}

impl From<MoneyError> for QuoteError {
    fn from(error: MoneyError) -> Self {
        match error {
            MoneyError::UnsupportedCurrency(code) => Self::UnsupportedCurrency(code),
            other => Self::Money(other.to_string()),
        }
    }
}

fn add_period(start: DateTime<Utc>, period: BillingPeriod, trial_days: u32) -> Option<NaiveDate> {
    if !period.is_recurring() {
        return None;
    }
    let days = if trial_days > 0 {
        i64::from(trial_days)
    } else {
        match period {
            BillingPeriod::Monthly => 30,
            BillingPeriod::Yearly => 365,
            BillingPeriod::OneTime => 0,
        }
    };
    Some((start + chrono::Duration::days(days)).date_naive())
}

fn revision_is_active(revision: &PublishedOfferRevision, now: DateTime<Utc>) -> bool {
    if !revision.product_active || !revision.price_list_active {
        return false;
    }
    if now < revision.effective_from {
        return false;
    }
    if let Some(until) = revision.effective_until {
        if now >= until {
            return false;
        }
    }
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

/// Compute an immutable quote snapshot from a resolved offer revision.
/// Every amount is server-computed and converted once to the currency minor
/// unit with checked arithmetic.
pub fn compute_quote(input: QuoteInput) -> Result<QuoteSnapshot, QuoteError> {
    if input.customer_account_branch_id.is_nil() || input.customer_account_org_id.is_nil() {
        return Err(QuoteError::MissingAccount);
    }
    if input.seller_branch_id.is_nil()
        || input.seller_name.trim().is_empty()
        || input.legal_issuer.trim().is_empty()
    {
        return Err(QuoteError::MissingSeller);
    }
    if input.terms_version.trim().is_empty() {
        return Err(QuoteError::MissingTermsVersion);
    }
    if input.quantity < 1 {
        return Err(QuoteError::InvalidQuantity);
    }
    if input.valid_until <= input.now {
        return Err(QuoteError::InvalidValidityWindow);
    }
    let currency = normalize_currency(&input.currency);
    currency_exponent(&currency).ok_or_else(|| QuoteError::UnsupportedCurrency(currency.clone()))?;

    let revision = input.resolved.revision;
    if revision.seller_branch_id != input.seller_branch_id {
        return Err(QuoteError::MissingSeller);
    }
    let offer_currency = normalize_currency(&revision.currency);
    if offer_currency != currency {
        return Err(QuoteError::CurrencyMismatch {
            requested: currency,
            offer: offer_currency,
        });
    }
    if input.quantity < i64::from(revision.min_quantity) {
        return Err(QuoteError::InvalidQuantity);
    }
    if !revision_is_active(&revision, input.now) {
        return Err(QuoteError::OfferNotActiveAtInstant);
    }
    if input.discount_minor < 0 || input.setup_fee_minor < 0 {
        return Err(QuoteError::NegativeAmount);
    }
    if input.resolved.unit_amount_minor < 0 {
        return Err(QuoteError::NegativeAmount);
    }
    for addon in &input.addons {
        if addon.amount_minor < 0 {
            return Err(QuoteError::NegativeAmount);
        }
        if !revision
            .allowed_addons
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(addon.code.trim()))
        {
            return Err(QuoteError::AddonNotAllowed(addon.code.clone()));
        }
    }

    let main_amount = checked_mul_minor(input.resolved.unit_amount_minor, input.quantity)?;
    let mut recurring_base = if revision.period.is_recurring() {
        main_amount
    } else {
        0
    };
    let mut one_time_base = if revision.period.is_recurring() {
        0
    } else {
        main_amount
    };
    let mut lines = vec![QuoteLine {
        kind: if revision.period.is_recurring() {
            QuoteLineKind::Recurring
        } else {
            QuoteLineKind::OneTime
        },
        code: revision.offer_code.clone(),
        description: revision.public_name.clone(),
        quantity: input.quantity,
        unit_amount_minor: input.resolved.unit_amount_minor,
        amount_minor: main_amount,
        recurring: revision.period.is_recurring(),
        tax_basis: revision.tax_basis.clone(),
        source_product_id: Some(revision.product_id),
        source_price_list_id: Some(revision.price_list_id),
        source_price_list_item_id: Some(revision.price_list_item_id),
        applied_rule_revision: Some(revision.revision),
    }];
    for addon in &input.addons {
        if addon.recurring && revision.period.is_recurring() {
            recurring_base = recurring_base
                .checked_add(addon.amount_minor)
                .ok_or_else(|| QuoteError::Money(MoneyError::Overflow.to_string()))?;
        } else {
            one_time_base = one_time_base
                .checked_add(addon.amount_minor)
                .ok_or_else(|| QuoteError::Money(MoneyError::Overflow.to_string()))?;
        }
        lines.push(QuoteLine {
            kind: QuoteLineKind::Addon,
            code: addon.code.clone(),
            description: addon.description.clone(),
            quantity: 1,
            unit_amount_minor: addon.amount_minor,
            amount_minor: addon.amount_minor,
            recurring: addon.recurring && revision.period.is_recurring(),
            tax_basis: revision.tax_basis.clone(),
            source_product_id: None,
            source_price_list_id: None,
            source_price_list_item_id: None,
            applied_rule_revision: Some(revision.revision),
        });
    }
    one_time_base = one_time_base
        .checked_add(input.setup_fee_minor)
        .ok_or_else(|| QuoteError::Money(MoneyError::Overflow.to_string()))?;
    if input.setup_fee_minor > 0 {
        lines.push(QuoteLine {
            kind: QuoteLineKind::SetupFee,
            code: "setup_fee".into(),
            description: "Setup fee".into(),
            quantity: 1,
            unit_amount_minor: input.setup_fee_minor,
            amount_minor: input.setup_fee_minor,
            recurring: false,
            tax_basis: revision.tax_basis.clone(),
            source_product_id: None,
            source_price_list_id: None,
            source_price_list_item_id: None,
            applied_rule_revision: Some(revision.revision),
        });
    }
    let subtotal = checked_add_minor(&[recurring_base, one_time_base])?;
    if input.discount_minor > subtotal {
        return Err(QuoteError::DiscountExceedsSubtotal);
    }
    // Apply discounts to one-time charges first (setup fees and one-time
    // add-ons), then to recurring charges. Each taxable bucket is rounded
    // once in minor units after the discount is allocated.
    let discount_on_one_time = input.discount_minor.min(one_time_base);
    let discount_on_recurring = input.discount_minor - discount_on_one_time;
    let recurring_after_discount = recurring_base - discount_on_recurring;
    let one_time_after_discount = one_time_base - discount_on_one_time;
    if input.discount_minor > 0 {
        lines.push(QuoteLine {
            kind: QuoteLineKind::Discount,
            code: input
                .promotion_code
                .clone()
                .unwrap_or_else(|| "discount".into()),
            description: "Discount".into(),
            quantity: 1,
            unit_amount_minor: -input.discount_minor,
            amount_minor: -input.discount_minor,
            recurring: discount_on_recurring > 0 && revision.period.is_recurring(),
            tax_basis: revision.tax_basis.clone(),
            source_product_id: None,
            source_price_list_id: None,
            source_price_list_item_id: None,
            applied_rule_revision: Some(revision.revision),
        });
    }
    let (recurring_tax, one_time_tax) = match input.tax_status {
        TaxStatus::Taxable => (
            apply_tax_rate(recurring_after_discount, &revision.tax_rate)?,
            apply_tax_rate(one_time_after_discount, &revision.tax_rate)?,
        ),
        TaxStatus::Exempt | TaxStatus::ReverseCharge => (0, 0),
    };
    let tax_minor = checked_add_minor(&[recurring_tax, one_time_tax])?;
    if tax_minor > 0 {
        lines.push(QuoteLine {
            kind: QuoteLineKind::Tax,
            code: "tax".into(),
            description: format!("Tax ({})", revision.tax_basis),
            quantity: 1,
            unit_amount_minor: tax_minor,
            amount_minor: tax_minor,
            recurring: revision.period.is_recurring() && recurring_after_discount > 0,
            tax_basis: revision.tax_basis.clone(),
            source_product_id: None,
            source_price_list_id: None,
            source_price_list_item_id: None,
            applied_rule_revision: Some(revision.revision),
        });
    }
    let recurring_total = checked_add_minor(&[recurring_after_discount, recurring_tax])?;
    let one_time_total = checked_add_minor(&[one_time_after_discount, one_time_tax])?;
    let total_minor = checked_add_minor(&[recurring_total, one_time_total])?;
    let trial_days = revision.trial.days;
    let in_trial = trial_days > 0 && revision.period.is_recurring();
    let due_now_minor = if in_trial { one_time_total } else { total_minor };
    let recurring_amount_minor = if revision.period.is_recurring() {
        recurring_total
    } else {
        0
    };
    let next_charge_date = add_period(input.now, revision.period, trial_days);

    Ok(QuoteSnapshot {
        quote_id: input.quote_id,
        quote_revision: input.quote_revision,
        customer_account_branch_id: input.customer_account_branch_id,
        customer_account_org_id: input.customer_account_org_id,
        customer_email: input.customer_email,
        seller_branch_id: input.seller_branch_id,
        seller_name: input.seller_name,
        legal_issuer: input.legal_issuer,
        offer_id: revision.offer_id,
        offer_revision: revision.revision,
        offer_code: revision.offer_code,
        sku: revision.sku,
        entitlement_plan: revision.entitlement_plan,
        product_id: revision.product_id,
        price_list_id: revision.price_list_id,
        price_list_item_id: revision.price_list_item_id,
        period: revision.period,
        quantity: input.quantity,
        currency,
        unit_amount_minor: input.resolved.unit_amount_minor,
        subtotal_minor: subtotal,
        discount_minor: input.discount_minor,
        tax_minor,
        total_minor,
        due_now_minor,
        recurring_amount_minor,
        next_charge_date,
        trial_days,
        tax_status: input.tax_status,
        tax_basis: revision.tax_basis,
        region: input.region,
        promotion_code: input.promotion_code,
        lines,
        terms_version: input.terms_version,
        issued_at: input.now,
        valid_until: input.valid_until,
        status: QuoteStatus::Review,
        accepted_at: None,
        idempotency_key: None,
    })
}

#[cfg(test)]
#[path = "quote_tests.rs"]
mod quote_tests;
