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

pub(super) fn reviewed_store(
    state: &ProductsState,
    headers: &HeaderMap,
    seller: Uuid,
    body: &OfferActionBody,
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
    let store = lock()?;
    let record = check_draft(&store, seller, body.offer_id, body.draft_version, body.expected_revision)?;
    if source != record.source {
        return Err(store_error(CloudOfferStoreError::Conflict {
            expected: body.expected_revision,
            current: record.current_revision,
        }));
    }
    Ok(store)
}
