use super::*;
use crate::commerce::offer::{
    BillingPeriod, FulfillmentMode, PublishedOfferRevision, TrialPolicy,
};
use crate::commerce::resolver::ResolvedOffer;
use bigdecimal::BigDecimal;
use chrono::{TimeZone, Utc};
use std::str::FromStr;

fn dec(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).expect("valid decimal")
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

fn revision(period: BillingPeriod, price: &str, trial_days: u32) -> PublishedOfferRevision {
    PublishedOfferRevision {
        id: Uuid::new_v4(),
        offer_id: Uuid::new_v4(),
        seller_branch_id: Uuid::from_bytes([7; 16]),
        offer_code: "shared-a".into(),
        revision: 3,
        published_at: now() - chrono::Duration::days(2),
        public_name: "Shared".into(),
        public_benefits: vec!["chat".into()],
        sku: "shared".into(),
        product_id: Uuid::from_bytes([1; 16]),
        price_list_id: Uuid::from_bytes([2; 16]),
        price_list_item_id: Uuid::from_bytes([3; 16]),
        entitlement_plan: "shared".into(),
        period,
        currency: "USD".into(),
        unit_price: Some(dec(price)),
        min_quantity: 1,
        effective_from: now() - chrono::Duration::days(10),
        effective_until: Some(now() + chrono::Duration::days(300)),
        trial: TrialPolicy {
            days: trial_days,
            requires_payment_method: false,
        },
        included_allowances: vec!["5 bots".into()],
        allowed_addons: vec!["storage_50gb".into()],
        fulfillment_mode: FulfillmentMode::Provisioned,
        tax_rate: dec("0.075"),
        tax_basis: "exclusive".into(),
        customer_group: None,
        priority: 0,
        price_list_valid_from: Some((now() - chrono::Duration::days(10)).date_naive()),
        price_list_valid_until: Some((now() + chrono::Duration::days(300)).date_naive()),
        product_active: true,
        price_list_active: true,
    }
}

fn input(rev: PublishedOfferRevision, unit_amount_minor: i64) -> QuoteInput {
    QuoteInput {
        quote_id: Uuid::new_v4(),
        quote_revision: 1,
        customer_account_branch_id: Uuid::from_bytes([8; 16]),
        customer_account_org_id: Uuid::from_bytes([9; 16]),
        customer_email: "buyer@example.com".into(),
        seller_branch_id: Uuid::from_bytes([7; 16]),
        seller_name: "Seller A".into(),
        legal_issuer: "Seller A Ltda".into(),
        resolved: ResolvedOffer {
            revision: rev,
            unit_amount_minor,
        },
        quantity: 1,
        currency: "usd".into(),
        region: Some("BR".into()),
        tax_status: TaxStatus::Taxable,
        addons: vec![],
        setup_fee_minor: 0,
        discount_minor: 0,
        promotion_code: None,
        terms_version: "2026-12".into(),
        valid_until: now() + chrono::Duration::minutes(30),
        now: now(),
    }
}

#[test]
fn monthly_quote_computes_tax_and_recurrence_in_minor_units() {
    let quote = compute_quote(input(revision(BillingPeriod::Monthly, "3.99", 0), 399))
        .expect("monthly quote");
    assert_eq!(quote.unit_amount_minor, 399);
    assert_eq!(quote.subtotal_minor, 399);
    assert_eq!(quote.tax_minor, 30);
    assert_eq!(quote.total_minor, 429);
    assert_eq!(quote.due_now_minor, 429);
    assert_eq!(quote.recurring_amount_minor, 429);
    assert_eq!(quote.next_charge_date, Some((now() + chrono::Duration::days(30)).date_naive()));
    assert_eq!(quote.offer_revision, 3);
    assert_eq!(quote.product_id, Uuid::from_bytes([1; 16]));
    assert_eq!(quote.price_list_item_id, Uuid::from_bytes([3; 16]));
}

#[test]
fn yearly_quote_matches_twelve_month_multiplier_only_when_server_priced() {
    let quote = compute_quote(input(revision(BillingPeriod::Yearly, "39.90", 0), 3990))
        .expect("yearly quote");
    assert_eq!(quote.total_minor, 4289); // 3990 + 7.5% tax (299.25 -> 299)
    assert_eq!(quote.recurring_amount_minor, 4289);
    assert_eq!(quote.next_charge_date, Some((now() + chrono::Duration::days(365)).date_naive()));
}

#[test]
fn one_time_fee_addon_and_promotion_are_itemized() {
    let mut req = input(revision(BillingPeriod::Monthly, "3.99", 0), 399);
    req.setup_fee_minor = 500;
    req.addons.push(QuoteAddon {
        code: "storage_50gb".into(),
        description: "50GB".into(),
        amount_minor: 100,
        recurring: true,
    });
    req.discount_minor = 50;
    req.promotion_code = Some("LAUNCH".into());
    let quote = compute_quote(req).expect("itemized quote");
    assert_eq!(quote.subtotal_minor, 999);
    assert_eq!(quote.discount_minor, 50);
    // taxable base = 949; 949 * 7.5% = 71.175 -> 71
    assert_eq!(quote.tax_minor, 71);
    assert_eq!(quote.total_minor, 1020);
    assert!(quote.lines.iter().any(|l| l.kind == QuoteLineKind::SetupFee));
    assert!(quote.lines.iter().any(|l| l.kind == QuoteLineKind::Addon));
    assert!(quote.lines.iter().any(|l| l.kind == QuoteLineKind::Discount));
    assert_eq!(quote.promotion_code.as_deref(), Some("LAUNCH"));
}

#[test]
fn trial_defers_recurring_due_now_but_keeps_next_charge_date() {
    let mut req = input(revision(BillingPeriod::Monthly, "3.99", 14), 399);
    req.setup_fee_minor = 500;
    let quote = compute_quote(req).expect("trial quote");
    assert_eq!(quote.trial_days, 14);
    assert_eq!(quote.total_minor, 967);
    assert_eq!(quote.due_now_minor, 538);
    assert_eq!(quote.recurring_amount_minor, 429);
    assert_eq!(quote.next_charge_date, Some((now() + chrono::Duration::days(14)).date_naive()));
}

#[test]
fn exempt_tax_status_produces_no_tax_line() {
    let mut req = input(revision(BillingPeriod::Monthly, "3.99", 0), 399);
    req.tax_status = TaxStatus::Exempt;
    let quote = compute_quote(req).expect("exempt quote");
    assert_eq!(quote.tax_minor, 0);
    assert_eq!(quote.total_minor, 399);
    assert!(!quote.lines.iter().any(|l| l.kind == QuoteLineKind::Tax));
}

#[test]
fn invalid_currency_addon_discount_and_expiry_are_typed_errors() {
    let rev = revision(BillingPeriod::Monthly, "3.99", 0);
    let mut bad_currency = input(rev.clone(), 399);
    bad_currency.currency = "EUR".into();
    assert!(matches!(
        compute_quote(bad_currency),
        Err(QuoteError::CurrencyMismatch { .. })
    ));

    let mut bad_addon = input(rev.clone(), 399);
    bad_addon.addons.push(QuoteAddon {
        code: "gpu_unlimited".into(),
        description: "not allowed".into(),
        amount_minor: 0,
        recurring: true,
    });
    assert_eq!(
        compute_quote(bad_addon),
        Err(QuoteError::AddonNotAllowed("gpu_unlimited".into()))
    );

    let mut too_much_discount = input(rev.clone(), 399);
    too_much_discount.discount_minor = 400;
    assert_eq!(
        compute_quote(too_much_discount),
        Err(QuoteError::DiscountExceedsSubtotal)
    );

    let mut expired_validity = input(rev.clone(), 399);
    expired_validity.valid_until = now();
    assert_eq!(
        compute_quote(expired_validity),
        Err(QuoteError::InvalidValidityWindow)
    );

    let mut missing_seller = input(rev, 399);
    missing_seller.seller_branch_id = Uuid::nil();
    assert_eq!(compute_quote(missing_seller), Err(QuoteError::MissingSeller));
}

#[test]
fn discount_is_applied_to_one_time_charges_before_recurring() {
    let mut req = input(revision(BillingPeriod::Monthly, "3.99", 0), 399);
    req.setup_fee_minor = 200;
    req.discount_minor = 50;
    let quote = compute_quote(req).expect("discounted quote");
    // Recurring 399 unchanged; one-time 200 - 50 = 150.
    // Tax: 399 * 7.5% = 29.925 -> 30; 150 * 7.5% = 11.25 -> 11.
    assert_eq!(quote.recurring_amount_minor, 429);
    assert_eq!(quote.tax_minor, 41);
    assert_eq!(quote.total_minor, 590);
    let discount_line = quote
        .lines
        .iter()
        .find(|line| line.kind == QuoteLineKind::Discount)
        .expect("discount line");
    assert!(!discount_line.recurring);
}

#[test]
fn price_change_requires_renewed_consent_and_expiry_is_enforced() {
    let original = compute_quote(input(revision(BillingPeriod::Monthly, "3.99", 0), 399))
        .expect("original quote");
    let changed = compute_quote(input(revision(BillingPeriod::Monthly, "3.99", 0), 499))
        .expect("changed quote");
    assert!(original.requires_renewed_consent_for(&changed));
    let mut exempt = original.clone();
    exempt.tax_status = TaxStatus::Exempt;
    exempt.tax_minor = 0;
    exempt.total_minor = 399;
    exempt.due_now_minor = 399;
    exempt.recurring_amount_minor = 399;
    assert!(original.requires_renewed_consent_for(&exempt));
    assert!(!original.requires_renewed_consent_for(&original));
    assert!(!original.is_zero_value());
    assert!(original.is_expired(now() + chrono::Duration::minutes(31)));
    assert!(original.validate_for_review(now()).is_ok());
    assert!(original.validate_for_review(now() + chrono::Duration::minutes(31)).is_err());
}
