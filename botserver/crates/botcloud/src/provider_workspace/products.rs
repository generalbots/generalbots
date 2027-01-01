//! Delegated provider Products operations: branch-scoped product list and
//! immutable offer revisions (#4239).

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::provider_workspace::authz::{record_audit, require_provider, AuditEntry};
use crate::provider_workspace::model::{ProviderError, ProviderScope, PublishOfferBody};
use crate::provider_workspace::settings::load_settings;
use crate::SaasService;

#[derive(QueryableByName)]
struct ProductRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    sku: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    category: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    product_type: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    price: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    updated_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct OfferRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    product_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    plan: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    description: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    billing_period: String,
    #[diesel(sql_type = diesel::sql_types::Int4)]
    revision: i32,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    requirements: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct NextRevisionRow {
    #[diesel(sql_type = diesel::sql_types::Int4)]
    next_revision: i32,
}

fn require_operating_branch(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
) -> Result<Uuid, ProviderError> {
    load_settings(conn, provider_org_id)?
        .map(|settings| settings.operating_branch_id)
        .ok_or_else(|| {
            ProviderError::Conflict("Provider operating branch is not configured.".to_string())
        })
}

fn offer_json(row: &OfferRow) -> serde_json::Value {
    let quota_policy = crate::partner_plan::offer_quota_payload(
        row.provider_org_id,
        row.provider_branch_id,
        row.id,
        &row.plan,
        row.revision.max(0) as u64,
        Some(row.created_at),
        &row.requirements,
    );
    serde_json::json!({
        "id": row.id,
        "product_id": row.product_id,
        "plan": row.plan,
        "name": row.name,
        "description": row.description,
        "amount": row.amount.to_string(),
        "currency": row.currency,
        "billing_period": row.billing_period,
        "revision": row.revision,
        "is_active": row.is_active,
        "requirements": row.requirements,
        "quota_policy": quota_policy,
        "created_at": row.created_at,
    })
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/products`
pub(crate) async fn list_provider_products(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::ProductsRead,
    )?;
    let branch_id = require_operating_branch(&mut conn, provider_org_id)?;
    let rows = diesel::sql_query(
        "SELECT id, sku, name, category, product_type, price, currency, is_active, updated_at \
           FROM products WHERE branch_id = $1 ORDER BY name ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load::<ProductRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let products: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "sku": row.sku,
                "name": row.name,
                "category": row.category,
                "product_type": row.product_type,
                "price": row.price.to_string(),
                "currency": row.currency,
                "is_active": row.is_active,
                "updated_at": row.updated_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "branch_id": branch_id,
        "products": products,
    })))
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/offers`
pub(crate) async fn list_provider_offer_revisions(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::ProductsRead,
    )?;
    let rows = diesel::sql_query(
        "SELECT id, provider_org_id, provider_branch_id, product_id, plan, name, description, \
                amount, currency, billing_period, revision, is_active, requirements, created_at \
           FROM provider_offers WHERE provider_org_id = $1 \
          ORDER BY created_at DESC, revision DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .load::<OfferRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    #[cfg(feature = "saas")]
    let offers = published_products_offers(&mut conn, provider_org_id)?;
    #[cfg(not(feature = "saas"))]
    let offers: Vec<serde_json::Value> = Vec::new();
    // The canonical Products publication is shared with the public offers API,
    // storefront and quote resolver. Legacy provider_offers rows remain
    // readable only when no canonical revision with the same plan exists.
    let mut merged = offers;
    let canonical_plans: std::collections::HashSet<String> = merged
        .iter()
        .filter_map(|offer| offer.get("plan").and_then(serde_json::Value::as_str))
        .map(str::to_string)
        .collect();
    let legacy: Vec<serde_json::Value> = rows
        .iter()
        .filter(|row| !canonical_plans.contains(&row.plan))
        .map(|row| {
            let mut value = offer_json(row);
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "source".to_string(),
                    serde_json::Value::String("provider_workspace".to_string()),
                );
            }
            value
        })
        .collect();
    merged.extend(legacy);
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "offers": merged,
    })))
}

#[cfg(feature = "saas")]
fn published_products_offers(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
) -> Result<Vec<serde_json::Value>, ProviderError> {
    use botbilling::commerce::from_minor_units;
    let Some(settings) = load_settings(conn, provider_org_id)? else {
        return Ok(Vec::new());
    };
    #[derive(QueryableByName)]
    struct Branch {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let branch = diesel::sql_query(
        "SELECT id FROM branches WHERE id = $1 AND org_id = $2 AND is_active",
    )
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .get_result::<Branch>(conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .ok_or(ProviderError::Forbidden)?;
    // Use the same public projection and published revision rows as the public
    // offers API, storefront and quote resolver. Never expose negotiated
    // prices, drafts or inactive records to a delegated catalog reader.
    let published = botproducts::cloud_offers::CloudOfferStore::published_offers_for_seller(
        conn,
        branch.id,
        Utc::now(),
    )
    .map_err(|_| ProviderError::Database)?;
    published
        .into_iter()
        .map(|(offer_id, offer)| {
            let amount = from_minor_units(offer.unit_amount_minor, &offer.currency)
                .map_err(|_| ProviderError::Database)?;
            Ok(serde_json::json!({
                "source": "products",
                "id": offer_id,
                "offer_id": offer_id,
                "provider_branch_id": branch.id,
                "offer_code": offer.offer_code,
                "sku": offer.sku,
                "plan": offer.entitlement_plan,
                "name": offer.public_name,
                "amount": amount.to_string(),
                "currency": offer.currency,
                "billing_period": offer.interval.as_str(),
                "revision": offer.revision,
                "is_active": true,
            }))
        })
        .collect()
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/offers`
pub(crate) async fn publish_provider_offer_revision(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Json(body): Json<PublishOfferBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized =
        require_provider(&mut conn, &headers, provider_org_id, ProviderScope::ProductsWrite)?;
    let branch_id = require_operating_branch(&mut conn, provider_org_id)?;
    let plan: String = body
        .plan
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    if plan.is_empty()
        || plan.len() > 120
        || plan.contains("--")
        || !plan.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return Err(ProviderError::InvalidInput(
            "Offer plan slug must contain lowercase letters, digits and single hyphens.".to_string(),
        ));
    }
    let name = body.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 255 {
        return Err(ProviderError::InvalidInput(
            "Offer name must be 1 to 255 characters.".to_string(),
        ));
    }
    if !body.amount.is_finite() || body.amount < 0.0 {
        return Err(ProviderError::InvalidInput(
            "Offer amount must be a non-negative number.".to_string(),
        ));
    }
    let currency = body.currency.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(ProviderError::InvalidInput(
            "Currency must be a three-letter ISO code.".to_string(),
        ));
    }
    let billing_period = body
        .billing_period
        .as_deref()
        .unwrap_or("monthly")
        .trim()
        .to_ascii_lowercase();
    if !matches!(billing_period.as_str(), "monthly" | "yearly" | "once") {
        return Err(ProviderError::InvalidInput(
            "Billing period must be monthly, yearly or once.".to_string(),
        ));
    }
    if let Some(product_id) = body.product_id {
        #[derive(QueryableByName)]
        struct ExistsRow {
            #[diesel(sql_type = diesel::sql_types::Bool)]
            present: bool,
        }
        let present = diesel::sql_query(
            "SELECT EXISTS(SELECT 1 FROM products WHERE id = $1 AND branch_id = $2) AS present",
        )
        .bind::<diesel::sql_types::Uuid, _>(product_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<ExistsRow>(&mut conn)
        .map_err(|_| ProviderError::Database)?
        .present;
        if !present {
            return Err(ProviderError::NotFound(
                "Product not found in this provider workspace.".to_string(),
            ));
        }
    }
    let prepared_requirements = crate::partner_plan::prepare_provider_offer_requirements(
        provider_org_id,
        branch_id,
        &body.requirements,
    )?;
    let next_revision = diesel::sql_query(
        "SELECT COALESCE(MAX(revision), 0) + 1 AS next_revision \
           FROM provider_offers WHERE provider_org_id = $1 AND plan = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Text, _>(&plan)
    .get_result::<NextRevisionRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?
    .next_revision;
    let offer_id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO provider_offers \
         (id, provider_org_id, provider_branch_id, product_id, plan, name, description, \
          amount, currency, billing_period, revision, is_active, requirements, \
          created_by, created_by_email, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, true, $12, $13, $14, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(offer_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(body.product_id)
    .bind::<diesel::sql_types::Text, _>(&plan)
    .bind::<diesel::sql_types::Text, _>(&name)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(body.description)
    .bind::<diesel::sql_types::Numeric, _>(botbilling::api_models::bd(body.amount))
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Text, _>(&billing_period)
    .bind::<diesel::sql_types::Int4, _>(next_revision)
    .bind::<diesel::sql_types::Jsonb, _>(&prepared_requirements.requirements)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(authorized.actor.user_id)
    .bind::<diesel::sql_types::Text, _>(&authorized.actor.email)
    .execute(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    diesel::sql_query(
        "UPDATE provider_workspace_settings \
            SET first_offer_id = COALESCE(first_offer_id, $2), \
                offer_share_slug = COALESCE(offer_share_slug, $3), \
                updated_at = NOW() \
          WHERE provider_org_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(offer_id)
    .bind::<diesel::sql_types::Text, _>(&plan)
    .execute(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    record_audit(
        &mut conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "offer_revision_publish",
            entity: "provider_offer",
            entity_id: Some(&offer_id.to_string()),
            reason: None,
            details: serde_json::json!({
                "plan": plan,
                "revision": next_revision,
                "amount": body.amount,
                "currency": currency,
                "billing_period": billing_period,
                "quota": crate::partner_plan::offer_publish_audit_details(&prepared_requirements),
            }),
        },
    )?;
    Ok(Json(serde_json::json!({
        "id": offer_id,
        "provider_org_id": provider_org_id,
        "plan": plan,
        "name": name,
        "amount": body.amount,
        "currency": currency,
        "billing_period": billing_period,
        "revision": next_revision,
        "immutable": true,
        "quota_policy": prepared_requirements
            .quota
            .as_ref()
            .map(|quota| &quota.policy),
        "quota_policy_sha256": prepared_requirements
            .quota
            .as_ref()
            .map(|quota| quota.policy_sha256.clone()),
    })))
}


/// `GET /api/cloud/provider/workspaces/:provider_org_id/plans/audit`
/// Operator-visible history of partner offer-revision quota policies and
/// contract activation pins for this provider organization.
pub(crate) async fn list_provider_partner_plan_audit(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::ProductsRead,
    )?;
    let entries = crate::partner_plan::list_partner_plan_audit(&mut conn, provider_org_id, 100)?;
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "entries": entries,
    })))
}
