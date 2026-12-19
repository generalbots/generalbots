//! Authenticated quote endpoints (#4233). A browser sends only offer
//! selection inputs; every amount, tax and recurrence is computed server-side
//! from the published Products offer revision and returned as an opaque quote
//! reference with its revision.

use super::*;
use crate::offer_projection::quote_cache_control;
use crate::quote_service::{
    global_quote_service, ConfirmQuoteRequest, OrderIntent, QuoteServiceError,
    CURRENT_TERMS_VERSION,
};
use crate::settlement::global_settlement_registry;
use botbilling::commerce::{
    compute_quote, BillingPeriod, OfferResolutionRequest, QuoteAddon, QuoteInput, ResolvedOffer,
    TaxStatus,
};
use chrono::{Duration, Utc};

#[derive(Debug, Deserialize)]
pub(crate) struct QuoteAddonBody {
    pub code: String,
    pub description: Option<String>,
    pub amount_minor: i64,
    #[serde(default)]
    pub recurring: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateQuoteBody {
    pub seller_branch_id: Uuid,
    pub sku: String,
    pub period: String,
    pub quantity: Option<i64>,
    pub currency: String,
    pub region: Option<String>,
    pub tax_status: Option<String>,
    pub addons: Option<Vec<QuoteAddonBody>>,
    pub setup_fee_minor: Option<i64>,
    pub discount_minor: Option<i64>,
    pub promotion_code: Option<String>,
    pub valid_for_minutes: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ConfirmQuoteBody {
    pub quote_revision: u32,
    pub expected_offer_revision: Option<u64>,
    pub idempotency_key: String,
    pub voucher_remaining_uses: Option<u32>,
}

#[derive(QueryableByName)]
struct OrgIdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
}

#[derive(QueryableByName)]
struct SellerNameRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

fn customer_org(conn: &mut diesel::PgConnection, branch: Uuid) -> Result<Uuid, (StatusCode, String)> {
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<OrgIdRow>(conn)
        .map(|row| row.org_id)
        .map_err(|_| (StatusCode::FORBIDDEN, "no verified tenant organization".to_string()))
}

fn seller_name(conn: &mut diesel::PgConnection, branch: Uuid) -> Result<String, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT o.name AS name FROM branches b \
         JOIN organizations o ON o.org_id = b.org_id WHERE b.id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<SellerNameRow>(conn)
    .map(|row| row.name)
    .map_err(|_| (StatusCode::BAD_REQUEST, "seller branch not found".to_string()))
}

fn parse_tax_status(raw: Option<&str>) -> TaxStatus {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("exempt") => TaxStatus::Exempt,
        Some("reverse_charge") | Some("reverse-charge") => TaxStatus::ReverseCharge,
        _ => TaxStatus::Taxable,
    }
}

#[cfg(feature = "saas")]
fn resolve_published_offer(
    request: &OfferResolutionRequest,
) -> Result<ResolvedOffer, (StatusCode, String)> {
    let store = botproducts::cloud_offers::global_cloud_offer_store()
        .lock()
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "offer store unavailable".to_string()))?;
    store.resolve(request).map_err(|error| {
        (
            StatusCode::CONFLICT,
            format!("offer cannot be priced: {error:?}"),
        )
    })
}

#[cfg(not(feature = "saas"))]
fn resolve_published_offer(
    request: &OfferResolutionRequest,
) -> Result<ResolvedOffer, (StatusCode, String)> {
    Err((
        StatusCode::SERVICE_UNAVAILABLE,
        format!(
            "published Products offers are unavailable for seller {} in this build",
            request.seller_branch_id
        ),
    ))
}

fn quote_service_error(error: QuoteServiceError) -> (StatusCode, String) {
    match error {
        QuoteServiceError::QuoteNotFound => {
            (StatusCode::NOT_FOUND, "quote not found".to_string())
        }
        QuoteServiceError::DuplicateQuote => {
            (StatusCode::CONFLICT, "quote already exists".to_string())
        }
        QuoteServiceError::CannotRepriceCommittedQuote => (
            StatusCode::CONFLICT,
            "an accepted quote cannot be repriced".to_string(),
        ),
        QuoteServiceError::Compute(error) => {
            (StatusCode::BAD_REQUEST, format!("quote rejected: {error:?}"))
        }
        QuoteServiceError::Refused(error) => {
            (StatusCode::CONFLICT, format!("checkout refused: {error:?}"))
        }
    }
}

pub(crate) async fn create_quote(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<CreateQuoteBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    let account_branch = get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|e| (StatusCode::UNAUTHORIZED, e))?
        .ok_or_else(|| (StatusCode::FORBIDDEN, "no verified tenant scope".to_string()))?;
    let account_org = customer_org(&mut conn, account_branch)?;
    let seller_branch = body.seller_branch_id;
    let seller = seller_name(&mut conn, seller_branch)?;
    let email = botbilling::scope::email_from_jwt(&headers).unwrap_or_default();
    let period = BillingPeriod::parse(&body.period)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid billing period".to_string()))?;
    let request = OfferResolutionRequest {
        seller_branch_id: seller_branch,
        sku: body.sku.trim().to_string(),
        period,
        quantity: body.quantity.unwrap_or(1),
        currency: body.currency,
        effective_at: Utc::now(),
        customer_group: None,
    };
    let resolved = resolve_published_offer(&request)?;
    let now = Utc::now();
    let minutes = body.valid_for_minutes.unwrap_or(30).clamp(1, 24 * 60);
    let addons = body
        .addons
        .unwrap_or_default()
        .into_iter()
        .map(|addon| QuoteAddon {
            code: addon.code,
            description: addon
                .description
                .unwrap_or_else(|| "Add-on".to_string()),
            amount_minor: addon.amount_minor,
            recurring: addon.recurring,
        })
        .collect();
    let quote = compute_quote(QuoteInput {
        quote_id: Uuid::new_v4(),
        quote_revision: 1,
        customer_account_branch_id: account_branch,
        customer_account_org_id: account_org,
        customer_email: email,
        seller_branch_id: seller_branch,
        seller_name: seller.clone(),
        legal_issuer: seller,
        resolved,
        quantity: request.quantity,
        currency: request.currency,
        region: body.region,
        tax_status: parse_tax_status(body.tax_status.as_deref()),
        addons,
        setup_fee_minor: body.setup_fee_minor.unwrap_or(0),
        discount_minor: body.discount_minor.unwrap_or(0),
        promotion_code: body.promotion_code,
        terms_version: CURRENT_TERMS_VERSION.to_string(),
        valid_until: now + Duration::minutes(minutes),
        now,
    })
    .map_err(|error| (StatusCode::BAD_REQUEST, format!("quote rejected: {error:?}")))?;
    let quote = {
        let mut service = global_quote_service().lock().map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable".to_string())
        })?;
        service
            .create_quote(quote)
            .map_err(quote_service_error)?
    };
    let quote_id = quote.quote_id;
    let quote_revision = quote.quote_revision;
    let offer_revision = quote.offer_revision;
    Ok(Json(serde_json::json!({
        "quote": quote,
        "quote_id": quote_id,
        "quote_revision": quote_revision,
        "offer_revision": offer_revision,
        "cache_control": quote_cache_control(),
    })))
}

pub(crate) async fn get_quote(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    axum::extract::Path(quote_id): axum::extract::Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    let account_branch = get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|e| (StatusCode::UNAUTHORIZED, e))?
        .ok_or_else(|| (StatusCode::FORBIDDEN, "no verified tenant scope".to_string()))?;
    let quote = {
        let service = global_quote_service().lock().map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable".to_string())
        })?;
        service.get_quote(quote_id).cloned()
    };
    let quote = quote.ok_or_else(|| (StatusCode::NOT_FOUND, "quote not found".to_string()))?;
    if quote.customer_account_branch_id != account_branch {
        return Err((StatusCode::FORBIDDEN, "quote belongs to another account".to_string()));
    }
    Ok(Json(serde_json::json!({
        "quote": quote,
        "cache_control": quote_cache_control(),
    })))
}

pub(crate) async fn confirm_quote(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    axum::extract::Path(quote_id): axum::extract::Path<Uuid>,
    Json(body): Json<ConfirmQuoteBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    let account_branch = get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|e| (StatusCode::UNAUTHORIZED, e))?
        .ok_or_else(|| (StatusCode::FORBIDDEN, "no verified tenant scope".to_string()))?;
    let account_org = customer_org(&mut conn, account_branch)?;
    let snapshot = {
        let service = global_quote_service().lock().map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable".to_string())
        })?;
        service
            .get_quote(quote_id)
            .cloned()
            .ok_or_else(|| (StatusCode::NOT_FOUND, "quote not found".to_string()))?
    };
    let (profile, price) = {
        let registry = global_settlement_registry().lock().map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, "settlement registry unavailable".to_string())
        })?;
        let profile = registry.profile_for(snapshot.seller_branch_id).cloned();
        let price = profile.as_ref().and_then(|profile| {
            registry
                .processor_price_for(
                    snapshot.seller_branch_id,
                    &profile.account_reference,
                    profile.environment,
                    snapshot.offer_id,
                    snapshot.offer_revision,
                    &snapshot.currency,
                    snapshot.period.as_str(),
                )
                .cloned()
        });
        (profile, price)
    };
    let confirmation = {
        let mut service = global_quote_service().lock().map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, "quote service unavailable".to_string())
        })?;
        service.confirm_quote(ConfirmQuoteRequest {
            quote_id,
            quote_revision: body.quote_revision,
            expected_offer_revision: body.expected_offer_revision,
            account_branch_id: account_branch,
            account_org_id: account_org,
            idempotency_key: &body.idempotency_key,
            current_terms_version: CURRENT_TERMS_VERSION,
            voucher_remaining_uses: body.voucher_remaining_uses,
            settlement_profile: profile.as_ref(),
            processor_price: price.as_ref(),
            now: Utc::now(),
        })
    }
    .map_err(quote_service_error)?;
    let order: OrderIntent = confirmation.order.clone();
    let existing = confirmation.existing;
    Ok(Json(serde_json::json!({
        "quote": confirmation.quote,
        "order": order,
        "existing": existing,
        "cache_control": quote_cache_control(),
    })))
}
