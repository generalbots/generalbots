use super::*;
use crate::commerce::resolver::{
    resolve_offer, OfferResolutionError, OfferResolutionRequest,
};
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


fn revision(
    seller: Uuid,
    code: &str,
    currency: &str,
    price: Option<&str>,
    customer_group: Option<&str>,
    priority: i32,
) -> PublishedOfferRevision {
    PublishedOfferRevision {
        id: Uuid::new_v4(),
        offer_id: Uuid::new_v4(),
        seller_branch_id: seller,
        offer_code: code.to_string(),
        revision: 1,
        published_at: now(),
        public_name: format!("{code} name"),
        public_benefits: vec!["benefit".into()],
        sku: "shared".to_string(),
        product_id: Uuid::new_v4(),
        price_list_id: Uuid::new_v4(),
        price_list_item_id: Uuid::new_v4(),
        entitlement_plan: "shared".into(),
        period: BillingPeriod::Monthly,
        currency: currency.to_string(),
        unit_price: price.map(dec),
        min_quantity: 1,
        effective_from: now() - chrono::Duration::days(30),
        effective_until: Some(now() + chrono::Duration::days(30)),
        trial: TrialPolicy {
            days: 14,
            requires_payment_method: false,
        },
        included_allowances: vec!["5 bots".into()],
        allowed_addons: vec!["storage_50gb".into()],
        fulfillment_mode: FulfillmentMode::Provisioned,
        tax_rate: dec("0.075"),
        tax_basis: "exclusive".into(),
        customer_group: customer_group.map(str::to_string),
        priority,
        price_list_valid_from: Some((now() - chrono::Duration::days(60)).date_naive()),
        price_list_valid_until: Some((now() + chrono::Duration::days(60)).date_naive()),
        product_active: true,
        price_list_active: true,
    }
}

fn request(seller: Uuid, currency: &str) -> OfferResolutionRequest {
    OfferResolutionRequest {
        seller_branch_id: seller,
        sku: "shared".into(),
        period: BillingPeriod::Monthly,
        quantity: 1,
        currency: currency.into(),
        effective_at: now(),
        customer_group: None,
    }
}

#[test]
fn two_providers_publish_the_same_sku_at_different_prices() {
    let seller_a = Uuid::new_v4();
    let seller_b = Uuid::new_v4();
    let revisions = vec![
        revision(seller_a, "shared-a", "USD", Some("3.99"), None, 0),
        revision(seller_b, "shared-b", "USD", Some("6.99"), None, 0),
    ];
    let a = resolve_offer(&revisions, &request(seller_a, "usd")).expect("seller A price");
    let b = resolve_offer(&revisions, &request(seller_b, "usd")).expect("seller B price");
    assert_eq!(a.unit_amount_minor, 399);
    assert_eq!(b.unit_amount_minor, 699);
}

#[test]
fn another_sellers_offer_is_never_used_as_fallback() {
    let seller_a = Uuid::new_v4();
    let seller_b = Uuid::new_v4();
    let revisions = vec![revision(
        seller_b,
        "shared-b",
        "USD",
        Some("6.99"),
        None,
        0,
    )];
    assert_eq!(
        resolve_offer(&revisions, &request(seller_a, "usd")),
        Err(OfferResolutionError::OfferNotFound)
    );
    assert_eq!(
        resolve_offer(&revisions, &request(Uuid::nil(), "usd")),
        Err(OfferResolutionError::MissingSellerContext)
    );
}

#[test]
fn customer_specific_list_beats_public_list_and_ties_are_rejected() {
    let seller = Uuid::new_v4();
    let public = revision(seller, "public", "USD", Some("3.99"), None, 0);
    let vip = revision(seller, "vip", "USD", Some("2.49"), Some("vip"), 0);
    let revisions = vec![public, vip];

    let mut public_req = request(seller, "usd");
    assert_eq!(
        resolve_offer(&revisions, &public_req).map(|r| r.unit_amount_minor),
        Ok(399)
    );
    public_req.customer_group = Some("VIP".into());
    assert_eq!(
        resolve_offer(&revisions, &public_req).map(|r| r.unit_amount_minor),
        Ok(249)
    );

    // Two public offers at the same priority tie and must not pick a winner.
    let revisions = vec![
        revision(seller, "a", "USD", Some("3.99"), None, 0),
        revision(seller, "b", "USD", Some("4.99"), None, 0),
    ];
    assert_eq!(
        resolve_offer(&revisions, &request(seller, "usd")),
        Err(OfferResolutionError::AmbiguousTie {
            offer_codes: vec!["a".into(), "b".into()]
        })
    );
}

#[test]
fn wrong_currency_expired_and_future_offers_cannot_price() {
    let seller = Uuid::new_v4();
    let usd = revision(seller, "usd", "USD", Some("3.99"), None, 0);

    assert!(matches!(
        resolve_offer(std::slice::from_ref(&usd), &request(seller, "EUR")),
        Err(OfferResolutionError::CurrencyMismatch { .. })
    ));

    let mut expired = usd.clone();
    expired.effective_until = Some(now() - chrono::Duration::seconds(1));
    assert_eq!(
        resolve_offer(&[expired], &request(seller, "usd")),
        Err(OfferResolutionError::Expired)
    );

    let mut future = usd.clone();
    future.effective_from = now() + chrono::Duration::seconds(1);
    assert_eq!(
        resolve_offer(&[future], &request(seller, "usd")),
        Err(OfferResolutionError::NotYetEffective)
    );

    let mut expired_list = usd.clone();
    expired_list.price_list_valid_until = Some((now() - chrono::Duration::days(1)).date_naive());
    assert_eq!(
        resolve_offer(&[expired_list], &request(seller, "usd")),
        Err(OfferResolutionError::Unavailable)
    );

    let mut missing_price = usd;
    missing_price.unit_price = None;
    assert_eq!(
        resolve_offer(&[missing_price], &request(seller, "usd")),
        Err(OfferResolutionError::PriceMissing)
    );
}

#[test]
fn date_boundaries_are_inclusive_start_exclusive_end_and_list_until_inclusive() {
    let seller = Uuid::new_v4();
    let mut rev = revision(seller, "a", "USD", Some("3.99"), None, 0);
    let start = now();
    let end = start + chrono::Duration::days(1);
    rev.effective_from = start;
    rev.effective_until = Some(end);
    rev.price_list_valid_until = Some(end.date_naive());

    let mut req = request(seller, "usd");
    req.effective_at = start;
    assert!(resolve_offer(std::slice::from_ref(&rev), &req).is_ok());
    req.effective_at = end;
    assert_eq!(
        resolve_offer(&[rev], &req),
        Err(OfferResolutionError::Expired)
    );
}

#[test]
fn non_two_decimal_currency_resolves_to_smallest_unit() {
    let seller = Uuid::new_v4();
    let jpy = revision(seller, "jpy", "JPY", Some("399"), None, 0);
    let kwd = revision(seller, "kwd", "KWD", Some("1.234"), None, 0);
    assert_eq!(
        resolve_offer(std::slice::from_ref(&jpy), &request(seller, "jpy")).map(|r| r.unit_amount_minor),
        Ok(399)
    );
    assert_eq!(
        resolve_offer(&[kwd], &request(seller, "kwd")).map(|r| r.unit_amount_minor),
        Ok(1234)
    );
}

#[test]
fn latest_revision_of_an_offer_code_wins() {
    let seller = Uuid::new_v4();
    let mut old = revision(seller, "shared-a", "USD", Some("3.99"), None, 0);
    old.revision = 1;
    let mut new = old.clone();
    new.revision = 2;
    new.unit_price = Some(dec("4.99"));
    let resolved = resolve_offer(&[old, new], &request(seller, "usd")).expect("latest revision");
    assert_eq!(resolved.revision.revision, 2);
    assert_eq!(resolved.unit_amount_minor, 499);
}

#[test]
fn newer_revision_supersedes_older_currency_and_schedule() {
    let seller = Uuid::new_v4();
    let mut old = revision(seller, "shared-a", "USD", Some("3.99"), None, 0);
    old.revision = 1;

    let mut changed_currency = revision(seller, "shared-a", "EUR", Some("4.99"), None, 0);
    changed_currency.revision = 2;
    assert!(matches!(
        resolve_offer(&[old.clone(), changed_currency], &request(seller, "usd")),
        Err(OfferResolutionError::CurrencyMismatch { .. })
    ));

    let mut scheduled = old.clone();
    scheduled.revision = 2;
    scheduled.effective_from = now() + chrono::Duration::days(1);
    assert_eq!(
        resolve_offer(&[old, scheduled], &request(seller, "usd")),
        Err(OfferResolutionError::NotYetEffective)
    );
}

#[test]
fn public_projection_exposes_only_public_copy_and_amounts() {
    let seller = Uuid::new_v4();
    let rev = revision(seller, "shared-a", "USD", Some("3.99"), None, 0);
    let public = PublicOffer::from_revision(&rev, now()).expect("public projection");
    assert_eq!(public.unit_amount_minor, 399);
    assert_eq!(public.availability, OfferAvailability::Available);
    let json = serde_json::to_string(&public).expect("serialize");
    assert!(!json.contains("price_list_id"));
    assert!(!json.contains("product_id"));
    assert!(!json.contains("cost"));
    assert!(!json.contains("margin"));
}

#[test]
fn publish_validation_requires_same_seller_branch_and_currency() {
    let seller = Uuid::new_v4();
    let other = Uuid::new_v4();
    let draft = CloudOfferDraft {
        offer_code: "shared-a".into(),
        public_name: "Shared".into(),
        public_benefits: vec!["chat".into()],
        sku: "shared".into(),
        product_id: Uuid::new_v4(),
        price_list_id: Uuid::new_v4(),
        price_list_item_id: Uuid::new_v4(),
        entitlement_plan: "shared".into(),
        period: BillingPeriod::Monthly,
        currency: "usd".into(),
        effective_from: now(),
        effective_until: Some(now() + chrono::Duration::days(30)),
        trial: TrialPolicy {
            days: 14,
            requires_payment_method: false,
        },
        included_allowances: vec![],
        allowed_addons: vec![],
        fulfillment_mode: FulfillmentMode::Provisioned,
        tax_basis: "exclusive".into(),
    };
    let source = OfferSourceSnapshot {
        product_id: draft.product_id,
        product_branch_id: seller,
        product_active: true,
        product_sku: "shared".into(),
        tax_rate: dec("0.075"),
        price_list_id: draft.price_list_id,
        price_list_branch_id: seller,
        price_list_active: true,
        price_list_currency: "USD".into(),
        price_list_customer_group: None,
        price_list_priority: 0,
        price_list_valid_from: Some(now().date_naive()),
        price_list_valid_until: Some((now() + chrono::Duration::days(30)).date_naive()),
        price_list_item_id: draft.price_list_item_id,
        price_list_item_list_id: draft.price_list_id,
        price_list_item_product_id: Some(draft.product_id),
        unit_price: dec("3.99"),
        min_quantity: 1,
    };
    assert_eq!(validate_offer_draft(&draft, seller, &source, now()), Ok(()));

    let mut other_list_snapshot = source.clone();
    other_list_snapshot.price_list_id = Uuid::new_v4();
    assert_eq!(
        validate_offer_draft(&draft, seller, &other_list_snapshot, now()),
        Err(OfferValidationError::ListItemNotInPriceList)
    );

    let mut foreign_product = source.clone();
    foreign_product.product_branch_id = other;
    assert_eq!(
        validate_offer_draft(&draft, seller, &foreign_product, now()),
        Err(OfferValidationError::ProductNotInSellerBranch)
    );

    let mut foreign_list = source.clone();
    foreign_list.price_list_branch_id = other;
    assert_eq!(
        validate_offer_draft(&draft, seller, &foreign_list, now()),
        Err(OfferValidationError::PriceListNotInSellerBranch)
    );

    let mut wrong_currency = source.clone();
    wrong_currency.price_list_currency = "EUR".into();
    assert_eq!(
        validate_offer_draft(&draft, seller, &wrong_currency, now()),
        Err(OfferValidationError::CurrencyMismatch {
            offer: "USD".into(),
            price_list: "EUR".into()
        })
    );

    let mut expired_list = source;
    expired_list.price_list_valid_until = Some((now() - chrono::Duration::days(1)).date_naive());
    assert_eq!(
        validate_offer_draft(&draft, seller, &expired_list, now()),
        Err(OfferValidationError::PriceListExpiresBeforeEffective)
    );
}
