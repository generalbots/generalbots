//! HTTP handlers for Products-owned Cloud offer drafts and publication.

use super::*;
use crate::cloud_offers::{CloudOfferStore, CloudOfferStoreError};
use botbilling::commerce::{
    BillingPeriod, CloudOfferDraft, FulfillmentMode, OfferSourceSnapshot, TrialPolicy,
};
use serde::Deserialize;

pub type OfferApiError = (StatusCode, Json<serde_json::Value>);

fn offer_error(status: StatusCode, code: &str, message: &str) -> OfferApiError {
    (
        status,
        Json(serde_json::json!({
            "code": code,
            "error": message,
            "message": message,
        })),
    )
}

fn unavailable() -> OfferApiError {
    offer_error(StatusCode::SERVICE_UNAVAILABLE, "offer_store_unavailable", "offer store unavailable")
}

fn read_store(state: &ProductsState, seller: Uuid) -> Result<CloudOfferStore, OfferApiError> {
    let mut conn = state.pool.get().map_err(|_| unavailable())?;
    CloudOfferStore::load_seller(&mut conn, seller).map_err(|_| unavailable())
}

fn persist(
    conn: &mut diesel::PgConnection,
    seller: Uuid,
    store: &mut CloudOfferStore,
) -> Result<(), OfferApiError> {
    if !store.save_seller(conn, seller).map_err(|_| unavailable())? {
        return Err(offer_error(StatusCode::CONFLICT, "offer_conflict", "Reload the current seller catalog before saving."));
    }
    Ok(())
}

fn store_error(error: CloudOfferStoreError) -> OfferApiError {
    match error {
        CloudOfferStoreError::NotFound => offer_error(StatusCode::NOT_FOUND, "offer_not_found", "Offer not found"),
        CloudOfferStoreError::NotPublished => offer_error(StatusCode::CONFLICT, "offer_not_published", "Offer is not published"),
        CloudOfferStoreError::AlreadyRetired => offer_error(StatusCode::CONFLICT, "offer_retired", "Retired offers cannot be changed"),
        CloudOfferStoreError::Conflict { expected, current } => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "code": "offer_conflict",
                "error": "offer revision conflict; reload and review the current revision",
                "message": "offer revision conflict; reload and review the current revision",
                "expected_revision": expected,
                "current_revision": current,
            })),
        ),
        CloudOfferStoreError::Validation(error) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "code": "offer_validation_failed",
                "error": format!("{error:?}"),
                "message": format!("{error:?}"),
            })),
        ),
    }
}

#[derive(Debug, Deserialize)]
pub struct CloudOfferDraftBody {
    pub offer_id: Option<Uuid>,
    pub draft_version: Option<Uuid>,
    pub expected_revision: Option<u64>,
    pub offer_code: String,
    pub public_name: String,
    #[serde(default)]
    pub public_benefits: Vec<String>,
    pub sku: String,
    pub product_id: Uuid,
    pub price_list_id: Uuid,
    pub price_list_item_id: Uuid,
    pub entitlement_plan: String,
    pub period: String,
    pub currency: String,
    pub effective_from: Option<DateTime<Utc>>,
    pub effective_until: Option<DateTime<Utc>>,
    #[serde(default)]
    pub trial_days: u32,
    #[serde(default)]
    pub trial_requires_payment_method: bool,
    #[serde(default)]
    pub included_allowances: Vec<String>,
    #[serde(default)]
    pub allowed_addons: Vec<String>,
    pub fulfillment_mode: Option<String>,
    pub tax_basis: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OfferActionBody {
    pub offer_id: Uuid,
    pub draft_version: Option<Uuid>,
    pub expected_revision: u64,
}

fn parse_fulfillment(raw: Option<&str>) -> FulfillmentMode {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("manual") => FulfillmentMode::Manual,
        Some("license") => FulfillmentMode::License,
        _ => FulfillmentMode::Provisioned,
    }
}

#[path = "cloud_offers_review.rs"]
mod review;
use review::{check_draft, load_source, reviewed_store};

pub async fn save_cloud_offer_draft(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(body): Json<CloudOfferDraftBody>,
) -> Result<Json<serde_json::Value>, OfferApiError> {
    let seller_branch_id = verified_branch(&headers, &state.pool)
        .ok_or_else(|| offer_error(StatusCode::UNAUTHORIZED, "unauthorized", "verified seller branch required"))?;
    let period = BillingPeriod::parse(&body.period)
        .ok_or_else(|| offer_error(StatusCode::BAD_REQUEST, "invalid_period", "invalid billing period"))?;
    let now = Utc::now();
    let draft = CloudOfferDraft {
        offer_code: body.offer_code,
        public_name: body.public_name,
        public_benefits: body.public_benefits,
        sku: body.sku,
        product_id: body.product_id,
        price_list_id: body.price_list_id,
        price_list_item_id: body.price_list_item_id,
        entitlement_plan: body.entitlement_plan,
        period,
        currency: body.currency,
        effective_from: body.effective_from.unwrap_or(now),
        effective_until: body.effective_until,
        trial: TrialPolicy {
            days: body.trial_days,
            requires_payment_method: body.trial_requires_payment_method,
        },
        included_allowances: body.included_allowances,
        allowed_addons: body.allowed_addons,
        fulfillment_mode: parse_fulfillment(body.fulfillment_mode.as_deref()),
        tax_basis: body.tax_basis.unwrap_or_else(|| "exclusive".to_string()),
    };
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale_from_headers(&headers), StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let source = load_source(&mut conn, &headers, seller_branch_id, &draft)?;
    let mut store = CloudOfferStore::load_seller(&mut conn, seller_branch_id).map_err(|_| unavailable())?;
    let offer_id = match body.offer_id {
        Some(offer_id) => {
            let expected = body.expected_revision.ok_or_else(|| {
                offer_error(StatusCode::BAD_REQUEST, "missing_expected_revision", "expected_revision is required")
            })?;
            check_draft(&store, seller_branch_id, offer_id, body.draft_version, expected)?;
            store
                .update_draft(seller_branch_id, offer_id, expected, draft, source, now)
                .map_err(store_error)?;
            offer_id
        }
        None => store
            .create_draft(seller_branch_id, draft, source, now)
            .map_err(store_error)?,
    };
    persist(&mut conn, seller_branch_id, &mut store)?;
    let record = store
        .record(offer_id)
        .ok_or_else(|| offer_error(StatusCode::NOT_FOUND, "offer_not_found", "Offer not found"))?;
    Ok(Json(serde_json::json!({
        "offer_id": offer_id,
        "seller_branch_id": seller_branch_id,
        "offer_code": record.draft.offer_code,
        "draft_version": record.draft_version,
        "current_revision": record.current_revision,
        "state": format!("{:?}", record.state).to_lowercase(),
        "has_unpublished_changes": record.has_unpublished_changes,
    })))
}

pub async fn preview_cloud_offer(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(body): Json<OfferActionBody>,
) -> Result<Json<serde_json::Value>, OfferApiError> {
    let seller_branch_id = verified_branch(&headers, &state.pool)
        .ok_or_else(|| offer_error(StatusCode::UNAUTHORIZED, "unauthorized", "verified seller branch required"))?;
    let now = Utc::now();
    let store = reviewed_store(&state, &headers, seller_branch_id, &body, now, true)?;
    let preview = store
        .preview(seller_branch_id, body.offer_id, now)
        .map_err(store_error)?;
    let draft_version = store.record(body.offer_id)
        .filter(|record| record.seller_branch_id == seller_branch_id)
        .map(|record| record.draft_version)
        .ok_or_else(|| offer_error(StatusCode::NOT_FOUND, "offer_not_found", "Offer not found"))?;
    Ok(Json(serde_json::json!({
        "offer_code": preview.offer_code,
        "draft_version": draft_version,
        "next_revision": preview.next_revision,
        "public_name": preview.public_name,
        "public_benefits": preview.public_benefits,
        "period": preview.period.as_str(),
        "selling_branch_id": preview.selling_branch_id,
        "affected_customer_group": preview.affected_customer_group,
        "currency": preview.currency,
        "final_unit_amount_minor": preview.final_unit_amount_minor,
        "tax_basis": preview.tax_basis,
        "effective_from": preview.effective_from,
        "effective_until": preview.effective_until,
        "trial_days": preview.trial_days,
        "overlaps": preview.overlaps.iter().map(|flag| serde_json::json!({
            "offer_code": flag.offer_code,
            "other_offer_code": flag.other_offer_code,
            "reason": flag.reason,
        })).collect::<Vec<_>>(),
    })))
}

pub async fn publish_cloud_offer(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(body): Json<OfferActionBody>,
) -> Result<Json<serde_json::Value>, OfferApiError> {
    let seller_branch_id = verified_branch(&headers, &state.pool)
        .ok_or_else(|| offer_error(StatusCode::UNAUTHORIZED, "unauthorized", "verified seller branch required"))?;
    let now = Utc::now();
    let outcome = {
        let mut store = reviewed_store(&state, &headers, seller_branch_id, &body, now, false)?;
        let result = store
            .publish(seller_branch_id, body.offer_id, body.expected_revision, now)
            .map_err(store_error)?;
        let mut conn = state.pool.get().map_err(|_| unavailable())?;
        persist(&mut conn, seller_branch_id, &mut store)?;
        result
    };
    Ok(Json(serde_json::json!({
        "revision": outcome.revision,
        "invalidation": {
            "seller_branch_id": outcome.invalidation.seller_branch_id,
            "offer_code": outcome.invalidation.offer_code,
            "previous_revision": outcome.invalidation.previous_revision,
            "new_revision": outcome.invalidation.new_revision,
            "retired": outcome.invalidation.retired,
        },
    })))
}

pub async fn retire_cloud_offer(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(body): Json<OfferActionBody>,
) -> Result<Json<serde_json::Value>, OfferApiError> {
    let seller_branch_id = verified_branch(&headers, &state.pool)
        .ok_or_else(|| offer_error(StatusCode::UNAUTHORIZED, "unauthorized", "verified seller branch required"))?;
    let invalidation = {
        let mut store = read_store(&state, seller_branch_id)?;
        let result = store
            .retire(seller_branch_id, body.offer_id, body.expected_revision, Utc::now())
            .map_err(store_error)?;
        let mut conn = state.pool.get().map_err(|_| unavailable())?;
        persist(&mut conn, seller_branch_id, &mut store)?;
        result
    };
    Ok(Json(serde_json::json!({
        "seller_branch_id": invalidation.seller_branch_id,
        "offer_code": invalidation.offer_code,
        "new_revision": invalidation.new_revision,
        "retired": invalidation.retired,
    })))
}

pub async fn list_cloud_offers(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, OfferApiError> {
    let seller_branch_id = verified_branch(&headers, &state.pool)
        .ok_or_else(|| offer_error(StatusCode::UNAUTHORIZED, "unauthorized", "verified seller branch required"))?;
    let store = read_store(&state, seller_branch_id)?;
    let offers: Vec<serde_json::Value> = store
        .offers_for_seller(seller_branch_id)
        .into_iter()
        .map(|record| {
            serde_json::json!({
                "offer_id": record.offer_id,
                "offer_code": record.draft.offer_code,
                "public_name": record.draft.public_name,
                "sku": record.draft.sku,
                "period": record.draft.period,
                "currency": record.draft.currency,
                "draft_version": record.draft_version,
                "current_revision": record.current_revision,
                "state": format!("{:?}", record.state).to_lowercase(),
                "has_unpublished_changes": record.has_unpublished_changes,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "offers": offers })))
}

pub async fn get_cloud_offer_draft(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(offer_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, OfferApiError> {
    let seller_branch_id = verified_branch(&headers, &state.pool)
        .ok_or_else(|| offer_error(StatusCode::UNAUTHORIZED, "unauthorized", "verified seller branch required"))?;
    let store = read_store(&state, seller_branch_id)?;
    let record = store
        .record(offer_id)
        .filter(|record| record.seller_branch_id == seller_branch_id)
        .ok_or_else(|| offer_error(StatusCode::NOT_FOUND, "offer_not_found", "Offer not found"))?;
    Ok(Json(serde_json::json!({
        "offer_id": record.offer_id,
        "seller_branch_id": record.seller_branch_id,
        "draft_version": record.draft_version,
        "current_revision": record.current_revision,
        "state": format!("{:?}", record.state).to_lowercase(),
        "has_unpublished_changes": record.has_unpublished_changes,
        "draft": {
            "offer_code": record.draft.offer_code,
            "public_name": record.draft.public_name,
            "public_benefits": record.draft.public_benefits,
            "sku": record.draft.sku,
            "product_id": record.draft.product_id,
            "price_list_id": record.draft.price_list_id,
            "price_list_item_id": record.draft.price_list_item_id,
            "entitlement_plan": record.draft.entitlement_plan,
            "period": record.draft.period.as_str(),
            "currency": record.draft.currency,
            "effective_from": record.draft.effective_from,
            "effective_until": record.draft.effective_until,
            "trial_days": record.draft.trial.days,
            "trial_requires_payment_method": record.draft.trial.requires_payment_method,
            "included_allowances": record.draft.included_allowances,
            "allowed_addons": record.draft.allowed_addons,
            "fulfillment_mode": format!("{:?}", record.draft.fulfillment_mode).to_lowercase(),
            "tax_basis": record.draft.tax_basis
        }
    })))
}

pub async fn get_cloud_offer_revision(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path((offer_id, revision)): Path<(Uuid, u64)>,
) -> Result<Json<serde_json::Value>, OfferApiError> {
    let seller_branch_id = verified_branch(&headers, &state.pool)
        .ok_or_else(|| offer_error(StatusCode::UNAUTHORIZED, "unauthorized", "verified seller branch required"))?;
    let store = read_store(&state, seller_branch_id)?;
    let record = store
        .record(offer_id)
        .filter(|record| record.seller_branch_id == seller_branch_id)
        .ok_or_else(|| offer_error(StatusCode::NOT_FOUND, "offer_not_found", "Offer not found"))?;
    let revision = store
        .revision_for_offer(seller_branch_id, record.offer_id, revision)
        .ok_or_else(|| offer_error(StatusCode::NOT_FOUND, "revision_not_found", "Offer revision not found"))?;
    Ok(Json(serde_json::json!({ "revision": revision })))
}
