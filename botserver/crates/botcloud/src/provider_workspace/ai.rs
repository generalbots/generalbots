//! Provider workspace AI products and Billing reconciliation (#4240).
//!
//! Provider staff publish AI offers and prepaid credit packs through the same
//! Products grant as ordinary offers, and Finance/Billing sees settlement
//! totals per currency without converting unrelated currencies or exposing
//! prompt content.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::ai_subscription::store_offers::{
    create_credit_pack, list_ai_offers_for_provider, list_credit_packs_for_provider, publish_offer,
};
use crate::ai_subscription::store_summary::provider_usage_summary;
use crate::ai_subscription::types::{
    CreateCreditPackRequest, OfferDefinition, ProviderUsageSummary,
};
use crate::ai_subscription::AiSubscriptionError;
use crate::provider_workspace::authz::{record_audit, require_provider, AuditEntry};
use crate::provider_workspace::model::{ProviderError, ProviderScope};
use crate::provider_workspace::settings::load_settings;
use crate::SaasService;

fn map_ai_error(error: AiSubscriptionError) -> ProviderError {
    let message = error.to_string();
    match error {
        AiSubscriptionError::Authorization(_) => ProviderError::Forbidden,
        AiSubscriptionError::Quota(_)
        | AiSubscriptionError::Conflict
        | AiSubscriptionError::PaymentMismatch => ProviderError::Conflict(message),
        AiSubscriptionError::Validation(validation) => {
            ProviderError::InvalidInput(validation.to_string())
        }
        AiSubscriptionError::NotFound => {
            ProviderError::NotFound("AI offer or credit pack not found.".to_string())
        }
        AiSubscriptionError::Storage(_) => ProviderError::Database,
    }
}

fn operating_branch(
    conn: &mut diesel::PgConnection,
    provider_org_id: Uuid,
) -> Result<Uuid, ProviderError> {
    load_settings(conn, provider_org_id)?
        .map(|settings| settings.operating_branch_id)
        .ok_or_else(|| {
            ProviderError::Conflict("Provider operating branch is not configured.".to_string())
        })
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/ai/offers`
pub(crate) async fn list_provider_ai_offers(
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
    drop(conn);
    let offers =
        list_ai_offers_for_provider(service.pool(), provider_org_id).map_err(map_ai_error)?;
    let packs =
        list_credit_packs_for_provider(service.pool(), provider_org_id).map_err(map_ai_error)?;
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "offers": offers,
        "packs": packs,
    })))
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/ai/offers`
pub(crate) async fn publish_provider_ai_offer(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Json(mut body): Json<OfferDefinition>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized = require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::ProductsWrite,
    )?;
    let branch_id = operating_branch(&mut conn, provider_org_id)?;
    drop(conn);
    body.provider_org_id = provider_org_id;
    body.provider_branch_id = branch_id;
    let revision = publish_offer(service.pool(), &body).map_err(map_ai_error)?;
    let mut audit_conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let revision_id = revision.id.to_string();
    let offer_id = revision.offer_id.to_string();
    record_audit(
        &mut audit_conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "ai_offer_revision_publish",
            entity: "ai_offer",
            entity_id: Some(&offer_id),
            reason: None,
            details: serde_json::json!({
                "revision_id": revision_id,
                "sku": revision.sku.clone(),
                "revision": revision.revision,
                "currency": revision.currency.clone(),
                "included_units": revision.included_units,
                "allowance_mode": revision.allowance_mode,
            }),
        },
    )?;
    Ok(Json(serde_json::json!({
        "status": "published",
        "offer": revision,
    })))
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/ai/packs`
pub(crate) async fn publish_provider_ai_pack(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Json(mut body): Json<CreateCreditPackRequest>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized = require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::ProductsWrite,
    )?;
    drop(conn);
    body.provider_org_id = provider_org_id;
    let pack = create_credit_pack(service.pool(), &body).map_err(map_ai_error)?;
    let mut audit_conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let pack_id = pack.id.to_string();
    record_audit(
        &mut audit_conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "ai_credit_pack_publish",
            entity: "ai_credit_pack",
            entity_id: Some(&pack_id),
            reason: None,
            details: serde_json::json!({
                "sku": pack.sku.clone(),
                "units": pack.units,
                "price_micros": pack.price_micros,
                "currency": pack.currency.clone(),
                "revision": pack.revision,
            }),
        },
    )?;
    Ok(Json(serde_json::json!({
        "status": "published",
        "pack": pack,
    })))
}

#[derive(Debug, Deserialize, Default)]
pub struct ProviderAiUsageQuery {
    pub period_start: Option<String>,
    pub period_end: Option<String>,
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/ai/usage`
pub(crate) async fn get_provider_ai_usage(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Query(query): Query<ProviderAiUsageQuery>,
) -> Result<Json<ProviderUsageSummary>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::BillingRead,
    )?;
    drop(conn);
    let now = Utc::now();
    let period_end = match query.period_end.as_deref() {
        Some(raw) => DateTime::parse_from_rfc3339(raw)
            .map_err(|_| ProviderError::InvalidInput("period_end must be RFC3339.".to_string()))?
            .with_timezone(&Utc),
        None => now,
    };
    let period_start = match query.period_start.as_deref() {
        Some(raw) => DateTime::parse_from_rfc3339(raw)
            .map_err(|_| ProviderError::InvalidInput("period_start must be RFC3339.".to_string()))?
            .with_timezone(&Utc),
        None => period_end - Duration::days(30),
    };
    let summary = provider_usage_summary(service.pool(), provider_org_id, period_start, period_end)
        .map_err(map_ai_error)?;
    Ok(Json(summary))
}
