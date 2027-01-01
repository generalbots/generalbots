//! HTTP routes for delegated provider workspace operations (#4239).

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::provider_workspace::ai::{
    get_provider_ai_usage, list_provider_ai_offers, publish_provider_ai_offer,
    publish_provider_ai_pack,
};
use crate::provider_workspace::billing::{
    accept_provider_quote, apply_provider_financial_action, create_provider_quote,
    decline_provider_quote, list_provider_invoices, list_provider_quotes,
};
use crate::provider_workspace::customers::{
    get_provider_customer, get_provider_customer_timeline, list_provider_customers,
    retry_provider_customer_sync,
};
use crate::provider_workspace::grants::{
    list_provider_grants, revoke_provider_grant, upsert_provider_grant,
};
use crate::provider_workspace::model::{HandoffTarget, ProviderError};
use crate::provider_workspace::products::{
    list_provider_offer_revisions, list_provider_partner_plan_audit, list_provider_products,
    publish_provider_offer_revision,
};
use crate::provider_workspace::settings::resolve_handoff;
use crate::provider_workspace::workspaces::{
    get_provider_onboarding, get_provider_overview, list_provider_workspaces,
};
use crate::SaasService;

#[derive(Debug, Deserialize)]
pub struct HandoffQuery {
    pub target: String,
    pub object_id: Uuid,
    pub object_kind: Option<String>,
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/handoff`
pub(crate) async fn resolve_provider_handoff(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Query(query): Query<HandoffQuery>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let target = HandoffTarget::parse(&query.target)
        .ok_or_else(|| ProviderError::InvalidInput("Unknown handoff target.".to_string()))?;
    let resolution = resolve_handoff(
        &mut conn,
        &headers,
        provider_org_id,
        target,
        query.object_kind.as_deref(),
        query.object_id,
    )?;
    Ok(Json(serde_json::json!(resolution)))
}

pub fn configure_provider_workspace_routes() -> Router<Arc<SaasService>> {
    Router::new()
        .route("/api/cloud/provider/workspaces", get(list_provider_workspaces))
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/overview",
            get(get_provider_overview),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/onboarding",
            get(get_provider_onboarding),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/handoff",
            get(resolve_provider_handoff),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/grants",
            get(list_provider_grants).post(upsert_provider_grant),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/grants/:grant_id/revoke",
            post(revoke_provider_grant),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/customers",
            get(list_provider_customers),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/customers/:customer_org_id",
            get(get_provider_customer),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/customers/:customer_org_id/timeline",
            get(get_provider_customer_timeline),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/customers/:customer_org_id/retry",
            post(retry_provider_customer_sync),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/products",
            get(list_provider_products),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/offers",
            get(list_provider_offer_revisions).post(publish_provider_offer_revision),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/plans/audit",
            get(list_provider_partner_plan_audit),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/ai/offers",
            get(list_provider_ai_offers).post(publish_provider_ai_offer),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/ai/packs",
            post(publish_provider_ai_pack),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/ai/usage",
            get(get_provider_ai_usage),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/billing/invoices",
            get(list_provider_invoices),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/billing/quotes",
            get(list_provider_quotes),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/quotes",
            post(create_provider_quote),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/quotes/:quote_id/accept",
            post(accept_provider_quote),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/quotes/:quote_id/decline",
            post(decline_provider_quote),
        )
        .route(
            "/api/cloud/provider/workspaces/:provider_org_id/financial-actions",
            post(apply_provider_financial_action),
        )
}
