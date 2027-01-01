//! Delegated provider Customers list, detail, commercial timeline and safe
//! retry (#4239). All reads are scoped to seller-owned copies in the provider
//! operating branch; buyer Drive/chat/CRM content is never queried.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::integration::{resolve_deep_links, TimelineLinkPermissions};
use crate::provider_workspace::authz::{
    record_audit, require_provider, require_provider_any, AuditEntry,
};
use crate::provider_workspace::model::{
    detail_permissions_for_grant, ProviderError, ProviderScope, ReasonBody,
};
use crate::provider_workspace::settings::{load_provider_slug, load_settings, ProviderSettings};
use crate::SaasService;

#[derive(Debug, Deserialize, Default)]
pub struct CustomerQuery {
    pub q: Option<String>,
    pub status: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(QueryableByName)]
struct CustomerRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    link_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    xrm_account_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    plan: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    next_renewal: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    owner: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct NamedRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

#[derive(QueryableByName)]
struct JsonBodyRow {
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    body: serde_json::Value,
}

#[derive(QueryableByName)]
struct LinkListRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    entity_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    customer_branch_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    metadata: serde_json::Value,
}

#[derive(QueryableByName)]
struct DocumentRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    number: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct TimelineRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    source_event_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    source: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    event_kind: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    occurred_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    quote_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    amount: Option<bigdecimal::BigDecimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    currency: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    offer_revision: Option<String>,
}

#[derive(QueryableByName)]
struct ReviewRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    kind: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    summary: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

fn require_settings(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
) -> Result<ProviderSettings, ProviderError> {
    load_settings(conn, provider_org_id)?.ok_or_else(|| {
        ProviderError::Conflict("Provider operating branch is not configured.".to_string())
    })
}

fn load_customer_name(
    conn: &mut PgConnection,
    customer_org_id: Uuid,
) -> Result<String, ProviderError> {
    diesel::sql_query("SELECT name FROM organizations WHERE org_id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
        .get_result::<NamedRow>(conn)
        .optional()
        .map_err(|_| ProviderError::Database)?
        .map(|row| row.name)
        .ok_or_else(|| ProviderError::NotFound("Customer not found.".to_string()))
}

fn load_customer_account_id(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    customer_org_id: Uuid,
) -> Result<Option<Uuid>, ProviderError> {
    let row = diesel::sql_query(
        "SELECT entity_id, customer_branch_id, metadata FROM provider_commercial_links \
          WHERE provider_org_id = $1 AND customer_org_id = $2 AND link_kind = 'account' \
          ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .get_result::<LinkListRow>(conn)
    .optional()
    .map_err(|_| ProviderError::Database)?;
    Ok(row.and_then(|link| link.entity_id))
}

fn ensure_customer_link(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    customer_org_id: Uuid,
) -> Result<(), ProviderError> {
    #[derive(QueryableByName)]
    struct ExistsRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        present: bool,
    }
    let present = diesel::sql_query(
        "SELECT EXISTS(\
           SELECT 1 FROM provider_commercial_links \
            WHERE provider_org_id = $1 AND customer_org_id = $2 AND link_kind = 'account') \
         AS present",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .get_result::<ExistsRow>(conn)
    .map_err(|_| ProviderError::Database)?
    .present;
    if present {
        Ok(())
    } else {
        Err(ProviderError::NotFound("Customer not found in this provider.".to_string()))
    }
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/customers`
pub(crate) async fn list_provider_customers(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Query(query): Query<CustomerQuery>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let access = require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::CustomersSearch,
    )?;
    let search = query.q.as_deref().unwrap_or("").trim().to_string();
    let status = query.status.as_deref().unwrap_or("").trim().to_string();
    let cursor = match query.cursor.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(raw) => Some(
            Uuid::parse_str(raw)
                .map_err(|_| ProviderError::InvalidInput("Invalid cursor.".to_string()))?,
        ),
        None => None,
    };
    let limit = query.limit.unwrap_or(25).clamp(1, 100);
    let rows = diesel::sql_query(
        "SELECT l.id AS link_id, l.customer_org_id, l.entity_id AS xrm_account_id, \
                COALESCE(o.name::text, l.metadata->>'customer_name', 'Customer') AS name, \
                COALESCE((SELECT e.event_kind FROM provider_commercial_events e \
                           WHERE e.provider_org_id = l.provider_org_id \
                             AND e.customer_org_id = l.customer_org_id \
                           ORDER BY e.occurred_at DESC LIMIT 1), 'unknown') AS status, \
                l.metadata->>'plan' AS plan, \
                l.metadata->>'next_renewal' AS next_renewal, \
                l.metadata->>'owner' AS owner, \
                l.created_at \
           FROM provider_commercial_links l \
           LEFT JOIN organizations o ON o.org_id = l.customer_org_id \
          WHERE l.provider_org_id = $1 AND l.link_kind = 'account' \
            AND ($2 = '' OR COALESCE(o.name::text, '') ILIKE '%' || $2 || '%' \
                 OR l.customer_org_id::text = $2) \
            AND ($3 = '' OR COALESCE((SELECT e.event_kind FROM provider_commercial_events e \
                           WHERE e.provider_org_id = l.provider_org_id \
                             AND e.customer_org_id = l.customer_org_id \
                           ORDER BY e.occurred_at DESC LIMIT 1), 'unknown') = $3) \
            AND ($4::uuid IS NULL OR (l.created_at, l.id) < \
                 (SELECT created_at, id FROM provider_commercial_links \
                   WHERE id = $4::uuid AND provider_org_id = $1)) \
          ORDER BY l.created_at DESC, l.id DESC LIMIT $5",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Text, _>(&search)
    .bind::<diesel::sql_types::Text, _>(&status)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(cursor)
    .bind::<diesel::sql_types::Int4, _>((limit + 1) as i32)
    .load::<CustomerRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let has_more = rows.len() as i64 > limit;
    let page: Vec<&CustomerRow> = rows.iter().take(limit as usize).collect();
    let next_cursor = if has_more {
        page.last().map(|row| row.link_id.to_string())
    } else {
        None
    };
    let customers: Vec<serde_json::Value> = page
        .into_iter()
        .map(|row| {
            if access.grant.role == super::model::ProviderRole::Support {
                return serde_json::json!({
                    "customer_org_id": row.customer_org_id,
                    "name": row.name,
                    "status": row.status,
                });
            }
            serde_json::json!({
                "customer_org_id": row.customer_org_id,
                "xrm_account_id": row.xrm_account_id,
                "name": row.name,
                "status": row.status,
                "purchased_product": row.plan,
                "plan": row.plan,
                "next_renewal": row.next_renewal,
                "owner": row.owner,
                "created_at": row.created_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "customers": customers,
        "next_cursor": next_cursor,
        "has_more": has_more,
        "filters": { "q": search, "status": status },
    })))
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/customers/:customer_org_id`
pub(crate) async fn get_provider_customer(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((provider_org_id, customer_org_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized = require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::CustomersDetail,
    )?;
    let settings = require_settings(&mut conn, provider_org_id)?;
    ensure_customer_link(&mut conn, provider_org_id, customer_org_id)?;
    if authorized.grant.role == super::model::ProviderRole::Support {
        let count = provider_service_count(&mut conn, provider_org_id, customer_org_id)?;
        return Ok(Json(serde_json::json!({
            "provider_org_id": provider_org_id,
            "customer_org_id": customer_org_id,
            "name": load_customer_name(&mut conn, customer_org_id)?,
            "service_summary": { "links": count },
            "restricted_fields": {
                "contacts": true, "quotes": true, "invoices": true, "documents": true,
                "usage": true, "audit": true
            }
        })));
    }
    let xrm_account_id = load_customer_account_id(&mut conn, provider_org_id, customer_org_id)?;
    let name = load_customer_name(&mut conn, customer_org_id)?;
    let perms = detail_permissions_for_grant(&authorized.grant);
    let contacts: Vec<LinkListRow> = diesel::sql_query(
        "SELECT entity_id, customer_branch_id, metadata FROM provider_commercial_links \
          WHERE provider_org_id = $1 AND customer_org_id = $2 AND link_kind = 'contact' \
          ORDER BY created_at ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .load::<LinkListRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let services: Vec<LinkListRow> = diesel::sql_query(
        "SELECT entity_id, customer_branch_id, metadata FROM provider_commercial_links \
          WHERE provider_org_id = $1 AND customer_org_id = $2 \
            AND (link_kind IN ('service', 'order') \
                 OR (link_kind = 'quote' AND $3::bool) \
                 OR (link_kind = 'invoice' AND $4::bool)) \
          ORDER BY created_at DESC LIMIT 50",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .bind::<diesel::sql_types::Bool, _>(perms.quotes)
    .bind::<diesel::sql_types::Bool, _>(perms.invoices)
    .load::<LinkListRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let invoices: Vec<serde_json::Value> = if perms.invoices {
        let rows = diesel::sql_query(
            "SELECT i.id, i.invoice_number AS number, i.status, i.total, i.currency, i.created_at \
               FROM provider_commercial_links l \
               JOIN billing_invoices i ON i.id = l.entity_id AND i.branch_id = $3 \
              WHERE l.provider_org_id = $1 AND l.customer_org_id = $2 \
                AND l.link_kind = 'invoice' ORDER BY i.created_at DESC LIMIT 25",
        )
        .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
        .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
        .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
        .load::<DocumentRow>(&mut conn)
        .map_err(|_| ProviderError::Database)?;
        rows.into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.id,
                    "number": row.number,
                    "status": row.status,
                    "total": row.total.to_string(),
                    "currency": row.currency,
                    "created_at": row.created_at,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let quotes: Vec<serde_json::Value> = if perms.quotes {
        let rows = diesel::sql_query(
            "SELECT q.id, q.quote_number AS number, q.status, q.total, q.currency, q.created_at \
               FROM provider_commercial_links l \
               JOIN billing_quotes q ON q.id = l.entity_id AND q.branch_id = $3 \
              WHERE l.provider_org_id = $1 AND l.customer_org_id = $2 \
                AND l.link_kind = 'quote' ORDER BY q.created_at DESC LIMIT 25",
        )
        .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
        .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
        .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
        .load::<DocumentRow>(&mut conn)
        .map_err(|_| ProviderError::Database)?;
        rows.into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.id,
                    "number": row.number,
                    "status": row.status,
                    "total": row.total.to_string(),
                    "currency": row.currency,
                    "created_at": row.created_at,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let scopes: std::collections::BTreeSet<ProviderScope> = authorized.grant.scopes();
    let timeline = load_timeline(
        &mut conn,
        provider_org_id,
        customer_org_id,
        &scopes,
        &settings,
    )?;
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "customer_org_id": customer_org_id,
        "xrm_account_id": xrm_account_id,
        "name": name,
        "service_summary": {
            "operating_branch_id": settings.operating_branch_id,
            "links": services.len(),
            "commercial_links": services.into_iter().map(|row| serde_json::json!({
                "entity_id": row.entity_id,
                "customer_branch_id": row.customer_branch_id,
                "metadata": row.metadata,
            })).collect::<Vec<_>>(),
        },
        "commercial_contacts": if perms.contacts {
            contacts.into_iter().map(|row| serde_json::json!({
                "xrm_contact_id": row.entity_id,
                "metadata": row.metadata,
            })).collect::<Vec<_>>()
        } else { Vec::new() },
        "quotes": quotes,
        "invoices": invoices,
        "documents_available": perms.documents,
        "usage": if perms.usage {
            match diesel::sql_query(
                "SELECT COALESCE(jsonb_agg(jsonb_build_object( \
                    'currency', currency, 'accepted_units', units, \
                    'charge_micros', charge_micros, \
                    'platform_fee_micros', platform_fee_micros) ORDER BY currency), '[]'::jsonb) AS body \
                   FROM (SELECT currency, \
                                SUM(COALESCE(accepted_units, 0))::bigint AS units, \
                                SUM(charge_micros)::bigint AS charge_micros, \
                                SUM(platform_fee_micros)::bigint AS platform_fee_micros \
                           FROM ai_usage_ledger \
                          WHERE seller_org_id = $1 AND customer_org_id = $2 \
                            AND state = 'settled' \
                          GROUP BY currency) totals",
            )
            .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
            .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
            .get_result::<JsonBodyRow>(&mut conn)
            {
                Ok(row) => serde_json::json!({
                    "available": true,
                    "as_of": Utc::now(),
                    "source": "ai_usage_ledger",
                    "totals_by_currency": row.body,
                    "includes_prompt_content": false,
                }),
                Err(_) => serde_json::json!({
                    "available": false,
                    "reason": "usage_unavailable",
                }),
            }
        } else {
            serde_json::json!({ "available": false, "reason": "forbidden" })
        },
        "audit_timeline": if perms.audit { timeline.clone() } else { Vec::new() },
        "timeline": timeline,
        "restricted_fields": {
            "contacts": !perms.contacts,
            "quotes": !perms.quotes,
            "invoices": !perms.invoices,
            "documents": !perms.documents,
        }
    })))
}

fn load_timeline(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    customer_org_id: Uuid,
    scopes: &std::collections::BTreeSet<ProviderScope>,
    settings: &ProviderSettings,
) -> Result<Vec<serde_json::Value>, ProviderError> {
    let provider_slug = load_provider_slug(conn, provider_org_id)?;
    let entries = diesel::sql_query(
        "SELECT id, source_event_id, source, event_kind, occurred_at, quote_id, invoice_id, \
                amount, currency, status, offer_revision \
           FROM provider_commercial_events \
          WHERE provider_org_id = $1 AND customer_org_id = $2 \
            AND provider_branch_id = $3 \
          ORDER BY occurred_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .load::<TimelineRow>(conn)
    .map_err(|_| ProviderError::Database)?;
    let perms = TimelineLinkPermissions {
        quote: scopes.contains(&ProviderScope::BillingRead),
        invoice: scopes.contains(&ProviderScope::BillingRead),
        service: scopes.contains(&ProviderScope::WorkspaceRead),
    };
    Ok(entries
        .into_iter()
        .map(|row| {
            let service_branch = Some(settings.operating_branch_id);
            let links = resolve_deep_links(
                "/suite",
                &provider_slug,
                provider_org_id,
                row.quote_id,
                row.invoice_id,
                service_branch,
                perms,
            );
            serde_json::json!({
                "id": row.id,
                "kind": row.event_kind,
                "source": row.source,
                "source_event_id": row.source_event_id,
                "occurred_at": row.occurred_at,
                "status": row.status,
                "amount": row.amount.as_ref().map(botbilling::api_models::bd_to_f64),
                "currency": row.currency,
                "offer_revision": row.offer_revision,
                "links": links,
            })
        })
        .collect())
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/customers/:customer_org_id/timeline`
pub(crate) async fn get_provider_customer_timeline(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((provider_org_id, customer_org_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized = require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::CustomersDetail,
    )?;
    let settings = require_settings(&mut conn, provider_org_id)?;
    ensure_customer_link(&mut conn, provider_org_id, customer_org_id)?;
    let scopes = authorized.grant.scopes();
    if authorized.grant.role == super::model::ProviderRole::Support {
        let pending = provider_review_pending(
            &mut conn,
            provider_org_id,
            customer_org_id,
            settings.operating_branch_id,
        )?;
        return Ok(Json(serde_json::json!({
            "provider_org_id": provider_org_id,
            "customer_org_id": customer_org_id,
            "incomplete_sync": pending,
            "can_retry": scopes.contains(&ProviderScope::SupportRetry)
        })));
    }
    let timeline = load_timeline(&mut conn, provider_org_id, customer_org_id, &scopes, &settings)?;
    let reviews = diesel::sql_query(
        "SELECT id, kind, summary, created_at FROM provider_review_items \
          WHERE provider_org_id = $1 AND customer_org_id = $2 AND status = 'open' \
            AND provider_branch_id = $3 \
          ORDER BY created_at DESC LIMIT 50",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .load::<ReviewRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let review_items: Vec<serde_json::Value> = reviews
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "kind": row.kind,
                "summary": row.summary,
                "created_at": row.created_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "customer_org_id": customer_org_id,
        "timeline": timeline,
        "review_items": review_items,
        "incomplete_sync": !review_items.is_empty(),
        "can_retry": scopes.contains(&ProviderScope::SupportRetry)
            || scopes.contains(&ProviderScope::SyncRetry),
    })))
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/customers/:customer_org_id/retry`
pub(crate) async fn retry_provider_customer_sync(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((provider_org_id, customer_org_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<ReasonBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized = require_provider_any(
        &mut conn,
        &headers,
        provider_org_id,
        &[ProviderScope::SupportRetry, ProviderScope::SyncRetry],
    )?;
    if body.reason.trim().chars().count() < 4 {
        return Err(ProviderError::InvalidInput(
            "A retry reason is required.".to_string(),
        ));
    }
    ensure_customer_link(&mut conn, provider_org_id, customer_org_id)?;
    let branch_id = load_settings(&mut conn, provider_org_id)?
        .map(|settings| settings.operating_branch_id);
    record_audit(
        &mut conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "sync_retry",
            entity: "provider_customer",
            entity_id: Some(&customer_org_id.to_string()),
            reason: Some(body.reason.trim()),
            details: serde_json::json!({ "safe_retry": true, "payment_rerun": false }),
        },
    )?;
    drop(conn);
    let summary = crate::integration::retry_provider_events(
        service.pool(),
        provider_org_id,
        Some(customer_org_id),
        branch_id,
    )
    .map_err(|_| ProviderError::Database)?;
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    diesel::sql_query(
        "UPDATE provider_review_items r \
            SET status = 'resolved', resolved_at = NOW(), updated_at = NOW() \
          WHERE r.provider_org_id = $1 AND r.status = 'open' \
            AND ($2::uuid IS NULL OR r.customer_org_id = $2) \
            AND ($3::uuid IS NULL OR r.provider_branch_id IS NOT DISTINCT FROM $3) \
            AND (r.event_id IS NULL OR EXISTS ( \
                SELECT 1 FROM provider_commercial_events e \
                 WHERE e.id = r.event_id AND e.status = 'processed'))",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(Some(customer_org_id))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(branch_id)
    .execute(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    Ok(Json(serde_json::json!({
        "status": "retried",
        "provider_org_id": provider_org_id,
        "customer_org_id": customer_org_id,
        "summary": summary,
    })))
}

fn provider_service_count(conn: &mut PgConnection, provider: Uuid, customer: Uuid) -> Result<i64, ProviderError> {
    #[derive(QueryableByName)]
    struct Total {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total: i64,
    }
    diesel::sql_query("SELECT COUNT(*) AS total FROM provider_commercial_links WHERE provider_org_id = $1 AND customer_org_id = $2 AND link_kind = 'service'")
        .bind::<diesel::sql_types::Uuid, _>(provider)
        .bind::<diesel::sql_types::Uuid, _>(customer)
        .get_result::<Total>(conn)
        .map(|row| row.total)
        .map_err(|_| ProviderError::Database)
}

fn provider_review_pending(
    conn: &mut PgConnection,
    provider: Uuid,
    customer: Uuid,
    branch_id: Uuid,
) -> Result<bool, ProviderError> {
    #[derive(QueryableByName)]
    struct Health {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        pending: bool,
    }
    diesel::sql_query("SELECT EXISTS(SELECT 1 FROM provider_review_items WHERE provider_org_id = $1 AND customer_org_id = $2 AND status = 'open' AND provider_branch_id = $3) AS pending")
        .bind::<diesel::sql_types::Uuid, _>(provider)
        .bind::<diesel::sql_types::Uuid, _>(customer)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<Health>(conn)
        .map(|row| row.pending)
        .map_err(|_| ProviderError::Database)
}
