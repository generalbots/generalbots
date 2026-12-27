use super::*;

use botbilling::commercial::{
    resolve_commercial_context, CommercialContext, CommercialOperation, CommercialRefusal,
    CommercialRefusalCode, CommercialRequest,
};
use crate::saas_provider_policy::{
    audit_details, evaluate_sale_readiness, normalize_provider_host,
};

use super::saas_provider_db::{
    api_error, conflict_error, internal_error, provider_installation_id, record_provider_audit,
};

#[derive(Debug, Deserialize)]
pub(crate) struct CreateProviderOfferBody {
    pub provider_id: Uuid,
    pub slug: String,
    pub display_name: String,
    pub price_cents: Option<i64>,
    pub currency: Option<String>,
    pub delivery_host: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct OfferListQuery {
    pub provider_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct UpdateProviderOfferBody {
    pub expected_revision: i64,
    pub display_name: Option<String>,
    pub slug: Option<String>,
    pub price_cents: Option<i64>,
    pub currency: Option<String>,
    pub delivery_host: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PublishProviderOfferBody {
    pub expected_revision: i64,
    pub delivery_host: Option<String>,
}

#[derive(QueryableByName, Clone)]
struct OfferRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    installation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    display_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    price_cents: i64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    delivery_host: Option<String>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
}

fn offer_json(row: &OfferRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.id,
        "installation_id": row.installation_id,
        "provider_id": row.provider_id,
        "slug": row.slug,
        "display_name": row.display_name,
        "status": row.status,
        "price_cents": row.price_cents,
        "currency": row.currency,
        "delivery_host": row.delivery_host,
        "revision": row.revision,
    })
}

fn load_offer(
    conn: &mut diesel::PgConnection,
    offer_id: Uuid,
) -> Result<Option<OfferRow>, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT id, installation_id, provider_id, slug, display_name, status, \
                price_cents, currency, delivery_host, revision \
           FROM saas_provider_offers WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(offer_id)
    .get_result::<OfferRow>(conn)
    .optional()
    .map_err(|e| internal_error("Offer lookup", e))
}

fn resolve_offer_context(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    installation_id: Uuid,
    provider_id: Uuid,
) -> Result<CommercialContext, (StatusCode, String)> {
    let platform_admin = is_super_admin(headers, conn).map_err(|e| internal_error("Authorization", e))?;
    let actor_user_id = crate::branch_scope::subject_from_headers(headers);
    if !platform_admin && actor_user_id.is_none() {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::Unauthenticated,
            "A verified user subject is required for provider operations.",
        )));
    }
    let request = CommercialRequest {
        installation_id,
        actor_user_id,
        platform_admin,
        target_provider_id: Some(provider_id),
        target_customer_account_id: None,
        target_customer_branch_id: None,
        target_service_scope: None,
        operation: CommercialOperation::ManageOffers,
    };
    let ctx = resolve_commercial_context(conn, &request).map_err(api_error)?;
    if request.operation.is_seller_write() {
        crate::saas_reconciliation_store::ensure_multi_seller_gate(conn, installation_id)
            .map_err(api_error)?;
    }
    Ok(ctx)
}

use super::saas_provider_offer_policy::{provider_record_from_snapshot, validate_offer_fields};

/// `GET /api/cloud/provider/offers?provider_id=...`
pub(crate) async fn list_provider_offers(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<OfferListQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let Some(provider_id) = query.provider_id else {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "provider_id is required to scope the offer list.",
        )));
    };
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let ctx = resolve_offer_context(&mut conn, &headers, installation_id, provider_id)?;
    let rows = diesel::sql_query(
        "SELECT id, installation_id, provider_id, slug, display_name, status, \
                price_cents, currency, delivery_host, revision \
           FROM saas_provider_offers \
          WHERE installation_id = $1 AND provider_id = $2 ORDER BY created_at, id",
    )
    .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
    .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
    .load::<OfferRow>(&mut conn)
    .map_err(|e| internal_error("Offer list", e))?;
    let offers: Vec<serde_json::Value> = rows.iter().map(offer_json).collect();
    Ok(Json(serde_json::json!({
        "provider_id": ctx.seller.id,
        "offers": offers,
    })))
}

/// `POST /api/cloud/provider/offers` — draft by default; delegated grants only
/// manage their own provider.
pub(crate) async fn create_provider_offer(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<CreateProviderOfferBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let installation_id = provider_installation_id(&mut conn, body.provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let ctx = resolve_offer_context(&mut conn, &headers, installation_id, body.provider_id)?;
    let (slug, display_name, currency, delivery_host) = validate_offer_fields(
        &body.slug,
        &body.display_name,
        body.price_cents.unwrap_or(0),
        body.currency.as_deref().unwrap_or("USD"),
        body.delivery_host.as_deref(),
    )?;
    let offer_id = Uuid::new_v4();
    let inserted = diesel::sql_query(
        "INSERT INTO saas_provider_offers \
         (id, installation_id, provider_id, slug, display_name, status, \
          price_cents, currency, delivery_host, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'draft', $6, $7, $8, 1, NOW(), NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(offer_id)
    .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
    .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
    .bind::<diesel::sql_types::Text, _>(&slug)
    .bind::<diesel::sql_types::Text, _>(&display_name)
    .bind::<diesel::sql_types::BigInt, _>(body.price_cents.unwrap_or(0))
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(delivery_host.clone())
    .execute(&mut conn);
    if let Err(e) = inserted {
        let text = e.to_string();
        if text.contains("uq_saas_provider_offers_provider_slug") {
            return Err(conflict_error(
                CommercialRefusalCode::Conflict,
                "This provider already has an offer with that slug.",
            ));
        }
        return Err(internal_error("Offer insert", e));
    }
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        "saas_provider.offer.create",
        ctx.installation_id,
        Some(ctx.seller.id),
        Some(ctx.seller.operating_org_id),
        Some(ctx.seller.commercial_branch_id),
        1,
        None,
    );
    record_provider_audit(
        &service,
        &headers,
        Some(ctx.seller.commercial_branch_id),
        "saas_provider.offer.create",
        Some(ctx.seller.id),
        &details,
    );
    let row = load_offer(&mut conn, offer_id)?.ok_or_else(|| internal_error("Offer reload", "missing"))?;
    Ok(Json(serde_json::json!({
        "status": "created",
        "offer": offer_json(&row),
    })))
}

/// `PUT /api/cloud/provider/offers/{offer_id}` — version-checked own-offer edit.
pub(crate) async fn update_provider_offer(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(offer_id): Path<Uuid>,
    Json(body): Json<UpdateProviderOfferBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let current = load_offer(&mut conn, offer_id)?.ok_or_else(|| {
        (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string())
    })?;
    let ctx = resolve_offer_context(&mut conn, &headers, current.installation_id, current.provider_id)?;
    if body.expected_revision != current.revision {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "stale_revision",
                "message": "The offer was edited by another request; reload before saving.",
                "current_revision": current.revision,
                "current": offer_json(&current),
            })
            .to_string(),
        ));
    }
    let desired_status = body.status.as_deref().unwrap_or(&current.status).trim().to_ascii_lowercase();
    if !matches!(desired_status.as_str(), "draft" | "published" | "archived") {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Unknown offer status.",
        )));
    }
    let price_cents = body.price_cents.unwrap_or(current.price_cents);
    let currency = body.currency.clone().unwrap_or_else(|| current.currency.clone());
    let delivery_host_input = match body.delivery_host.as_deref() {
        Some(host) => Some(host),
        None => current.delivery_host.as_deref(),
    };
    let (slug, display_name, currency, delivery_host) = validate_offer_fields(
        body.slug.as_deref().unwrap_or(&current.slug),
        body.display_name.as_deref().unwrap_or(&current.display_name),
        price_cents,
        &currency,
        delivery_host_input,
    )?;
    if desired_status == "published" {
        let (provider, domains) = provider_record_from_snapshot(&mut conn, current.installation_id, current.provider_id)?;
        let readiness = evaluate_sale_readiness(
            &provider,
            &domains,
            "published",
            price_cents,
            delivery_host.as_deref(),
            true,
        );
        if !readiness.ready {
            return Err((
                StatusCode::CONFLICT,
                serde_json::json!({
                    "error": "offer_not_ready",
                    "message": "Resolve the provider, domain and settlement requirements before publishing.",
                    "missing": readiness.missing,
                })
                .to_string(),
            ));
        }
    }
    let updated = diesel::sql_query(
        "UPDATE saas_provider_offers SET slug = $1, display_name = $2, status = $3, \
                price_cents = $4, currency = $5, delivery_host = $6, \
                revision = revision + 1, updated_at = NOW() \
          WHERE id = $7 AND revision = $8",
    )
    .bind::<diesel::sql_types::Text, _>(&slug)
    .bind::<diesel::sql_types::Text, _>(&display_name)
    .bind::<diesel::sql_types::Text, _>(&desired_status)
    .bind::<diesel::sql_types::BigInt, _>(price_cents)
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(delivery_host)
    .bind::<diesel::sql_types::Uuid, _>(offer_id)
    .bind::<diesel::sql_types::BigInt, _>(current.revision)
    .execute(&mut conn)
    .map_err(|e| {
        let text = e.to_string();
        if text.contains("uq_saas_provider_offers_provider_slug") {
            conflict_error(
                CommercialRefusalCode::Conflict,
                "This provider already has an offer with that slug.",
            )
        } else {
            internal_error("Offer update", e)
        }
    })?;
    if updated == 0 {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({"error":"stale_revision","message":"The offer changed while saving."})
                .to_string(),
        ));
    }
    super::saas_provider_offer_db::sync_provider_offers_published(&mut conn, ctx.installation_id, ctx.seller.id)?;
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        "saas_provider.offer.update",
        ctx.installation_id,
        Some(ctx.seller.id),
        Some(ctx.seller.operating_org_id),
        Some(ctx.seller.commercial_branch_id),
        current.revision + 1,
        None,
    );
    record_provider_audit(
        &service,
        &headers,
        Some(ctx.seller.commercial_branch_id),
        "saas_provider.offer.update",
        Some(ctx.seller.id),
        &details,
    );
    let row = load_offer(&mut conn, offer_id)?.ok_or_else(|| internal_error("Offer reload", "missing"))?;
    Ok(Json(serde_json::json!({
        "status": "updated",
        "offer": offer_json(&row),
    })))
}

/// `POST /api/cloud/provider/offers/{offer_id}/publish`
pub(crate) async fn publish_provider_offer(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(offer_id): Path<Uuid>,
    Json(body): Json<PublishProviderOfferBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let current = load_offer(&mut conn, offer_id)?.ok_or_else(|| {
        (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string())
    })?;
    let ctx = resolve_offer_context(&mut conn, &headers, current.installation_id, current.provider_id)?;
    if body.expected_revision != current.revision {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "stale_revision",
                "current_revision": current.revision,
                "current": offer_json(&current),
            })
            .to_string(),
        ));
    }
    let delivery_host = match body.delivery_host.as_deref() {
        Some(host) if !host.trim().is_empty() => Some(normalize_provider_host(host).map_err(api_error)?),
        _ => current.delivery_host.clone(),
    };
    let (provider, domains) = provider_record_from_snapshot(&mut conn, current.installation_id, current.provider_id)?;
    let readiness = evaluate_sale_readiness(
        &provider,
        &domains,
        "published",
        current.price_cents,
        delivery_host.as_deref(),
        true,
    );
    if !readiness.ready {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "error": "offer_not_ready",
                "message": "Resolve the provider, domain and settlement requirements before publishing.",
                "missing": readiness.missing,
            })
            .to_string(),
        ));
    }
    let updated = diesel::sql_query(
        "UPDATE saas_provider_offers SET status = 'published', delivery_host = $1, \
                revision = revision + 1, updated_at = NOW() \
          WHERE id = $2 AND revision = $3",
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(delivery_host)
    .bind::<diesel::sql_types::Uuid, _>(offer_id)
    .bind::<diesel::sql_types::BigInt, _>(current.revision)
    .execute(&mut conn)
    .map_err(|e| internal_error("Offer publish", e))?;
    if updated == 0 {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({"error":"stale_revision"}).to_string(),
        ));
    }
    super::saas_provider_offer_db::sync_provider_offers_published(&mut conn, ctx.installation_id, ctx.seller.id)?;
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        "saas_provider.offer.publish",
        ctx.installation_id,
        Some(ctx.seller.id),
        Some(ctx.seller.operating_org_id),
        Some(ctx.seller.commercial_branch_id),
        current.revision + 1,
        None,
    );
    record_provider_audit(
        &service,
        &headers,
        Some(ctx.seller.commercial_branch_id),
        "saas_provider.offer.publish",
        Some(ctx.seller.id),
        &details,
    );
    let row = load_offer(&mut conn, offer_id)?.ok_or_else(|| internal_error("Offer reload", "missing"))?;
    Ok(Json(serde_json::json!({
        "status": "published",
        "offer": offer_json(&row),
    })))
}
