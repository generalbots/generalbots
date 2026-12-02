//! Orders — the document an approved sale is invoiced from (#3077).
//!
//! Orders share the deal/product resolution with quotes: the total, currency
//! and tax come from the linked deal or catalog product, and a total that is
//! not a decimal is rejected instead of becoming zero.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::branch::resolve_branch;
use crate::db;
use crate::documents::{build_draft, DraftInput};
use crate::storage::ensure_schema_sync;
use crate::values::document_number;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: Uuid,
    pub order_number: String,
    pub customer: String,
    pub items: i32,
    pub total: String,
    pub currency: String,
    pub status: String,
    pub delivery: String,
    pub deal_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct NewOrder {
    #[serde(default)]
    pub order_number: String,
    #[serde(default)]
    pub customer: String,
    #[serde(default)]
    pub items: Option<i32>,
    #[serde(default)]
    pub total: String,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub tax_rate: Option<String>,
    #[serde(default)]
    pub product_id: Option<Uuid>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub delivery: String,
    #[serde(default)]
    pub deal_id: Option<Uuid>,
    #[serde(default)]
    pub contact_id: Option<Uuid>,
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

// ---------------------------------------------------------------------------
// Orders
// ---------------------------------------------------------------------------

pub async fn list_orders(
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
        order_number: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        customer: String,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        items: i32,
        #[diesel(sql_type = diesel::sql_types::Numeric)]
        total: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)]
        currency: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        delivery: String,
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
    // Same coverage join as the quotes list (#3077): an order approved after the
    // quote of the same deal reuses that invoice, so the name must survive a
    // reload even though the order owns no link row of its own.
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT o.id, o.order_number, o.customer, o.items, o.total, o.currency, o.status, \
                o.delivery, o.deal_id, o.contact_id, o.account_id, \
                p.name AS product_name, inv.invoice_id, inv.invoice_number
         FROM sales_orders o LEFT JOIN products p ON p.id = o.product_id
         LEFT JOIN LATERAL (
             SELECT i.id AS invoice_id, i.invoice_number
             FROM sales_billing_links l
             JOIN billing_invoices i ON i.id = l.invoice_id
             WHERE l.branch_id = o.branch_id
               AND (l.document_id = o.id
                    OR (l.deal_key = o.deal_id
                        AND ABS(i.total - (o.total + ROUND(o.total * o.tax_rate / 100, 2))) <= 0.01))
             ORDER BY (l.document_id = o.id) DESC, l.created_at ASC LIMIT 1
         ) inv ON TRUE
         WHERE o.branch_id = $1 ORDER BY o.created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "order_number": r.order_number, "customer": r.customer,
                "items": r.items, "total": r.total.to_string(), "currency": r.currency,
                "status": r.status, "delivery": r.delivery, "deal_id": r.deal_id,
                "contact_id": r.contact_id, "account_id": r.account_id,
                "product_name": r.product_name,
                "invoice_id": r.invoice_id, "invoice_number": r.invoice_number,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "items": items })))
}

pub async fn create_order(
    headers: HeaderMap,
    Json(req): Json<NewOrder>,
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
            title: &req.delivery,
            customer: &req.customer,
            amount: &req.total,
            currency: &req.currency,
            tax_rate: req.tax_rate.as_deref(),
        },
    )?;
    let id = Uuid::new_v4();
    let onum = document_number("O", &req.order_number, Utc::now().timestamp());
    diesel::sql_query(
        "INSERT INTO sales_orders (id, order_number, customer, items, total, currency, \
                tax_rate, product_id, status, delivery, deal_id, contact_id, account_id, \
                created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, NOW(), $14)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&onum)
    .bind::<diesel::sql_types::Text, _>(&draft.customer)
    .bind::<diesel::sql_types::Integer, _>(req.items.unwrap_or(1))
    .bind::<diesel::sql_types::Numeric, _>(draft.amount)
    .bind::<diesel::sql_types::Text, _>(&draft.currency)
    .bind::<diesel::sql_types::Numeric, _>(draft.tax_rate)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(draft.product_id)
    .bind::<diesel::sql_types::Text, _>(crate::values::status_or_default(&req.status, "pending"))
    .bind::<diesel::sql_types::Text, _>(&req.delivery)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(req.deal_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(draft.contact_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(draft.account_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({
        "item": {
            "id": id, "order_number": onum, "customer": draft.customer,
            "total": draft.amount.to_string(), "currency": draft.currency,
            "tax_rate": draft.tax_rate.to_string(), "deal_id": req.deal_id,
            "contact_id": draft.contact_id, "account_id": draft.account_id,
        }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_order_payload_tolerates_missing_optional_fields() {
        let order: Result<NewOrder, _> = serde_json::from_str(r#"{"customer":"Ada"}"#);
        assert!(order.is_ok(), "an order with only a customer must deserialize");
        if let Ok(order) = order {
            assert_eq!(order.customer, "Ada");
            assert!(order.items.is_none());
            assert!(order.total.is_empty());
            assert!(order.currency.is_empty());
        }
    }
}
