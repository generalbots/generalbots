//! SQL read model for the selling-organization timeline (#4238). Only seller
//! owned commercial tables are queried; buyer CRM content is never read.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Double, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::auth::{Grant, Scope};
use super::summary::{
    amounts_json, counts_json, dedupe_by_source, resolve_links, sync_health_json,
    LinkPermissions, TimelineEventView,
};
use super::ProviderTimelineError;

#[derive(QueryableByName)]
struct TimelineRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    source_event_id: String,
    #[diesel(sql_type = Text)]
    source: String,
    #[diesel(sql_type = Text)]
    event_kind: String,
    #[diesel(sql_type = Nullable<Text>)]
    purchase_intent_key: Option<String>,
    #[diesel(sql_type = DieselUuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = Text)]
    customer_name: String,
    #[diesel(sql_type = Text)]
    customer_email: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    quote_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    invoice_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    order_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    offer_revision: Option<String>,
    #[diesel(sql_type = Nullable<Double>)]
    amount: Option<f64>,
    #[diesel(sql_type = Nullable<Text>)]
    currency: Option<String>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    responsible_owner_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    owner_email: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    occurred_at: DateTime<Utc>,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<Text>)]
    last_error: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    processed_at: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct ReviewRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Text)]
    summary: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    customer_org_id: Option<Uuid>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct CustomerRow {
    #[diesel(sql_type = DieselUuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    xrm_account_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    owner_label: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    owner_email: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct AccountProviderRow {
    #[diesel(sql_type = DieselUuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    customer_org_id: Uuid,
}

fn load_events(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    operating_branch_id: Option<Uuid>,
    customer_org_id: Option<Uuid>,
    limit: i64,
) -> Result<Vec<TimelineEventView>, ProviderTimelineError> {
    let rows = diesel::sql_query(
        "SELECT e.id, e.source_event_id, e.source, e.event_kind, e.purchase_intent_key, \
                e.customer_org_id, e.customer_name, e.customer_email, e.quote_id, e.invoice_id, \
                e.order_id, e.offer_revision, e.amount::double precision AS amount, e.currency, \
                e.responsible_owner_id, \
                u.email AS owner_email, e.occurred_at, e.status, e.last_error, e.processed_at \
           FROM provider_commercial_events e \
           LEFT JOIN users u ON u.id = e.responsible_owner_id \
          WHERE e.provider_org_id = $1 \
            AND e.provider_branch_id IS NOT DISTINCT FROM $2 \
            AND ($3::uuid IS NULL OR e.customer_org_id = $3) \
          ORDER BY e.occurred_at DESC, e.id DESC LIMIT $4",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .bind::<Nullable<DieselUuid>, _>(operating_branch_id)
    .bind::<Nullable<DieselUuid>, _>(customer_org_id)
    .bind::<diesel::sql_types::Int8, _>(limit)
    .load::<TimelineRow>(conn)
    .map_err(|error| {
        log::warn!("XRM provider timeline query failed: {error}");
        ProviderTimelineError::database()
    })?;
    Ok(rows
        .into_iter()
        .map(|row| TimelineEventView {
            id: row.id,
            source_event_id: row.source_event_id,
            source: row.source,
            kind: row.event_kind,
            customer_org_id: row.customer_org_id,
            customer_name: row.customer_name,
            customer_email: row.customer_email,
            quote_id: row.quote_id,
            invoice_id: row.invoice_id,
            order_id: row.order_id,
            offer_revision: row.offer_revision,
            amount: row.amount,
            currency: row.currency,
            owner_id: row.responsible_owner_id,
            owner_email: row.owner_email,
            occurred_at: row.occurred_at,
            status: row.status,
            last_error: row.last_error,
            processed_at: row.processed_at,
            purchase_intent_key: row.purchase_intent_key,
        })
        .collect())
}

fn load_customers(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    operating_branch_id: Option<Uuid>,
    account_id: Option<Uuid>,
) -> Result<Vec<Value>, ProviderTimelineError> {
    let rows = diesel::sql_query(
        "SELECT l.customer_org_id, l.entity_id AS xrm_account_id, \
                COALESCE(NULLIF(btrim(a.name), ''), o.name::text, l.metadata->>'customer_name', 'Customer') AS name, \
                l.metadata->>'owner' AS owner_label, u.email AS owner_email, l.created_at \
           FROM provider_commercial_links l \
           LEFT JOIN organizations o ON o.org_id = l.customer_org_id \
           LEFT JOIN xrm_accounts a ON a.id = l.entity_id AND a.branch_id = l.provider_branch_id \
           LEFT JOIN users u ON u.id = a.owner_id \
          WHERE l.provider_org_id = $1 \
            AND l.provider_branch_id IS NOT DISTINCT FROM $2 \
            AND l.link_kind = 'account' AND ($3::uuid IS NULL OR l.entity_id = $3) \
          ORDER BY name ASC, l.created_at DESC LIMIT 200",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .bind::<Nullable<DieselUuid>, _>(operating_branch_id)
    .bind::<Nullable<DieselUuid>, _>(account_id)
    .load::<CustomerRow>(conn)
    .map_err(|error| {
        log::warn!("XRM provider timeline customers lookup failed: {error}");
        ProviderTimelineError::database()
    })?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let owner = row
                .owner_email
                .filter(|value| !value.trim().is_empty())
                .or_else(|| row.owner_label.filter(|value| !value.trim().is_empty()));
            json!({
                "customer_org_id": row.customer_org_id,
                "xrm_account_id": row.xrm_account_id,
                "name": row.name,
                "owner": owner,
                "created_at": row.created_at,
            })
        })
        .collect())
}

fn load_review_items(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    operating_branch_id: Option<Uuid>,
    customer_org_id: Option<Uuid>,
) -> Result<Vec<Value>, ProviderTimelineError> {
    let rows = diesel::sql_query(
        "SELECT id, kind, summary, customer_org_id, created_at \
           FROM provider_review_items \
          WHERE provider_org_id = $1 AND status = 'open' \
            AND provider_branch_id IS NOT DISTINCT FROM $2 \
            AND ($3::uuid IS NULL OR customer_org_id = $3) \
          ORDER BY created_at DESC LIMIT 100",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .bind::<Nullable<DieselUuid>, _>(operating_branch_id)
    .bind::<Nullable<DieselUuid>, _>(customer_org_id)
    .load::<ReviewRow>(conn)
    .map_err(|error| {
        log::warn!("XRM provider review items lookup failed: {error}");
        ProviderTimelineError::database()
    })?;
    Ok(rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "kind": row.kind,
                "summary": row.summary,
                "customer_org_id": row.customer_org_id,
                "created_at": row.created_at,
            })
        })
        .collect())
}

fn provider_json(grant: &Grant) -> Value {
    json!({
        "provider_org_id": grant.provider_org_id,
        "provider_name": grant.provider_name,
        "role": grant.role,
        "scopes": grant.scopes.iter().map(|scope| scope.as_str()).collect::<Vec<_>>(),
        "operating_branch_id": grant.operating_branch_id,
        "default_currency": grant.default_currency,
        "timezone": grant.timezone,
    })
}

fn event_json(event: &TimelineEventView, grant: &Grant, permissions: LinkPermissions) -> Value {
    let links = resolve_links(
        &grant.provider_slug,
        grant.provider_org_id,
        event.quote_id,
        event.invoice_id,
        grant.operating_branch_id,
        permissions,
    );
    let owner = match (event.owner_id, event.owner_email.as_deref()) {
        (Some(id), email) => json!({ "id": id, "email": email, "label": email }),
        (None, Some(email)) => json!({ "id": null, "email": email, "label": email }),
        _ => Value::Null,
    };
    json!({
        "id": event.id,
        "kind": event.kind,
        "source": event.source,
        "source_event_id": event.source_event_id,
        "customer_org_id": event.customer_org_id,
        "customer_name": event.customer_name,
        "customer_email": event.customer_email,
        "occurred_at": event.occurred_at,
        "status": event.status,
        "last_error": event.last_error,
        "processed_at": event.processed_at,
        "purchase_intent_key": event.purchase_intent_key,
        "offer_revision": event.offer_revision,
        "amount": event.amount,
        "currency": event.currency,
        "order_id": event.order_id,
        "owner": owner,
        "links": links,
    })
}

fn empty_response() -> Value {
    json!({
        "providers": [],
        "selected_provider": null,
        "customers": [],
        "timeline": [],
        "counts": counts_json(&[]),
        "amounts_by_currency": {},
        "review_items": [],
        "sync_health": sync_health_json(&[]),
        "incomplete_sync": false,
        "can_retry": false,
        "permissions": {
            "quote_links": false,
            "invoice_links": false,
            "service_links": false,
            "retry": false,
        },
        "access": "none",
    })
}

pub fn build_response(
    conn: &mut PgConnection,
    grants: &[Grant],
    provider_org_id: Option<Uuid>,
    customer_org_id: Option<Uuid>,
    limit: Option<i64>,
    account_id: Option<Uuid>,
) -> Result<Value, ProviderTimelineError> {
    let providers: Vec<Value> = grants.iter().map(provider_json).collect();
    let selected = match provider_org_id {
        Some(id) => grants
            .iter()
            .find(|grant| grant.provider_org_id == id)
            .ok_or_else(ProviderTimelineError::forbidden)?,
        None => match grants.first() {
            Some(grant) => grant,
            None => return Ok(empty_response()),
        },
    };
    if !selected.allows(Scope::CustomersDetail) {
        return Err(ProviderTimelineError::scope_denied("customers_detail"));
    }
    let default_currency = selected
        .default_currency
        .clone()
        .unwrap_or_else(|| "USD".to_string());
    let max = limit.unwrap_or(200).clamp(1, 500);
    let events = dedupe_by_source(load_events(
        conn,
        selected.provider_org_id,
        selected.operating_branch_id,
        customer_org_id,
        max,
    )?);
    let permissions = LinkPermissions::for_grant(selected);
    let timeline: Vec<Value> = events
        .iter()
        .map(|event| event_json(event, selected, permissions))
        .collect();
    let customers = if selected.allows(Scope::CustomersSearch) {
        load_customers(conn, selected.provider_org_id, selected.operating_branch_id, account_id)?
    } else {
        Vec::new()
    };
    let review_items = load_review_items(
        conn,
        selected.provider_org_id,
        selected.operating_branch_id,
        customer_org_id,
    )?;
    let health = sync_health_json(&events);
    let incomplete_sync = !review_items.is_empty()
        || health["pending"].as_i64().unwrap_or(0) > 0
        || health["failed"].as_i64().unwrap_or(0) > 0
        || health["review"].as_i64().unwrap_or(0) > 0;
    let can_retry = selected.can_retry();
    Ok(json!({
        "providers": providers,
        "selected_provider": provider_json(selected),
        "selected_customer_org_id": customer_org_id,
        "default_currency": default_currency,
        "customers": customers,
        "timeline": timeline,
        "counts": counts_json(&events),
        "amounts_by_currency": amounts_json(&events, &default_currency),
        "review_items": review_items,
        "sync_health": health,
        "incomplete_sync": incomplete_sync,
        "can_retry": can_retry,
        "permissions": {
            "quote_links": permissions.quote,
            "invoice_links": permissions.invoice,
            "service_links": permissions.service,
            "retry": can_retry,
        },
        "access": "granted",
    }))
}

/// Resolve the projected relationship independently of editable account fields.
pub fn account_provider_context(
    conn: &mut PgConnection,
    branch_id: Uuid,
    account_id: Uuid,
) -> Result<Option<(Uuid, Uuid)>, ProviderTimelineError> {
    let rows = diesel::sql_query(
        "SELECT DISTINCT l.provider_org_id, l.customer_org_id \
           FROM xrm_accounts a \
           JOIN provider_commercial_links l ON l.entity_id = a.id \
            AND l.provider_branch_id = a.branch_id AND l.link_kind = 'account' \
            AND l.relationship_key = 'customer:' || l.customer_org_id::text \
          WHERE a.id = $1 AND a.branch_id = $2 LIMIT 2",
    )
    .bind::<DieselUuid, _>(account_id)
    .bind::<DieselUuid, _>(branch_id)
    .load::<AccountProviderRow>(conn)
    .map_err(|error| {
        log::warn!("XRM provider account context lookup failed: {error}");
        ProviderTimelineError::database()
    })?;
    // Never pick an arbitrary seller when the relationship is ambiguous.
    Ok(match rows.as_slice() {
        [link] => Some((link.provider_org_id, link.customer_org_id)),
        _ => None,
    })
}
