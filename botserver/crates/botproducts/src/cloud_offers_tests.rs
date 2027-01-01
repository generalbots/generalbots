use super::*;
use botbilling::commerce::{
    legacy_offer_seeds, normalize_currency, BillingPeriod, CloudOfferDraft, FulfillmentMode,
    OfferAvailability, OfferResolutionError, OfferResolutionRequest, OfferSourceSnapshot,
    OfferValidationError, TrialPolicy,
};
use bigdecimal::BigDecimal;
use chrono::{TimeZone, Utc};
use std::str::FromStr;

fn dec(text: &str) -> BigDecimal {
    BigDecimal::from_str(text).expect("valid decimal")
}

pub(super) fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

fn draft(code: &str, currency: &str) -> CloudOfferDraft {
    CloudOfferDraft {
        offer_code: code.into(),
        public_name: format!("Shared {code}"),
        public_benefits: vec!["Chat".into()],
        sku: "shared".into(),
        product_id: Uuid::from_bytes([1; 16]),
        price_list_id: Uuid::from_bytes([2; 16]),
        price_list_item_id: Uuid::from_bytes([3; 16]),
        entitlement_plan: "shared".into(),
        period: BillingPeriod::Monthly,
        currency: currency.into(),
        effective_from: now() - chrono::Duration::days(10),
        effective_until: Some(now() + chrono::Duration::days(300)),
        trial: TrialPolicy {
            days: 14,
            requires_payment_method: false,
        },
        included_allowances: vec!["5 bots".into()],
        allowed_addons: vec!["storage_50gb".into()],
        fulfillment_mode: FulfillmentMode::Provisioned,
        tax_basis: "exclusive".into(),
    }
}

fn seller_product(seller: Uuid) -> Uuid {
    Uuid::from_bytes(seller.into_bytes())
}

fn source(seller: Uuid, currency: &str, price: &str, group: Option<&str>) -> OfferSourceSnapshot {
    OfferSourceSnapshot {
        product_id: seller_product(seller),
        product_branch_id: seller,
        product_active: true,
        product_sku: "shared".into(),
        tax_rate: dec("0.075"),
        price_list_id: Uuid::from_bytes([2; 16]),
        price_list_branch_id: seller,
        price_list_active: true,
        price_list_currency: currency.into(),
        price_list_customer_group: group.map(str::to_string),
        price_list_priority: 0,
        price_list_valid_from: Some((now() - chrono::Duration::days(10)).date_naive()),
        price_list_valid_until: Some((now() + chrono::Duration::days(300)).date_naive()),
        price_list_item_id: Uuid::from_bytes([3; 16]),
        price_list_item_list_id: Uuid::from_bytes([2; 16]),
        price_list_item_product_id: Some(seller_product(seller)),
        unit_price: dec(price),
        min_quantity: 1,
    }
}

fn bind_draft(mut draft: CloudOfferDraft, seller: Uuid) -> CloudOfferDraft {
    let product = seller_product(seller);
    draft.product_id = product;
    draft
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

pub(super) fn publish(
    store: &mut CloudOfferStore,
    seller: Uuid,
    code: &str,
    currency: &str,
    price: &str,
    group: Option<&str>,
) -> Uuid {
    let draft = bind_draft(draft(code, currency), seller);
    let source = source(seller, currency, price, group);
    let id = store
        .create_draft(seller, draft, source, now())
        .expect("draft created");
    store
        .publish(seller, id, 0, now())
        .expect("offer published");
    id
}

#[test]
fn two_providers_publish_same_sku_at_different_prices_and_republish_isolated() {
    let seller_a = Uuid::new_v4();
    let seller_b = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    publish(&mut store, seller_a, "shared-a", "USD", "3.99", None);
    let b = publish(&mut store, seller_b, "shared-b", "USD", "6.99", None);

    assert_eq!(store.resolve(&request(seller_a, "usd")).map(|r| r.unit_amount_minor), Ok(399));
    assert_eq!(store.resolve(&request(seller_b, "usd")).map(|r| r.unit_amount_minor), Ok(699));
    let old_b = store.revision(seller_b, "shared-b", 1).cloned().expect("b rev1");
    assert_eq!(old_b.revision, 1);

    // Seller B edits its draft and publishes revision 2 at 7.99.
    let record = store.record(b).expect("b record").clone();
    let mut new_draft = record.draft.clone();
    new_draft.public_name = "Shared B v2".into();
    let mut new_source = record.source.clone();
    new_source.unit_price = dec("7.99");
    store
        .update_draft(seller_b, b, 1, new_draft, new_source, now())
        .expect("draft updated");
    // Unpublished edit must not change the public price yet.
    assert_eq!(store.resolve(&request(seller_b, "usd")).map(|r| r.unit_amount_minor), Ok(699));
    let outcome = store.publish(seller_b, b, 1, now()).expect("rev 2 published");
    assert_eq!(outcome.revision.revision, 2);
    assert_eq!(outcome.revision.unit_price.as_ref().map(|p| p.to_string()), Some("7.99".into()));

    assert_eq!(store.resolve(&request(seller_b, "usd")).map(|r| r.unit_amount_minor), Ok(799));
    assert_eq!(store.resolve(&request(seller_a, "usd")).map(|r| r.unit_amount_minor), Ok(399));
    assert_eq!(
        store.revision(seller_b, "shared-b", 1).and_then(|r| r.unit_price.as_ref()).map(|p| p.to_string()),
        Some("6.99".into())
    );
    assert_eq!(
        store.revision(seller_a, "shared-a", 1).and_then(|r| r.unit_price.as_ref()).map(|p| p.to_string()),
        Some("3.99".into())
    );
    assert_eq!(
        store.public_projection(seller_b, now()).first().map(|o| o.unit_amount_minor),
        Some(799)
    );
    assert_eq!(
        store.public_projection(seller_a, now()).first().map(|o| o.unit_amount_minor),
        Some(399)
    );
}

#[test]
fn concurrent_publish_one_revision_wins_and_other_conflicts() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let id = publish(&mut store, seller, "shared-a", "USD", "3.99", None);
    let record = store.record(id).expect("record").clone();
    let mut draft = record.draft.clone();
    draft.public_name = "Window 1".into();
    let mut source = record.source.clone();
    source.unit_price = dec("4.99");
    store.update_draft(seller, id, 1, draft, source, now()).expect("window 1 edit");

    let edited = store.record(id).expect("edited draft");
    assert_ne!(edited.draft_version, record.draft_version);
    assert_eq!(edited.current_revision, record.current_revision);
    assert_eq!(store.resolve(&request(seller, "usd")).map(|r| r.unit_amount_minor), Ok(399));

    let first = store.publish(seller, id, 1, now());
    assert!(first.is_ok());
    let second = store.publish(seller, id, 1, now());
    assert_eq!(
        second,
        Err(CloudOfferStoreError::Conflict {
            expected: 1,
            current: 2
        })
    );
    assert_eq!(store.resolve(&request(seller, "usd")).map(|r| r.unit_amount_minor), Ok(499));
}

#[test]
fn retiry_keeps_history_but_removes_public_price_and_invalidates_only_provider() {
    let seller_a = Uuid::new_v4();
    let seller_b = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    publish(&mut store, seller_a, "shared-a", "USD", "3.99", None);
    let b = publish(&mut store, seller_b, "shared-b", "USD", "6.99", None);
    let invalidation = store.retire(seller_b, b, 1, now()).expect("retired");
    assert!(invalidation.retired);
    assert_eq!(invalidation.seller_branch_id, seller_b);
    assert_eq!(store.resolve(&request(seller_b, "usd")), Err(OfferResolutionError::OfferNotFound));
    assert_eq!(store.resolve(&request(seller_a, "usd")).map(|r| r.unit_amount_minor), Ok(399));
    assert!(store.public_projection(seller_b, now()).is_empty());
    assert!(store.revision(seller_b, "shared-b", 1).is_some());
    assert_eq!(
        store.retire(seller_b, b, 1, now()),
        Err(CloudOfferStoreError::AlreadyRetired)
    );
}

#[test]
fn private_negotiated_list_never_enters_public_projection_but_resolves_for_group() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    publish(&mut store, seller, "shared-a", "USD", "3.99", None);
    publish(&mut store, seller, "vip-a", "USD", "2.49", Some("vip"));
    let projection = store.public_projection(seller, now());
    assert_eq!(projection.len(), 1);
    assert_eq!(projection[0].offer_code, "shared-a");
    let mut vip_req = request(seller, "usd");
    assert_eq!(store.resolve(&vip_req).map(|r| r.unit_amount_minor), Ok(399));
    vip_req.customer_group = Some("vip".into());
    assert_eq!(store.resolve(&vip_req).map(|r| r.unit_amount_minor), Ok(249));
}

#[test]
fn preview_flags_overlaps_and_reports_final_price_and_group() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    publish(&mut store, seller, "shared-a", "USD", "3.99", None);
    let draft = bind_draft(draft("shared-b", "USD"), seller);
    let id = store
        .create_draft(seller, draft, source(seller, "USD", "4.99", None), now())
        .expect("second draft");
    let preview = store.preview(seller, id, now()).expect("preview");
    assert_eq!(preview.final_unit_amount_minor, 499);
    assert_eq!(preview.period, BillingPeriod::Monthly);
    assert_eq!(preview.next_revision, 1);
    assert_eq!(preview.selling_branch_id, seller);
    assert_eq!(preview.overlaps.len(), 1);
    assert_eq!(preview.overlaps[0].other_offer_code, "shared-a");
}

#[test]
fn refreshed_products_source_is_used_by_preview_and_publish_without_rewriting_history() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let id = publish(&mut store, seller, "shared-a", "USD", "6.99", None);
    let historical = store.revision(seller, "shared-a", 1).cloned().expect("revision one");

    let mut current_source = store.record(id).expect("record").source.clone();
    current_source.unit_price = dec("7.99");
    let old_draft_version = store.record(id).expect("record").draft_version;
    assert!(store.refresh_source_snapshot(seller, id, current_source.clone(), now()).expect("refresh"));
    let refreshed = store.record(id).expect("record after refresh");
    assert_ne!(refreshed.draft_version, old_draft_version, "source changes invalidate prior preview and publish versions");
    assert_eq!(refreshed.current_revision, 1, "refresh does not publish");
    assert_eq!(store.preview(seller, id, now()).expect("preview").final_unit_amount_minor, 799);
    assert!(refreshed.has_unpublished_changes);

    let outcome = store.publish(seller, id, 1, now()).expect("publish refreshed source");
    assert_eq!(outcome.revision.unit_price.as_ref().map(|price| price.to_string()), Some("7.99".into()));
    assert_eq!(store.revision_for_offer(seller, id, 1), Some(&historical));
    assert_eq!(store.resolve(&request(seller, "USD")).map(|resolved| resolved.unit_amount_minor), Ok(799));
}

#[test]
fn refreshed_source_cannot_cross_seller_or_replace_source_with_invalid_rows() {
    let seller = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let id = publish(&mut store, seller, "shared-a", "USD", "6.99", None);
    let original = store.record(id).expect("record").source.clone();

    assert_eq!(
        store.refresh_source_snapshot(other, id, original.clone(), now()),
        Err(CloudOfferStoreError::NotFound)
    );
    let mut invalid = original.clone();
    invalid.price_list_branch_id = other;
    assert_eq!(
        store.refresh_source_snapshot(seller, id, invalid, now()),
        Err(CloudOfferStoreError::Validation(OfferValidationError::PriceListNotInSellerBranch))
    );
    assert_eq!(store.record(id).expect("record").source, original);
}

#[test]
fn expired_incompatible_and_wrong_branch_items_cannot_publish_or_price() {
    let seller = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let draft = bind_draft(draft("shared-a", "USD"), seller);

    let mut wrong_branch_product = source(seller, "USD", "3.99", None);
    wrong_branch_product.product_branch_id = other;
    assert_eq!(
        store.create_draft(seller, draft.clone(), wrong_branch_product, now()),
        Err(CloudOfferStoreError::Validation(
            OfferValidationError::ProductNotInSellerBranch
        ))
    );

    let mut wrong_currency = source(seller, "EUR", "3.99", None);
    wrong_currency.price_list_branch_id = seller;
    assert_eq!(
        store.create_draft(seller, draft.clone(), wrong_currency, now()),
        Err(CloudOfferStoreError::Validation(
            OfferValidationError::CurrencyMismatch {
                offer: "USD".into(),
                price_list: "EUR".into()
            }
        ))
    );

    let mut expired = source(seller, "USD", "3.99", None);
    expired.price_list_valid_until = Some((now() - chrono::Duration::days(1)).date_naive());
    assert_eq!(
        store.create_draft(seller, draft, expired, now()),
        Err(CloudOfferStoreError::Validation(
            OfferValidationError::PriceListExpiresBeforeEffective
        ))
    );
}

#[test]
fn non_two_decimal_currency_public_price_uses_minor_units() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    publish(&mut store, seller, "shared-jpy", "JPY", "399", None);
    let public = store.public_projection(seller, now());
    assert_eq!(public[0].unit_amount_minor, 399);
    assert_eq!(normalize_currency(&public[0].currency), "JPY");
    assert_eq!(public[0].availability, OfferAvailability::Available);
}

#[test]
fn historical_revisions_survive_a_draft_code_rename() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let id = publish(&mut store, seller, "shared-a", "USD", "3.99", None);
    let record = store.record(id).expect("record").clone();
    let mut renamed = record.draft.clone();
    renamed.offer_code = "shared-b".into();
    let mut source = record.source.clone();
    source.unit_price = dec("4.99");
    store
        .update_draft(seller, id, 1, renamed, source, now())
        .expect("rename draft");
    let outcome = store.publish(seller, id, 1, now()).expect("publish rev 2");
    assert_eq!(outcome.revision.revision, 2);

    assert_eq!(
        store
            .revision(seller, "shared-a", 1)
            .and_then(|rev| rev.unit_price.as_ref())
            .map(|price| price.to_string()),
        Some("3.99".into())
    );
    assert_eq!(
        store
            .revision(seller, "shared-b", 2)
            .and_then(|rev| rev.unit_price.as_ref())
            .map(|price| price.to_string()),
        Some("4.99".into())
    );
    assert!(store.revision(seller, "shared-b", 1).is_none());
    assert_eq!(store.revision_for_offer(seller, id, 1).map(|rev| rev.revision), Some(1));
    assert_eq!(store.revision_for_offer(seller, id, 2).map(|rev| rev.revision), Some(2));
    assert!(store.revision_for_offer(seller, Uuid::new_v4(), 1).is_none());
    assert_eq!(
        store.resolve(&request(seller, "usd")).map(|resolved| resolved.revision.revision),
        Ok(2)
    );
}

#[test]
fn legacy_seed_failure_is_not_recorded_as_seeded() {
    let seller = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let seed = legacy_offer_seeds()
        .into_iter()
        .next()
        .expect("legacy seed");
    let draft = bind_draft(draft(&seed.offer_code, &seed.currency), seller);
    let mut invalid_source = source(seller, &seed.currency, "3.99", None);
    invalid_source.price_list_branch_id = other;
    let binding = LegacySeedBinding {
        draft,
        source: invalid_source,
    };
    assert_eq!(
        store.seed_legacy_once(seller, vec![binding], now()),
        Err(CloudOfferStoreError::Validation(
            OfferValidationError::PriceListNotInSellerBranch
        ))
    );
    assert!(!store.is_legacy_seeded(seller));
    assert!(store.offers_for_seller(seller).is_empty());
}

#[test]
fn legacy_drafts_seed_once_and_later_edits_are_preserved() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let seed = legacy_offer_seeds()
        .into_iter()
        .next()
        .expect("legacy seed");
    let mut draft = bind_draft(draft(&seed.offer_code, &seed.currency), seller);
    draft.public_name = seed.public_name.clone();
    draft.sku = seed.sku.clone();
    draft.entitlement_plan = seed.entitlement_plan.clone();
    draft.period = seed.period;
    draft.trial = seed.trial.clone();
    let binding = LegacySeedBinding {
        draft,
        source: source(seller, &seed.currency, "3.99", None),
    };
    let created = store
        .seed_legacy_once(seller, vec![binding.clone()], now())
        .expect("seed once");
    assert_eq!(created.len(), 1);
    assert!(store.is_legacy_seeded(seller));
    let id = created[0];
    let mut edited = store.record(id).expect("record").draft.clone();
    edited.public_name = "Seller edited".into();
    let record = store.record(id).expect("record").clone();
    store
        .update_draft(seller, id, 0, edited, record.source, now())
        .expect("edit seeded draft");
    let second = store.seed_legacy_once(seller, vec![binding], now()).expect("no-op seed");
    assert!(second.is_empty());
    assert_eq!(
        store.record(id).map(|r| r.draft.public_name.as_str()),
        Some("Seller edited")
    );
}

#[test]
fn signup_store_plan_comparison_and_checkout_share_one_resolver_revision() {
    let seller_a = Uuid::new_v4();
    let seller_b = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    publish(&mut store, seller_a, "shared-a", "USD", "3.99", None);
    publish(&mut store, seller_b, "shared-b", "USD", "6.99", None);

    // Every surface resolves the same published revision for its provider.
    let storefront_a = store
        .public_projection(seller_a, now())
        .into_iter()
        .next()
        .expect("public offer A");
    let signup_a = store.resolve(&request(seller_a, "usd")).expect("signup A");
    let comparison_a = store.resolve(&request(seller_a, "usd")).expect("plan comparison A");
    let checkout_a = store.resolve(&request(seller_a, "usd")).expect("checkout A");
    assert_eq!(storefront_a.revision, signup_a.revision.revision);
    assert_eq!(signup_a.revision.revision, comparison_a.revision.revision);
    assert_eq!(comparison_a.revision.revision, checkout_a.revision.revision);
    assert_eq!(storefront_a.unit_amount_minor, 399);
    assert_eq!(signup_a.unit_amount_minor, 399);
    assert_eq!(checkout_a.unit_amount_minor, 399);

    let signup_b = store.resolve(&request(seller_b, "usd")).expect("signup B");
    let storefront_b = store
        .public_projection(seller_b, now())
        .into_iter()
        .next()
        .expect("public offer B");
    assert_eq!(signup_b.unit_amount_minor, 699);
    assert_eq!(storefront_b.unit_amount_minor, 699);
    assert_eq!(storefront_b.revision, signup_b.revision.revision);
    assert_ne!(signup_a.revision.id, signup_b.revision.id);
}

#[test]
fn seller_snapshot_restores_index_and_revisions_and_rejects_another_seller() {
    let seller = Uuid::new_v4();
    let mut store = CloudOfferStore::new();
    let id = publish(&mut store, seller, "standard", "USD", "3.99", None);
    let payload = serde_json::to_value(store).expect("serialize offer history");
    assert!(persistence::restore_for_test(Uuid::new_v4(), payload.clone()).is_err());
    let restored = persistence::restore_for_test(seller, payload).expect("reload seller");
    assert_eq!(restored.revision(seller, "STANDARD", 1).map(|r| r.offer_id), Some(id));
    assert_eq!(restored.resolve(&request(seller, "USD")).map(|r| r.unit_amount_minor), Ok(399));
}
