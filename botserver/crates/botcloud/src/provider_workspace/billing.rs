//! Delegated provider Billing operations: branch-scoped invoice/quote lists,
//! quote request lifecycle and confirmed finance actions (#4239).

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::integration::{
    enqueue_and_drain, CommercialEvent, CommercialEventKind,
};
use crate::provider_workspace::authz::{
    authorize_financial_change, record_audit, require_provider, AuditEntry,
};
use crate::provider_workspace::model::{
    CreateQuoteBody, FinancialActionBody, ProviderError, ProviderScope,
};
use crate::provider_workspace::settings::load_settings;
use crate::SaasService;

#[derive(Debug, Deserialize, Default)]
pub struct BillingQuery {
    pub status: Option<String>,
    pub customer_org_id: Option<Uuid>,
}

#[derive(QueryableByName)]
struct InvoiceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    invoice_number: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    customer_name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    customer_email: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount_due: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    issue_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Date)]
    due_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct QuoteRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    quote_number: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    customer_name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    customer_email: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    issue_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Date)]
    valid_until: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    customer_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct QuoteEventRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    quote_number: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    customer_name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    customer_email: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    valid_until: NaiveDate,
}

#[derive(QueryableByName)]
struct QuoteLinkRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    customer_branch_id: Option<Uuid>,
}

#[derive(QueryableByName)]
struct InvoiceStatusRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    customer_name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    customer_email: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
}

#[derive(QueryableByName)]
struct BotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn provider_settings(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
) -> Result<crate::provider_workspace::settings::ProviderSettings, ProviderError> {
    load_settings(conn, provider_org_id)?.ok_or_else(|| {
        ProviderError::Conflict("Provider operating branch is not configured.".to_string())
    })
}

fn validate_currency(raw: &str) -> Result<String, ProviderError> {
    let currency = raw.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(ProviderError::InvalidInput(
            "Currency must be a three-letter ISO code.".to_string(),
        ));
    }
    Ok(currency)
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/billing/invoices`
pub(crate) async fn list_provider_invoices(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Query(query): Query<BillingQuery>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::BillingRead,
    )?;
    let settings = provider_settings(&mut conn, provider_org_id)?;
    let status = query.status.unwrap_or_default();
    let customer_org_id = query.customer_org_id;
    let rows = diesel::sql_query(
        "SELECT i.id, i.invoice_number, i.customer_name, i.customer_email, i.status, \
                i.total, i.amount_due, i.currency, i.issue_date, i.due_date, i.created_at \
           FROM billing_invoices i \
          WHERE i.branch_id = $1 \
            AND ($2 = '' OR i.status = $2) \
            AND ($3::uuid IS NULL OR EXISTS( \
                SELECT 1 FROM provider_commercial_links l \
                 WHERE l.provider_org_id = $4 AND l.customer_org_id = $3 \
                   AND l.link_kind = 'invoice' AND l.entity_id = i.id)) \
          ORDER BY i.created_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .bind::<diesel::sql_types::Text, _>(&status)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(customer_org_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .load::<InvoiceRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let invoices: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "number": row.invoice_number,
                "customer_name": row.customer_name,
                "customer_email": row.customer_email,
                "status": row.status,
                "total": row.total.to_string(),
                "amount_due": row.amount_due.to_string(),
                "currency": row.currency,
                "issue_date": row.issue_date,
                "due_date": row.due_date,
                "created_at": row.created_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "invoices": invoices,
    })))
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/billing/quotes`
pub(crate) async fn list_provider_quotes(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Query(query): Query<BillingQuery>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    require_provider(
        &mut conn,
        &headers,
        provider_org_id,
        ProviderScope::BillingRead,
    )?;
    let settings = provider_settings(&mut conn, provider_org_id)?;
    let status = query.status.unwrap_or_default();
    let customer_org_id = query.customer_org_id;
    let rows = diesel::sql_query(
        "SELECT q.id, q.quote_number, q.customer_name, q.customer_email, q.status, \
                q.total, q.currency, q.issue_date, q.valid_until, q.customer_id, q.created_at \
           FROM billing_quotes q \
          WHERE q.branch_id = $1 \
            AND ($2 = '' OR q.status = $2) \
            -- A customer filter must be backed by this provider's commercial
            -- link. The quote's customer_id alone is not proof that the
            -- customer belongs to the active provider workspace.
            AND ($3::uuid IS NULL OR EXISTS( \
                SELECT 1 FROM provider_commercial_links l \
                 WHERE l.provider_org_id = $4 AND l.customer_org_id = $3 \
                   AND ((l.link_kind = 'quote' AND l.entity_id = q.id) \
                        OR l.link_kind = 'account'))) \
          ORDER BY q.created_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .bind::<diesel::sql_types::Text, _>(&status)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(customer_org_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .load::<QuoteRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let quotes: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "number": row.quote_number,
                "customer_name": row.customer_name,
                "customer_email": row.customer_email,
                "status": row.status,
                "total": row.total.to_string(),
                "currency": row.currency,
                "issue_date": row.issue_date,
                "valid_until": row.valid_until,
                "customer_org_id": row.customer_id,
                "created_at": row.created_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "quotes": quotes,
    })))
}

fn ensure_linked_customer(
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
        "SELECT EXISTS(SELECT 1 FROM provider_commercial_links \
          WHERE provider_org_id = $1 AND customer_org_id = $2 AND link_kind = 'account') AS present",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(customer_org_id)
    .get_result::<ExistsRow>(conn)
    .map_err(|_| ProviderError::Database)?
    .present;
    if present {
        Ok(())
    } else {
        Err(ProviderError::NotFound(
            "Customer is not linked to this provider.".to_string(),
        ))
    }
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/quotes`
pub(crate) async fn create_provider_quote(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Json(body): Json<CreateQuoteBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized =
        require_provider(&mut conn, &headers, provider_org_id, ProviderScope::QuotesWrite)?;
    let settings = provider_settings(&mut conn, provider_org_id)?;
    ensure_linked_customer(&mut conn, provider_org_id, body.customer_org_id)?;
    if !body.amount.is_finite() || body.amount < 0.0 {
        return Err(ProviderError::InvalidInput(
            "Quote amount must be a non-negative number.".to_string(),
        ));
    }
    if body.customer_email.trim().is_empty() || body.customer_name.trim().is_empty() {
        return Err(ProviderError::InvalidInput(
            "Customer name and email are required.".to_string(),
        ));
    }
    let currency = validate_currency(&body.currency)?;
    let now = Utc::now();
    let issue_date = now.date_naive();
    let valid_until = match body
        .valid_until
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| {
            ProviderError::InvalidInput("valid_until must be a YYYY-MM-DD date.".to_string())
        })?,
        None => issue_date + chrono::Duration::days(30),
    };
    if valid_until < issue_date {
        return Err(ProviderError::InvalidInput(
            "valid_until cannot be before the issue date.".to_string(),
        ));
    }
    let bot_id = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 ORDER BY is_default_for_branch DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .get_result::<BotRow>(&mut conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .map(|row| row.id)
    .unwrap_or(Uuid::nil());
    let quote_id = Uuid::new_v4();
    let quote_number = botbilling::api_models::generate_quote_number(
        &mut conn,
        settings.operating_branch_id,
    );
    let total = botbilling::api_models::bd(body.amount);
    diesel::sql_query(
        "INSERT INTO billing_quotes \
         (id, org_id, bot_id, quote_number, customer_id, customer_name, customer_email, \
          customer_address, status, issue_date, valid_until, subtotal, tax_rate, tax_amount, \
          discount_percent, discount_amount, total, currency, notes, terms, accepted_at, \
          rejected_at, converted_invoice_id, sent_at, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, 'draft', $8, $9, $10, 0, 0, 0, 0, \
                 $10, $11, $12, NULL, NULL, NULL, NULL, NULL, $13, $13, $2)",
    )
    .bind::<diesel::sql_types::Uuid, _>(quote_id)
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Text, _>(&quote_number)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(Some(body.customer_org_id))
    .bind::<diesel::sql_types::Text, _>(&body.customer_name)
    .bind::<diesel::sql_types::Text, _>(&body.customer_email)
    .bind::<diesel::sql_types::Date, _>(issue_date)
    .bind::<diesel::sql_types::Date, _>(valid_until)
    .bind::<diesel::sql_types::Numeric, _>(total)
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(
        "Delegated provider quote request",
    ))
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .execute(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let purchase_intent_key = format!("quote:{quote_id}");
    let event = CommercialEvent {
        provider_org_id,
        provider_branch_id: Some(settings.operating_branch_id),
        customer_relationship_id: body.customer_org_id,
        customer_org_id: body.customer_org_id,
        customer_branch_id: None,
        source_event_id: format!("quote_requested:{quote_id}"),
        source: "provider_quote".to_string(),
        kind: CommercialEventKind::QuoteRequested,
        purchase_intent_key: Some(purchase_intent_key),
        stable_identity: None,
        customer_name: body.customer_name.clone(),
        customer_email: body.customer_email.clone(),
        quote_id: Some(quote_id),
        invoice_id: None,
        order_id: None,
        offer_revision: None,
        amount: Some(body.amount),
        currency: Some(currency.clone()),
        requirements: body.requirements.clone(),
        consent_email: false,
        consent_whatsapp: false,
        verified_email: false,
        responsible_owner_id: authorized.actor.user_id,
        payload: serde_json::json!({
            "quote_number": quote_number,
            "plan": body.requirements.get("plan"),
        }),
        occurred_at: now,
    };
    let enqueued = enqueue_and_drain(service.pool(), &event)
        .map_err(|_| ProviderError::Database)?;
    record_audit(
        &mut conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "quote_create",
            entity: "billing_quote",
            entity_id: Some(&quote_id.to_string()),
            reason: None,
            details: serde_json::json!({
                "customer_org_id": body.customer_org_id,
                "amount": body.amount,
                "currency": currency,
                "enqueued": enqueued,
            }),
        },
    )?;
    Ok(Json(serde_json::json!({
        "id": quote_id,
        "quote_number": quote_number,
        "customer_org_id": body.customer_org_id,
        "status": "draft",
        "total": body.amount,
        "currency": currency,
        "opportunity_event_enqueued": enqueued,
    })))
}

fn quote_customer_link(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    quote_id: Uuid,
) -> Result<QuoteLinkRow, ProviderError> {
    diesel::sql_query(
        "SELECT customer_org_id, customer_branch_id FROM provider_commercial_links \
          WHERE provider_org_id = $1 AND link_kind = 'quote' AND entity_id = $2 \
          ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(quote_id)
    .get_result::<QuoteLinkRow>(conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .ok_or_else(|| ProviderError::NotFound("Quote not found for this provider.".to_string()))
}

async fn quote_transition_response(
    service: &SaasService,
    headers: &HeaderMap,
    provider_org_id: Uuid,
    quote_id: Uuid,
    body: crate::provider_workspace::model::ReasonBody,
    accept: bool,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized =
        require_provider(&mut conn, headers, provider_org_id, ProviderScope::QuotesWrite)?;
    if body.reason.trim().chars().count() < 4 {
        return Err(ProviderError::InvalidInput(
            "A quote transition reason is required.".to_string(),
        ));
    }
    let settings = provider_settings(&mut conn, provider_org_id)?;
    let quote = diesel::sql_query(
        "SELECT quote_number, customer_name, customer_email, status, total, currency, \
                valid_until \
           FROM billing_quotes WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(quote_id)
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .get_result::<QuoteEventRow>(&mut conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .ok_or_else(|| ProviderError::NotFound("Quote not found.".to_string()))?;
    let link = quote_customer_link(&mut conn, provider_org_id, quote_id)?;
    let transitioned = if accept {
        match botbilling::quote_order::evaluate_acceptance(
            &quote.status,
            quote.valid_until,
            Utc::now().date_naive(),
        ) {
            Ok(status) => status,
            Err(botbilling::quote_order::QuoteTransitionError::Expired { valid_until }) => {
                diesel::sql_query(
                    "UPDATE billing_quotes SET status = 'expired', updated_at = NOW() \
                      WHERE id = $1 AND branch_id = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(quote_id)
                .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
                .execute(&mut conn)
                .map_err(|_| ProviderError::Database)?;
                return Err(ProviderError::Conflict(format!(
                    "Quote expired on {valid_until}; a revised quote must be explicitly accepted."
                )));
            }
            Err(error) => return Err(ProviderError::Conflict(error.to_string())),
        }
    } else {
        botbilling::quote_order::evaluate_rejection(&quote.status)
            .map_err(|error| ProviderError::Conflict(error.to_string()))?
    };
    let status = transitioned.as_str();
    diesel::sql_query(
        "UPDATE billing_quotes SET status = $3, \
            accepted_at = CASE WHEN $3 = 'accepted' THEN NOW() ELSE accepted_at END, \
            rejected_at = CASE WHEN $3 = 'rejected' THEN NOW() ELSE rejected_at END, \
            updated_at = NOW() \
          WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(quote_id)
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .bind::<diesel::sql_types::Text, _>(status)
    .execute(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    let kind = if accept {
        CommercialEventKind::QuoteAccepted
    } else {
        CommercialEventKind::QuoteDeclined
    };
    let event = CommercialEvent {
        provider_org_id,
        provider_branch_id: Some(settings.operating_branch_id),
        customer_relationship_id: link.customer_org_id,
        customer_org_id: link.customer_org_id,
        customer_branch_id: link.customer_branch_id,
        source_event_id: format!("quote_{status}:{quote_id}"),
        source: "provider_quote".to_string(),
        kind,
        purchase_intent_key: Some(format!("quote:{quote_id}")),
        stable_identity: None,
        customer_name: quote.customer_name.clone(),
        customer_email: quote.customer_email.clone().unwrap_or_default(),
        quote_id: Some(quote_id),
        invoice_id: None,
        order_id: None,
        offer_revision: None,
        amount: Some(botbilling::api_models::bd_to_f64(&quote.total)),
        currency: Some(quote.currency.clone()),
        requirements: serde_json::json!([]),
        consent_email: false,
        consent_whatsapp: false,
        verified_email: false,
        responsible_owner_id: authorized.actor.user_id,
        payload: serde_json::json!({ "quote_number": quote.quote_number }),
        occurred_at: Utc::now(),
    };
    let enqueued = enqueue_and_drain(service.pool(), &event)
        .map_err(|_| ProviderError::Database)?;
    record_audit(
        &mut conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: if accept { "quote_accept" } else { "quote_decline" },
            entity: "billing_quote",
            entity_id: Some(&quote_id.to_string()),
            reason: Some(body.reason.trim()),
            details: serde_json::json!({
                "customer_org_id": link.customer_org_id,
                "status": status,
                "enqueued": enqueued,
            }),
        },
    )?;
    Ok(Json(serde_json::json!({
        "id": quote_id,
        "status": status,
        "customer_org_id": link.customer_org_id,
        "event_enqueued": enqueued,
    })))
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/quotes/:quote_id/accept`
pub(crate) async fn accept_provider_quote(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((provider_org_id, quote_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<crate::provider_workspace::model::ReasonBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    quote_transition_response(&service, &headers, provider_org_id, quote_id, body, true).await
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/quotes/:quote_id/decline`
pub(crate) async fn decline_provider_quote(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((provider_org_id, quote_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<crate::provider_workspace::model::ReasonBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    quote_transition_response(&service, &headers, provider_org_id, quote_id, body, false).await
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/financial-actions`
pub(crate) async fn apply_provider_financial_action(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Json(body): Json<FinancialActionBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized =
        require_provider(&mut conn, &headers, provider_org_id, ProviderScope::FinanceWrite)?;
    authorize_financial_change(
        &authorized.grant,
        body.confirmed,
        body.impact_acknowledged,
        &body.reason,
    )?;
    if body.action != "void_invoice" {
        return Err(ProviderError::InvalidInput(
            "Unsupported financial action.".to_string(),
        ));
    }
    let settings = provider_settings(&mut conn, provider_org_id)?;
    let invoice = diesel::sql_query(
        "SELECT status, customer_name, customer_email, total, currency \
           FROM billing_invoices WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.entity_id)
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .get_result::<InvoiceStatusRow>(&mut conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .ok_or_else(|| ProviderError::NotFound("Invoice not found.".to_string()))?;
    if invoice.status == "paid" {
        return Err(ProviderError::Conflict(
            "A paid invoice cannot be voided through this action.".to_string(),
        ));
    }
    if invoice.status == "voided" {
        return Err(ProviderError::Conflict(
            "The invoice is already voided.".to_string(),
        ));
    }
    diesel::sql_query(
        "UPDATE billing_invoices SET status = 'voided', voided_at = NOW(), updated_at = NOW() \
          WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.entity_id)
    .bind::<diesel::sql_types::Uuid, _>(settings.operating_branch_id)
    .execute(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    record_audit(
        &mut conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "void_invoice",
            entity: "billing_invoice",
            entity_id: Some(&body.entity_id.to_string()),
            reason: Some(body.reason.trim()),
            details: serde_json::json!({
                "impact_reviewed": true,
                "confirmed": body.confirmed,
                "customer_name": invoice.customer_name,
                "customer_email": invoice.customer_email,
                "amount": botbilling::api_models::bd_to_f64(&invoice.total),
                "currency": invoice.currency,
            }),
        },
    )?;
    drop(conn);
    crate::integration::record_order_cancelled_for_invoice(
        service.pool(),
        provider_org_id,
        settings.operating_branch_id,
        body.entity_id,
        body.entity_id,
    );
    Ok(Json(serde_json::json!({
        "status": "voided",
        "invoice_id": body.entity_id,
    })))
}
