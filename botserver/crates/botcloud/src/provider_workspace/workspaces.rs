//! Provider workspace switcher, actionable overview and onboarding readiness
//! (#4239).

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::provider_workspace::authz::{
    list_active_workspaces, resolve_actor, require_provider,
};
use crate::provider_workspace::model::{
    MetricCount, ProviderError, ProviderRole, ProviderScope,
};
use crate::provider_workspace::settings::{
    build_onboarding_readiness, load_provider_slug, load_settings,
};
use crate::SaasService;

#[derive(Debug, Deserialize, Default)]
pub struct OverviewQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub timezone: Option<String>,
    pub currency: Option<String>,
    pub period_days: Option<i32>,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

fn scalar_count(
    conn: &mut PgConnection,
    sql: &str,
    binds: &[Uuid],
    days: Option<i32>,
) -> Result<i64, String> {
    let mut query = diesel::sql_query(sql).into_boxed::<diesel::pg::Pg>();
    for value in binds {
        query = query.bind::<diesel::sql_types::Uuid, _>(*value);
    }
    if let Some(days) = days {
        query = query.bind::<diesel::sql_types::Int4, _>(days);
    }
    query
        .get_result::<CountRow>(conn)
        .map(|row| row.count)
        .map_err(|e| format!("count query: {e}"))
}

fn metric(
    conn: &mut PgConnection,
    sql: &str,
    binds: &[Uuid],
    days: Option<i32>,
    unavailable: &str,
) -> MetricCount {
    match scalar_count(conn, sql, binds, days) {
        Ok(value) => MetricCount::available(value),
        Err(error) => {
            tracing::warn!("provider overview metric unavailable: {error}");
            MetricCount::unavailable(unavailable)
        }
    }
}

/// `GET /api/cloud/provider/workspaces`
pub(crate) async fn list_provider_workspaces(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let actor = resolve_actor(&mut conn, &headers)?;
    let rows = list_active_workspaces(&mut conn, &actor)?;
    let workspaces: Vec<serde_json::Value> = rows
        .into_iter()
        .filter_map(|row| {
            let role = ProviderRole::parse(&row.role)?;
            let mut scopes: Vec<&'static str> = role
                .base_scopes()
                .into_iter()
                .map(ProviderScope::as_str)
                .collect();
            for raw in row
                .extra_scopes
                .as_array()
                .filter(|_| role != ProviderRole::Support)
                .map(|items| items.iter().filter_map(serde_json::Value::as_str).collect::<Vec<_>>())
                .unwrap_or_default()
            {
                if let Some(scope) = ProviderScope::parse(raw) {
                    if !scopes.contains(&scope.as_str()) {
                        scopes.push(scope.as_str());
                    }
                }
            }
            Some(serde_json::json!({
                "provider_org_id": row.org_id,
                "provider_name": row.name,
                "role": role.as_str(),
                "scopes": scopes,
                "operating_branch_id": row.operating_branch_id,
                "default_currency": row.default_currency,
                "timezone": row.timezone,
            }))
        })
        .collect();
    Ok(Json(serde_json::json!({
        "actor": { "user_id": actor.user_id, "email": actor.email },
        "workspaces": workspaces,
    })))
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/overview`
pub(crate) async fn get_provider_overview(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Query(query): Query<OverviewQuery>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized = require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::WorkspaceRead,
    )?;
    let period_days = query.period_days.unwrap_or(30);
    if !(1..=366).contains(&period_days) {
        return Err(ProviderError::InvalidInput(
            "period_days must be between 1 and 366.".to_string(),
        ));
    }
    let settings = load_settings(&mut conn, provider_org_id)?;
    let timezone = query
        .timezone
        .clone()
        .or_else(|| settings.as_ref().map(|s| s.timezone.clone()))
        .unwrap_or_else(|| "UTC".to_string());
    let currency = query
        .currency
        .as_deref()
        .map(str::trim)
        .filter(|value| value.len() == 3 && value.chars().all(|c| c.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase)
        .or_else(|| settings.as_ref().map(|s| s.default_currency.clone()))
        .unwrap_or_else(|| "USD".to_string());
    let filter_base = format!(
        "/cloud/provider?provider={provider_org_id}&view=customers&period_days={period_days}&timezone={timezone}&currency={currency}"
    );
    if authorized.grant.role == ProviderRole::Support {
        let pending = metric(
            &mut conn,
            "SELECT COUNT(*) AS count FROM provider_review_items \
              WHERE provider_org_id = $1 AND status = 'open' AND kind IN ('provisioning_exception', 'sync_exception')",
            &[provider_org_id],
            None,
            "service_health_unavailable",
        );
        return Ok(Json(support_overview(
            provider_org_id, period_days, &timezone, &currency, pending,
        )));
    }
    let Some(settings) = settings else {
        let missing = "provider_settings_missing";
        return Ok(Json(serde_json::json!({
            "provider_org_id": provider_org_id,
            "period_days": period_days,
            "timezone": timezone,
            "currency": currency,
            "cards": {
                "quotes_awaiting_follow_up": {
                    "value": null, "unavailable_reason": missing,
                    "filter_url": format!("{filter_base}&status=quote_follow_up"),
                },
                "renewals_due": {
                    "value": null, "unavailable_reason": missing,
                    "filter_url": format!("{filter_base}&status=renewal_due"),
                },
                "failed_payments": {
                    "value": null, "unavailable_reason": missing,
                    "filter_url": format!("{filter_base}&status=failed_payment"),
                },
                "incomplete_activation": {
                    "value": null, "unavailable_reason": missing,
                    "filter_url": format!("{filter_base}&status=incomplete_activation"),
                },
                "provisioning_exceptions": {
                    "value": null, "unavailable_reason": missing,
                    "filter_url": format!("{filter_base}&status=provisioning_exception"),
                },
            },
        })));
    };
    let branch = settings.operating_branch_id;
    let quotes = metric(
        &mut conn,
        "SELECT COUNT(*) AS count FROM billing_quotes \
          WHERE branch_id = $1 AND status IN ('draft', 'sent')",
        &[branch],
        None,
        "quotes_unavailable",
    );
    let renewals = metric(
        &mut conn,
        "SELECT COUNT(*) AS count FROM billing_recurring \
          WHERE branch_id = $1 AND status = 'active' \
            AND next_invoice_date <= CURRENT_DATE + $2::int",
        &[branch],
        Some(period_days),
        "renewals_unavailable",
    );
    let failed = metric(
        &mut conn,
        "SELECT COUNT(*) AS count FROM billing_invoices \
          WHERE branch_id = $1 AND status IN ('overdue', 'unpaid', 'failed')",
        &[branch],
        None,
        "payments_unavailable",
    );
    let activation = metric(
        &mut conn,
        "SELECT COUNT(*) AS count FROM provider_commercial_events \
          WHERE provider_org_id = $1 AND status IN ('pending', 'review', 'failed')",
        &[provider_org_id],
        None,
        "activation_unavailable",
    );
    let provisioning = metric(
        &mut conn,
        "SELECT COUNT(*) AS count FROM provider_review_items \
          WHERE provider_org_id = $1 AND status = 'open' \
            AND kind IN ('provisioning_exception', 'opportunity_not_won')",
        &[provider_org_id],
        None,
        "provisioning_unavailable",
    );
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "period_days": period_days,
        "timezone": timezone,
        "currency": currency,
        "cards": {
            "quotes_awaiting_follow_up": {
                "value": quotes.value, "unavailable_reason": quotes.unavailable_reason,
                "filter_url": format!("{filter_base}&status=quote_follow_up"),
            },
            "renewals_due": {
                "value": renewals.value, "unavailable_reason": renewals.unavailable_reason,
                "filter_url": format!("{filter_base}&status=renewal_due"),
            },
            "failed_payments": {
                "value": failed.value, "unavailable_reason": failed.unavailable_reason,
                "filter_url": format!("{filter_base}&status=failed_payment"),
            },
            "incomplete_activation": {
                "value": activation.value, "unavailable_reason": activation.unavailable_reason,
                "filter_url": format!("{filter_base}&status=incomplete_activation"),
            },
            "provisioning_exceptions": {
                "value": provisioning.value, "unavailable_reason": provisioning.unavailable_reason,
                "filter_url": format!("{filter_base}&status=provisioning_exception"),
            },
        },
    })))
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/onboarding`
pub(crate) async fn get_provider_onboarding(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized = require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::WorkspaceRead,
    )?;
    if authorized.grant.role == ProviderRole::Support {
        let last_sync = diesel::sql_query(
            "SELECT MAX(processed_at) AS last_sync_at FROM provider_commercial_events \
              WHERE provider_org_id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
        .get_result::<LastSyncRow>(&mut conn)
        .optional()
        .map_err(|_| ProviderError::Database)?
        .and_then(|row| row.last_sync_at);
        return Ok(Json(support_readiness(provider_org_id, last_sync)));
    }
    let slug = load_provider_slug(&mut conn, provider_org_id)?;
    let settings = load_settings(&mut conn, provider_org_id)?;
    let active_offer = diesel::sql_query(
        "SELECT plan FROM provider_offers \
          WHERE provider_org_id = $1 AND is_active = true \
          ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .get_result::<ReviewSlugRow>(&mut conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .map(|row| row.plan);
    let last_sync = diesel::sql_query(
        "SELECT MAX(processed_at) AS last_sync_at FROM provider_commercial_events \
          WHERE provider_org_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .get_result::<LastSyncRow>(&mut conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .and_then(|row| row.last_sync_at)
    .or_else(|| settings.as_ref().and_then(|s| s.last_sync_at));
    let login_origin = std::env::var("LOGIN_URL").ok();
    let readiness = build_onboarding_readiness(
        provider_org_id,
        &slug,
        settings.as_ref(),
        active_offer.as_deref(),
        &service.config.base_url,
        login_origin.as_deref(),
        last_sync,
    );
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "provider_slug": slug,
        "readiness": readiness,
    })))
}

#[derive(QueryableByName)]
struct ReviewSlugRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    plan: String,
}

#[derive(QueryableByName)]
struct LastSyncRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_sync_at: Option<chrono::DateTime<chrono::Utc>>,
}


pub(super) fn support_overview(
    provider_org_id: Uuid,
    period_days: i32,
    timezone: &str,
    currency: &str,
    health: MetricCount,
) -> serde_json::Value {
    serde_json::json!({
        "provider_org_id": provider_org_id,
        "period_days": period_days,
        "timezone": timezone,
        "currency": currency,
        "service_health": { "open_exceptions": health.value,
            "unavailable_reason": health.unavailable_reason },
        "cards": {
            "quotes_awaiting_follow_up": { "value": null, "unavailable_reason": "restricted_for_role" },
            "renewals_due": { "value": null, "unavailable_reason": "restricted_for_role" },
            "failed_payments": { "value": null, "unavailable_reason": "restricted_for_role" },
            "incomplete_activation": { "value": null, "unavailable_reason": "restricted_for_role" },
            "provisioning_exceptions": { "value": null, "unavailable_reason": "restricted_for_role" }
        }
    })
}

pub(super) fn support_readiness(
    provider_org_id: Uuid,
    last_sync: Option<chrono::DateTime<chrono::Utc>>,
) -> serde_json::Value {
    serde_json::json!({
        "provider_org_id": provider_org_id,
        "readiness": {
            "ready": false,
            "items": [],
            "last_successful_sync_at": last_sync,
            "restricted_fields": ["provider_slug", "offers", "checkout_links", "settlement_setup", "sales_pipeline"]
        }
    })
}
