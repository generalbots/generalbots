//! Query/body structs and seller-scope resolution for reconciliation.

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use diesel::prelude::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::api::BillingApiState;

#[derive(Debug, Deserialize, Default)]
pub(crate) struct SummaryQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub currency: Option<String>,
    pub seller_id: Option<String>,
    pub merchant_id: Option<String>,
    pub branch_id: Option<String>,
    pub org_id: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct QueueQuery {
    pub state: Option<String>,
    pub currency: Option<String>,
    pub limit: Option<i64>,
    pub seller_id: Option<String>,
    pub merchant_id: Option<String>,
    pub branch_id: Option<String>,
    pub org_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ReviewBody {
    pub action: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub target_invoice_id: Option<String>,
    #[serde(default)]
    pub target_subscription_id: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RetryBody {
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct IngestBody {
    pub processor: String,
    pub environment: String,
    pub settlement_account: String,
    pub event_id: String,
    pub event_kind: String,
    #[serde(default)]
    pub external_invoice_id: Option<String>,
    #[serde(default)]
    pub external_payment_id: Option<String>,
    #[serde(default)]
    pub external_refund_id: Option<String>,
    #[serde(default)]
    pub external_subscription_id: Option<String>,
    #[serde(default)]
    pub external_customer_id: Option<String>,
    #[serde(default)]
    pub subscription_id: Option<String>,
    #[serde(default)]
    pub amount_minor: i64,
    pub currency: String,
    #[serde(default)]
    pub occurred_at: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

pub(crate) type BillingConnection = diesel::r2d2::PooledConnection<
    diesel::r2d2::ConnectionManager<diesel::PgConnection>,
>;

pub(crate) fn connection(state: &Arc<BillingApiState>) -> Result<BillingConnection, (StatusCode, String)> {
    state.pool.get().map_err(|error| {
        tracing::error!("billing reconciliation pool error: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "The reconciliation request could not be completed".to_string(),
        )
    })
}

pub(crate) fn parse_optional_uuid(raw: Option<&str>, field: &str) -> Result<Option<Uuid>, (StatusCode, String)> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(text) => Uuid::parse_str(text).map(Some).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                format!("{field} must be a UUID"),
            )
        }),
        None => Ok(None),
    }
}

pub(crate) fn resolve_read_scope(
    state: &Arc<BillingApiState>,
    headers: &HeaderMap,
    conn: &mut PgConnection,
    seller_id: Option<&str>,
    merchant_id: Option<&str>,
    branch_param: Option<&str>,
    org_param: Option<&str>,
) -> Result<(Uuid, Uuid), (StatusCode, String)> {
    let branch_id = crate::scope::branch_from_jwt(headers, conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));
    let requested_seller = parse_optional_uuid(seller_id, "seller_id")?
        .or(parse_optional_uuid(merchant_id, "merchant_id")?)
        .or(parse_optional_uuid(branch_param, "branch_id")?);
    if let Some(requested) = requested_seller {
        if requested != branch_id {
            return Err((
                StatusCode::FORBIDDEN,
                "the requested seller is outside the authenticated billing scope".to_string(),
            ));
        }
    }
    let (db_org, _) = crate::scope_for_branch(conn, branch_id);
    let effective_org = if db_org.is_nil() { branch_id } else { db_org };
    let requested_org = parse_optional_uuid(org_param, "org_id")?;
    if let Some(requested) = requested_org {
        if !db_org.is_nil() && requested != db_org {
            return Err((
                StatusCode::FORBIDDEN,
                "the requested organization is outside the authenticated billing scope"
                    .to_string(),
            ));
        }
    }
    let org_id = if !db_org.is_nil() {
        db_org
    } else {
        requested_org.unwrap_or(effective_org)
    };
    Ok((org_id, branch_id))
}

pub(crate) fn parse_bound(raw: Option<&str>, end_of_day: bool) -> Result<Option<DateTime<Utc>>, (StatusCode, String)> {
    let Some(text) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if let Ok(parsed) = DateTime::parse_from_rfc3339(text) {
        return Ok(Some(parsed.with_timezone(&Utc)));
    }
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            "period bounds must be YYYY-MM-DD or RFC3339 timestamps".to_string(),
        )
    })?;
    let midnight = date.and_hms_opt(0, 0, 0).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "invalid period boundary".to_string(),
        )
    })?;
    let start = Utc.from_utc_datetime(&midnight);
    if end_of_day {
        Ok(Some(start + Duration::days(1)))
    } else {
        Ok(Some(start))
    }
}

pub(crate) fn parse_period(
    query: &SummaryQuery,
) -> Result<(Option<DateTime<Utc>>, Option<DateTime<Utc>>), (StatusCode, String)> {
    let from = parse_bound(query.from.as_deref(), false)?;
    let to = parse_bound(query.to.as_deref(), true)?;
    if let (Some(start), Some(end)) = (from, to) {
        if start >= end {
            return Err((
                StatusCode::BAD_REQUEST,
                "period start must be before period end".to_string(),
            ));
        }
    }
    Ok((from, to))
}

pub(crate) fn query_scope(
    state: &Arc<BillingApiState>,
    headers: &HeaderMap,
    conn: &mut PgConnection,
    query: &SummaryQuery,
) -> Result<(Uuid, Uuid), (StatusCode, String)> {
    resolve_read_scope(
        state,
        headers,
        conn,
        query.seller_id.as_deref(),
        query.merchant_id.as_deref(),
        query.branch_id.as_deref(),
        query.org_id.as_deref(),
    )
}

pub(crate) fn queue_query_as_summary(query: &QueueQuery) -> SummaryQuery {
    SummaryQuery {
        from: None,
        to: None,
        currency: query.currency.clone(),
        seller_id: query.seller_id.clone(),
        merchant_id: query.merchant_id.clone(),
        branch_id: query.branch_id.clone(),
        org_id: query.org_id.clone(),
    }
}

pub(crate) fn mutation_context(
    state: &Arc<BillingApiState>,
    headers: &HeaderMap,
    conn: &mut PgConnection,
) -> Result<(Uuid, Uuid, String), (StatusCode, String)> {
    let context = crate::payment_posting::resolve_posting_context(
        headers,
        conn,
        &state.pool,
        &state.get_default_bot,
    )
    .map_err(|error| error.into_http())?;
    Ok((context.org_id, context.branch_id, context.actor))
}
