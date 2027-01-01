use crate::ai_subscription::errors::{
    AiAuthorizationError, AiSubscriptionError,
};
use crate::ai_subscription::store_offers::{
    create_credit_pack, create_quote, list_public_offers, offer_provider_branch,
    publish_offer,
};
use crate::ai_subscription::store_settlement::{release_usage, settle_usage};
use crate::ai_subscription::store_subscriptions::{create_subscription, set_overage_consent};
use crate::ai_subscription::store_summary::{customer_subscription_ids, provider_usage_summary};
use crate::ai_subscription::store_topup::{apply_credit_adjustment, apply_verified_topup};
use crate::ai_subscription::store_ledger::reserve_usage;
use crate::ai_subscription::types::{
    AiCreditAdjustmentResult, AiCreditPack, AiOfferRevision, AiQuote, AiSubscription,
    AiTopupResult, AiUsageVisibility, CreditAdjustmentRequest,
    CreateCreditPackRequest, CreateQuoteRequest, CreateSubscriptionRequest, LedgerEntryView,
    OfferDefinition, ProviderUsageSummary, PublicAiOffer, ReserveUsageRequest, ReserveUsageResult,
    SettleUsageRequest, VerifiedTopupPayment,
};
use crate::ai_subscription::{
    resolve_billable_source_for_use, usage_visibility_with_vault,
};
use crate::SaasService;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

pub struct AiApiError(pub AiSubscriptionError);

impl From<AiSubscriptionError> for AiApiError {
    fn from(value: AiSubscriptionError) -> Self {
        Self(value)
    }
}

impl From<AiAuthorizationError> for AiApiError {
    fn from(error: AiAuthorizationError) -> Self {
        Self(error.into())
    }
}

impl IntoResponse for AiApiError {
    fn into_response(self) -> Response {
        let error = self.0;
        let status = error.status();
        let body = serde_json::json!({
            "error": error.code(),
            "message": error.to_string(),
        });
        (status, Json(body)).into_response()
    }
}

struct CallerScope {
    org_id: Uuid,
    branch_id: Uuid,
    is_super_admin: bool,
}

fn require_caller(
    service: &SaasService,
    headers: &HeaderMap,
) -> Result<CallerScope, AiSubscriptionError> {
    let mut conn = service.pool().get().map_err(|error| {
        tracing::error!(error = %error, "AI caller scope connection failure");
        AiSubscriptionError::Storage("pool")
    })?;
    let branch_id = crate::api::get_branch_id_from_jwt(headers, &mut conn)
        .map_err(|_| {
            tracing::warn!("AI caller authorization rejected: invalid tenant claim");
            AiSubscriptionError::Authorization(AiAuthorizationError::Unauthenticated)
        })?
        .ok_or(AiAuthorizationError::Unauthenticated)?;
    #[derive(QueryableByName)]
    struct BranchOrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    let org_id = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<BranchOrgRow>(&mut conn)
        .optional()?
        .ok_or(AiAuthorizationError::Unauthenticated)?
        .org_id;
    let is_super_admin = crate::api::is_super_admin(headers, &mut conn).unwrap_or(false);
    Ok(CallerScope {
        org_id,
        branch_id,
        is_super_admin,
    })
}

fn require_org(caller: &CallerScope, org_id: Uuid) -> Result<(), AiSubscriptionError> {
    if caller.is_super_admin || caller.org_id == org_id {
        Ok(())
    } else {
        Err(AiAuthorizationError::Forbidden.into())
    }
}

pub async fn handle_list_public_offers(
    State(service): State<Arc<SaasService>>,
) -> Result<Json<Vec<PublicAiOffer>>, AiApiError> {
    let offers = list_public_offers(service.pool())?;
    Ok(Json(offers))
}

pub async fn handle_publish_offer(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<OfferDefinition>,
) -> Result<Json<AiOfferRevision>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    require_org(&caller, body.provider_org_id)?;
    if !caller.is_super_admin && caller.branch_id != body.provider_branch_id {
        return Err(AiAuthorizationError::Forbidden.into());
    }
    let revision = publish_offer(service.pool(), &body)?;
    Ok(Json(revision))
}

pub async fn handle_create_pack(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<CreateCreditPackRequest>,
) -> Result<Json<AiCreditPack>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    require_org(&caller, body.provider_org_id)?;
    if !caller.is_super_admin {
        let offer_branch = offer_provider_branch(
            service.pool(),
            body.offer_id,
            body.provider_org_id,
        )?;
        if offer_branch != caller.branch_id {
            return Err(AiAuthorizationError::Forbidden.into());
        }
    }
    let pack = create_credit_pack(service.pool(), &body)?;
    Ok(Json(pack))
}

pub async fn handle_create_quote(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(mut body): Json<CreateQuoteRequest>,
) -> Result<Json<AiQuote>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    match body.customer_org_id {
        Some(org_id) => require_org(&caller, org_id)?,
        None => body.customer_org_id = Some(caller.org_id),
    }
    let quote = create_quote(service.pool(), &body)?;
    Ok(Json(quote))
}

pub async fn handle_create_subscription(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<CreateSubscriptionRequest>,
) -> Result<Json<AiSubscription>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    require_org(&caller, body.customer_org_id)?;
    if !caller.is_super_admin && caller.branch_id != body.customer_branch_id {
        return Err(AiAuthorizationError::Forbidden.into());
    }
    let subscription = create_subscription(service.pool(), &body)?;
    Ok(Json(subscription))
}

/// Lists the signed-in customer's active AI subscriptions for the LLM usage picker.
/// Usage details remain behind `handle_usage_visibility`, which independently
/// authorizes each subscription and does not expose credentials or model content.
pub async fn handle_my_subscriptions(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let mut conn = service.pool().get().map_err(|error| {
        tracing::error!(error = %error, "AI subscription list connection failure");
        AiSubscriptionError::Storage("pool")
    })?;
    let row: crate::ai_subscription::store_common::JsonRow = diesel::sql_query(
        r#"SELECT COALESCE(jsonb_agg(jsonb_build_object(
            'id', s.id, 'offer_name', o.name, 'sku', o.sku, 'bot_id', s.bot_id
        ) ORDER BY s.created_at DESC), '[]'::jsonb) AS body
          FROM ai_subscriptions s
          JOIN ai_offers o ON o.id = s.offer_id
         WHERE s.customer_org_id = $1 AND s.customer_branch_id = $2 AND s.status = 'active'"#,
    )
    .bind::<diesel::sql_types::Uuid, _>(caller.org_id)
    .bind::<diesel::sql_types::Uuid, _>(caller.branch_id)
    .get_result(&mut conn)
    .map_err(AiSubscriptionError::from)?;
    Ok(Json(row.body.as_array().cloned().unwrap_or_default()))
}

#[derive(Debug, Deserialize)]
pub struct OverageConsentBody {
    pub consent: bool,
}

pub async fn handle_set_overage_consent(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(subscription_id): Path<Uuid>,
    Json(body): Json<OverageConsentBody>,
) -> Result<Json<AiSubscription>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let subscription =
        set_overage_consent(service.pool(), subscription_id, caller.org_id, body.consent)?;
    Ok(Json(subscription))
}

#[derive(Debug, Deserialize)]
pub struct UsageVisibilityQuery {
    pub provider: Option<String>,
}


pub async fn handle_my_subscriptions(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<Vec<Uuid>>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let ids = customer_subscription_ids(service.pool(), caller.org_id, caller.branch_id)?;
    Ok(Json(ids))
}

pub async fn handle_usage_visibility(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(subscription_id): Path<Uuid>,
    Query(query): Query<UsageVisibilityQuery>,
) -> Result<Json<AiUsageVisibility>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let provider = query.provider.unwrap_or_else(|| "default".to_string());
    let visibility = usage_visibility_with_vault(
        service.pool(),
        subscription_id,
        caller.org_id,
        caller.branch_id,
        &provider,
    )
    .await?;
    Ok(Json(visibility))
}

pub async fn handle_reserve_usage(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<ReserveUsageRequest>,
) -> Result<Json<ReserveUsageResult>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let resolved = resolve_billable_source_for_use(
        service.pool(),
        body.subscription_id,
        caller.org_id,
        caller.branch_id,
        body.bot_id,
        &body.model_id,
        &body.provider,
    )
    .await?;
    let result = reserve_usage(service.pool(), &resolved, &body)?;
    Ok(Json(result))
}

pub async fn handle_settle_usage(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<SettleUsageRequest>,
) -> Result<Json<LedgerEntryView>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let entry = settle_usage(
        service.pool(),
        &body.operation_id,
        &body.metric_component,
        body.accepted_units,
        body.reviewed,
        caller.org_id,
    )?;
    Ok(Json(entry))
}

#[derive(Debug, Deserialize)]
pub struct ReleaseUsageBody {
    pub operation_id: String,
    pub metric_component: String,
}

pub async fn handle_release_usage(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<ReleaseUsageBody>,
) -> Result<Json<LedgerEntryView>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let entry = release_usage(
        service.pool(),
        &body.operation_id,
        &body.metric_component,
        caller.org_id,
    )?;
    Ok(Json(entry))
}

pub async fn handle_verified_topup(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(payment): Json<VerifiedTopupPayment>,
) -> Result<Json<AiTopupResult>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    if !caller.is_super_admin {
        return Err(AiAuthorizationError::Forbidden.into());
    }
    let result = apply_verified_topup(service.pool(), &payment)?;
    Ok(Json(result))
}

pub async fn handle_credit_adjustment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<CreditAdjustmentRequest>,
) -> Result<Json<AiCreditAdjustmentResult>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    require_org(&caller, body.seller_org_id)?;
    let result = apply_credit_adjustment(service.pool(), &body)?;
    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
pub struct ProviderUsageQuery {
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub seller_org_id: Option<Uuid>,
}

pub async fn handle_provider_usage(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<ProviderUsageQuery>,
) -> Result<Json<ProviderUsageSummary>, AiApiError> {
    let caller = require_caller(&service, &headers)?;
    let seller_org_id = query.seller_org_id.unwrap_or(caller.org_id);
    require_org(&caller, seller_org_id)?;
    let now = Utc::now();
    let period_end = match query.period_end.as_deref() {
        Some(raw) => DateTime::parse_from_rfc3339(raw)
            .map_err(|_| AiSubscriptionError::Validation("period_end must be RFC3339"))?
            .with_timezone(&Utc),
        None => now,
    };
    let period_start = match query.period_start.as_deref() {
        Some(raw) => DateTime::parse_from_rfc3339(raw)
            .map_err(|_| AiSubscriptionError::Validation("period_start must be RFC3339"))?
            .with_timezone(&Utc),
        None => period_end - Duration::days(30),
    };
    let summary = provider_usage_summary(service.pool(), seller_org_id, period_start, period_end)?;
    Ok(Json(summary))
}
