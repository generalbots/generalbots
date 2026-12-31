//! Verify the saved draft and its live Products inputs before preview or publication.
use super::*;
use crate::cloud_offers::{CloudOfferStore, OfferDraftRecord};
use std::sync::MutexGuard;

pub(super) fn load_source(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    seller: Uuid,
    draft: &CloudOfferDraft,
) -> Result<OfferSourceSnapshot, OfferApiError> {
    // Read all three records from the same snapshot without locking other sellers.
    let (product, list, item) = conn.build_transaction().repeatable_read().read_only()
        .run::<_, diesel::result::Error, _>(|conn| {
            let product = products::table
                .filter(products::branch_id.eq(seller))
                .filter(products::id.eq(draft.product_id))
                .first::<Product>(conn)?;
            let list = price_lists::table
                .filter(price_lists::branch_id.eq(seller))
                .filter(price_lists::id.eq(draft.price_list_id))
                .first::<PriceList>(conn)?;
            let item = price_list_items::table
                .filter(price_list_items::price_list_id.eq(list.id))
                .filter(price_list_items::product_id.eq(Some(product.id)))
                .filter(price_list_items::id.eq(draft.price_list_item_id))
                .first::<PriceListItem>(conn)?;
            Ok((product, list, item))
        })
        .optional()
        .map_err(|e| api_error_db(&locale_from_headers(headers), StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| offer_error(StatusCode::BAD_REQUEST, "price_list_item_missing", "Referenced price list item not found"))?;
    Ok(OfferSourceSnapshot {
        product_id: product.id,
        product_branch_id: product.branch_id,
        product_active: product.is_active,
        product_sku: product.sku.unwrap_or_default(),
        tax_rate: product.tax_rate,
        price_list_id: list.id,
        price_list_branch_id: list.branch_id,
        price_list_active: list.is_active,
        price_list_currency: list.currency,
        price_list_customer_group: list.customer_group,
        price_list_priority: if list.is_default { 100 } else { 0 },
        price_list_valid_from: list.valid_from,
        price_list_valid_until: list.valid_until,
        price_list_item_id: item.id,
        price_list_item_list_id: item.price_list_id,
        price_list_item_product_id: item.product_id,
        unit_price: item.price,
        min_quantity: item.min_quantity,
    })
}

pub(super) fn check_draft(
    store: &CloudOfferStore,
    seller: Uuid,
    id: Uuid,
    version: Option<Uuid>,
    expected: u64,
) -> Result<&OfferDraftRecord, OfferApiError> {
    let record = store.record(id).filter(|r| r.seller_branch_id == seller)
        .ok_or_else(|| store_error(CloudOfferStoreError::NotFound))?;
    if version != Some(record.draft_version) || expected != record.current_revision {
        return Err(store_error(CloudOfferStoreError::Conflict {
            expected,
            current: record.current_revision,
        }));
    }
    Ok(record)
}

fn reconcile_source_snapshot(
    store: &mut CloudOfferStore,
    seller: Uuid,
    body: &OfferActionBody,
    source: OfferSourceSnapshot,
    now: DateTime<Utc>,
    refresh_changed_source: bool,
) -> Result<(), OfferApiError> {
    let (current_revision, changed) = {
        let record = check_draft(store, seller, body.offer_id, body.draft_version, body.expected_revision)?;
        (record.current_revision, source != record.source)
    };
    if !changed {
        return Ok(());
    }
    if refresh_changed_source {
        store.refresh_source_snapshot(seller, body.offer_id, source, now).map_err(store_error)?;
        return Ok(());
    }
    Err(store_error(CloudOfferStoreError::Conflict {
        expected: body.expected_revision,
        current: current_revision,
    }))
}

pub(super) fn reviewed_store(
    state: &ProductsState,
    headers: &HeaderMap,
    seller: Uuid,
    body: &OfferActionBody,
    now: DateTime<Utc>,
    refresh_changed_source: bool,
) -> Result<MutexGuard<'static, CloudOfferStore>, OfferApiError> {
    let lock = || global_cloud_offer_store().lock().map_err(|_| {
        offer_error(StatusCode::INTERNAL_SERVER_ERROR, "offer_store_unavailable", "offer store unavailable")
    });
    // Never hold the process-wide store lock while waiting on the database.
    let draft = {
        let store = lock()?;
        check_draft(&store, seller, body.offer_id, body.draft_version, body.expected_revision)?.draft.clone()
    };
    let mut conn = state.pool.get()
        .map_err(|e| api_error_db(&locale_from_headers(headers), StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let source = load_source(&mut conn, headers, seller, &draft)?;
    let mut store = lock()?;
    reconcile_source_snapshot(&mut store, seller, body, source, now, refresh_changed_source)?;
    Ok(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bigdecimal::BigDecimal;
    use botbilling::commerce::{BillingPeriod, FulfillmentMode, TrialPolicy};
    use chrono::TimeZone;

    #[test]
    fn rotated_source_version_is_rejected_by_draft_review() {
        let seller = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).unwrap();
        let product = Uuid::new_v4();
        let list = Uuid::new_v4();
        let item = Uuid::new_v4();
        let draft = CloudOfferDraft {
            offer_code: "review-version".into(),
            public_name: "Review version".into(),
            public_benefits: vec![],
            sku: "review-version".into(),
            product_id: product,
            price_list_id: list,
            price_list_item_id: item,
            entitlement_plan: "review-version".into(),
            period: BillingPeriod::Monthly,
            currency: "USD".into(),
            effective_from: now - chrono::Duration::days(1),
            effective_until: Some(now + chrono::Duration::days(30)),
            trial: TrialPolicy { days: 0, requires_payment_method: false },
            included_allowances: vec![],
            allowed_addons: vec![],
            fulfillment_mode: FulfillmentMode::Provisioned,
            tax_basis: "exclusive".into(),
        };
        let source = OfferSourceSnapshot {
            product_id: product,
            product_branch_id: seller,
            product_active: true,
            product_sku: "review-version".into(),
            tax_rate: BigDecimal::from(0),
            price_list_id: list,
            price_list_branch_id: seller,
            price_list_active: true,
            price_list_currency: "USD".into(),
            price_list_customer_group: None,
            price_list_priority: 0,
            price_list_valid_from: Some((now - chrono::Duration::days(1)).date_naive()),
            price_list_valid_until: Some((now + chrono::Duration::days(30)).date_naive()),
            price_list_item_id: item,
            price_list_item_list_id: list,
            price_list_item_product_id: Some(product),
            unit_price: BigDecimal::from(699),
            min_quantity: 1,
        };
        let mut store = CloudOfferStore::new();
        let id = store.create_draft(seller, draft, source.clone(), now).unwrap();
        let old_version = store.record(id).unwrap().draft_version;
        let mut changed_source = source;
        changed_source.unit_price = BigDecimal::from(799);
        let body = OfferActionBody { offer_id: id, draft_version: Some(old_version), expected_revision: 0 };
        reconcile_source_snapshot(&mut store, seller, &body, changed_source, now, true).unwrap();

        assert!(check_draft(&store, seller, id, Some(old_version), 0).is_err());
        let new_version = store.record(id).unwrap().draft_version;
        assert!(check_draft(&store, seller, id, Some(new_version), 0).is_ok());

        let mut changed_again = store.record(id).unwrap().source.clone();
        changed_again.unit_price = BigDecimal::from(899);
        let current_body = OfferActionBody { draft_version: Some(new_version), ..body };
        assert!(reconcile_source_snapshot(&mut store, seller, &current_body, changed_again, now, false).is_err());
        let unchanged = store.record(id).unwrap();
        assert_eq!(unchanged.draft_version, new_version);
        assert_eq!(unchanged.source.unit_price, BigDecimal::from(799));
    }
}
