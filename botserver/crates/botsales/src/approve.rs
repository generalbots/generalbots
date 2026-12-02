//! Approval of a quote/order and the JSON both users compare (#3077).
//!
//! The reconciliation itself lives in [`crate::reconcile`]; this module is the
//! HTTP surface: it flips the document to `approved` and returns the invoice it
//! reconciles against, so the CRM list can show the invoice number instead of
//! making the sales lead go hunting in Billing.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use diesel::{Connection, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::branch::resolve_branch;
use crate::db;
use crate::reconcile::{
    ensure_invoice, load_document, InvoiceOutcome, ReconcileError, KIND_ORDER, KIND_QUOTE,
};
use crate::storage::ensure_schema_sync;

const CURRENCY_NOT_SUPPLIED: &str = "USD";

async fn approve(
    headers: HeaderMap,
    raw_id: &str,
    kind: &'static str,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let id = Uuid::parse_str(raw_id.trim())
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid id: {e}")))?;
    let pool = db::pool()?;
    let branch = resolve_branch(&headers, pool);
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;

    let Some(document) = load_document(&mut conn, branch, kind, id).map_err(db::map_diesel_err)?
    else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("{kind} not found in this workspace"),
        ));
    };

    if document.status != "approved" {
        let table = if kind == KIND_QUOTE {
            "sales_quotes"
        } else {
            "sales_orders"
        };
        // `table` is one of the two literals above — never caller input.
        let sql = format!("UPDATE {table} SET status = 'approved' WHERE id = $1 AND branch_id = $2");
        diesel::sql_query(sql)
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .execute(&mut conn)
            .map_err(db::map_diesel_err)?;
    }

    let outcome = conn
        .transaction::<InvoiceOutcome, ReconcileError, _>(|conn| {
            ensure_invoice(conn, branch, &document)
        })
        .map_err(|error| match error {
            ReconcileError::Db(e) => db::map_diesel_err(e),
            ReconcileError::Conflict { existing, incoming } => (
                StatusCode::CONFLICT,
                format!(
                    "this deal is already invoiced for {existing}; \
                     approve a change order instead of a second document ({incoming})"
                ),
            ),
        })?;

    let currency = if document.currency.trim().is_empty() {
        CURRENCY_NOT_SUPPLIED.to_string()
    } else {
        document.currency.to_ascii_uppercase()
    };
    Ok(Json(json!({
        "item": {
            "id": document.id,
            "kind": document.kind,
            "number": document.number,
            "status": "approved",
            "deal_id": document.deal_id,
            "contact_id": document.contact_id,
            "amount": document.amount.to_string(),
            "currency": currency,
            "invoice_id": outcome.invoice_id,
            "invoice_number": outcome.invoice_number,
            "invoice_total": outcome.total.to_string(),
            "reused": outcome.reused,
        }
    })))
}

pub async fn approve_quote(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, String)> {
    approve(headers, &id, KIND_QUOTE).await
}

pub async fn approve_order(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, String)> {
    approve(headers, &id, KIND_ORDER).await
}
