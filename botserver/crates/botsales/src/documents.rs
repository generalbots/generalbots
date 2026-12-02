//! Quotes — the billable document raised from a won deal (#3077).
//!
//! A quote is never a free-text amount on its own: the amount, currency and
//! tax come from the linked deal or from a catalog product when the caller does
//! not override them, and a `deal_id` that belongs to another branch is
//! rejected. The list and the writes stay constrained to the caller's branch,
//! so two people in the same workspace see the same rows.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::branch::resolve_branch;
use crate::db;
use crate::sources::{lookup_deal, lookup_product};
use crate::storage::ensure_schema_sync;
use crate::values::{document_number, normalize_currency, parse_amount, parse_percent};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quote {
    pub id: Uuid,
    pub quote_number: String,
    pub title: String,
    pub customer: String,
    pub amount: String,
    pub currency: String,
    pub valid_until: Option<chrono::NaiveDate>,
    pub status: String,
    pub deal_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct NewQuote {
    #[serde(default)]
    pub quote_number: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub customer: String,
    #[serde(default)]
    pub amount: String,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub tax_rate: Option<String>,
    #[serde(default)]
    pub product_id: Option<Uuid>,
    #[serde(default)]
    pub valid_until: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub deal_id: Option<Uuid>,
    #[serde(default)]
    pub contact_id: Option<Uuid>,
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

pub(crate) struct Draft {
    pub(crate) title: String,
    pub(crate) customer: String,
    pub(crate) amount: Decimal,
    pub(crate) currency: String,
    pub(crate) tax_rate: Decimal,
    pub(crate) contact_id: Option<Uuid>,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
}

pub(crate) struct DraftInput<'a> {
    pub(crate) branch: Uuid,
    pub(crate) deal_id: Option<Uuid>,
    pub(crate) contact_id: Option<Uuid>,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) title: &'a str,
    pub(crate) customer: &'a str,
    pub(crate) amount: &'a str,
    pub(crate) currency: &'a str,
    pub(crate) tax_rate: Option<&'a str>,
}

fn bad_request(message: String) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message)
}

/// Resolves every inherited value, rejecting references outside the branch.
pub(crate) fn build_draft(
    conn: &mut diesel::PgConnection,
    input: DraftInput<'_>,
) -> Result<Draft, (StatusCode, String)> {
    let deal = match input.deal_id {
        Some(id) => Some(lookup_deal(conn, input.branch, id).ok_or_else(|| {
            bad_request(format!(
                "deal {id} does not exist in this workspace"
            ))
        })?),
        None => None,
    };
    let product = match input.product_id {
        Some(id) => Some(lookup_product(conn, input.branch, id).ok_or_else(|| {
            bad_request(format!(
                "product {id} does not exist in this catalog"
            ))
        })?),
        None => None,
    };

    let explicit = parse_amount(input.amount).map_err(bad_request)?;
    let amount = explicit
        .or_else(|| product.as_ref().map(|p| p.price))
        .or_else(|| deal.as_ref().and_then(|d| d.value))
        .unwrap_or(Decimal::ZERO);

    let currency = if input.currency.trim().is_empty() {
        product
            .as_ref()
            .map(|p| normalize_currency(&p.currency))
            .or_else(|| deal.as_ref().and_then(|d| d.currency.clone()))
            .unwrap_or_else(|| "USD".to_string())
    } else {
        normalize_currency(input.currency)
    };

    let tax_rate = match input.tax_rate {
        Some(raw) if !raw.trim().is_empty() => parse_percent(Some(raw)).map_err(bad_request)?,
        _ => product.as_ref().map(|p| p.tax_rate).unwrap_or(Decimal::ZERO),
    };

    let title = if input.title.trim().is_empty() {
        product
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_default()
    } else {
        input.title.to_string()
    };

    let contact_id = input
        .contact_id
        .or_else(|| deal.as_ref().and_then(|d| d.contact_id));
    let customer = if input.customer.trim().is_empty() {
        contact_id.map(|id| id.to_string()).unwrap_or_default()
    } else {
        input.customer.to_string()
    };

    Ok(Draft {
        title,
        customer,
        amount,
        currency,
        tax_rate,
        contact_id,
        account_id: input.account_id.or_else(|| deal.as_ref().and_then(|d| d.account_id)),
        product_id: input.product_id,
    })
}
// ---------------------------------------------------------------------------
// Quotes
// ---------------------------------------------------------------------------

pub async fn list_quotes(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let branch = resolve_branch(&headers, pool);
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        quote_number: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        customer: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)]
        amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)]
        currency: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
        valid_until: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        deal_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        contact_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        account_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        product_name: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        invoice_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        invoice_number: Option<String>,
    }
    // The invoice is joined branch-scoped so the list can name it after a reload
    // (#3077): a document is covered by its own link, or by the deal's invoice
    // when that invoice carries the same total (a quote and its order share one).
    // `ROUND` mirrors `reconcile::ensure_invoice`, where tax is applied to the
    // subtotal before the total is compared.
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT q.id, q.quote_number, q.title, q.customer, q.amount, q.currency, \
                q.valid_until, q.status, q.deal_id, q.contact_id, q.account_id, \
                p.name AS product_name, inv.invoice_id, inv.invoice_number
         FROM sales_quotes q LEFT JOIN products p ON p.id = q.product_id
         LEFT JOIN LATERAL (
             SELECT i.id AS invoice_id, i.invoice_number
             FROM sales_billing_links l
             JOIN billing_invoices i ON i.id = l.invoice_id
             WHERE l.branch_id = q.branch_id
               AND (l.document_id = q.id
                    OR (l.deal_key = q.deal_id
                        AND ABS(i.total - (q.amount + ROUND(q.amount * q.tax_rate / 100, 2))) <= 0.01))
             ORDER BY (l.document_id = q.id) DESC, l.created_at ASC LIMIT 1
         ) inv ON TRUE
         WHERE q.branch_id = $1 ORDER BY q.created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "quote_number": r.quote_number, "title": r.title,
                "customer": r.customer, "amount": r.amount.to_string(),
                "currency": r.currency, "valid_until": r.valid_until, "status": r.status,
                "deal_id": r.deal_id, "contact_id": r.contact_id, "account_id": r.account_id,
                "product_name": r.product_name,
                "invoice_id": r.invoice_id, "invoice_number": r.invoice_number,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "items": items })))
}

pub async fn create_quote(
    headers: HeaderMap,
    Json(req): Json<NewQuote>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let branch = resolve_branch(&headers, pool);
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let draft = build_draft(
        &mut conn,
        DraftInput {
            branch,
            deal_id: req.deal_id,
            contact_id: req.contact_id,
            account_id: req.account_id,
            product_id: req.product_id,
            title: &req.title,
            customer: &req.customer,
            amount: &req.amount,
            currency: &req.currency,
            tax_rate: req.tax_rate.as_deref(),
        },
    )?;
    let id = Uuid::new_v4();
    let qnum = document_number("Q", &req.quote_number, Utc::now().timestamp());
    diesel::sql_query(
        "INSERT INTO sales_quotes (id, quote_number, title, customer, amount, currency, \
                tax_rate, product_id, valid_until, status, deal_id, contact_id, account_id, \
                created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, NOW(), $14)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&qnum)
    .bind::<diesel::sql_types::Text, _>(&draft.title)
    .bind::<diesel::sql_types::Text, _>(&draft.customer)
    .bind::<diesel::sql_types::Numeric, _>(draft.amount)
    .bind::<diesel::sql_types::Text, _>(&draft.currency)
    .bind::<diesel::sql_types::Numeric, _>(draft.tax_rate)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(draft.product_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(req.valid_until)
    .bind::<diesel::sql_types::Text, _>(crate::values::status_or_default(&req.status, "draft"))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(req.deal_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(draft.contact_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(draft.account_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({
        "item": {
            "id": id, "quote_number": qnum, "title": draft.title,
            "customer": draft.customer, "amount": draft.amount.to_string(),
            "currency": draft.currency, "tax_rate": draft.tax_rate.to_string(),
            "deal_id": req.deal_id, "contact_id": draft.contact_id,
            "account_id": draft.account_id,
        }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_quote_payload_tolerates_missing_optional_fields() {
        let quote: Result<NewQuote, _> = serde_json::from_str(r#"{"title":"Proposal"}"#);
        assert!(quote.is_ok(), "a quote with only a title must deserialize");
        if let Ok(quote) = quote {
            assert_eq!(quote.title, "Proposal");
            assert!(quote.valid_until.is_none());
            assert!(quote.amount.is_empty());
            assert!(quote.currency.is_empty());
            assert!(quote.product_id.is_none());
        }
    }

    #[test]
    fn test_quote_payload_accepts_a_catalog_product_and_currency() {
        let raw = r#"{"product_id":"c557685f-c000-46fc-8698-01a5600dacb3","currency":"eur","tax_rate":"18"}"#;
        let quote: Result<NewQuote, _> = serde_json::from_str(raw);
        assert!(quote.is_ok(), "a product-backed quote must deserialize");
        if let Ok(quote) = quote {
            assert!(quote.product_id.is_some());
            assert_eq!(quote.currency, "eur");
            assert_eq!(quote.tax_rate.as_deref(), Some("18"));
        }
    }
}
