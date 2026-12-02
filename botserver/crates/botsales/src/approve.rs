//! Approval of a quote/order and the JSON both users compare (#3077).
//!
//! The reconciliation itself lives in [`crate::reconcile`]; this module is the
//! HTTP surface: it reconciles the document against its deal, and only then
//! persists `approved` — inside the same transaction, so a refused approval
//! (`409`) cannot leave a document approved without the invoice that approval
//! promises. The response names the invoice, so the CRM list can show it
//! instead of making the sales lead go hunting in Billing.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use diesel::{Connection, PgConnection, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::branch::resolve_branch;
use crate::db;
use crate::links::document_invoice;
use crate::reconcile::{
    ensure_invoice, load_document, Document, InvoiceOutcome, ReconcileError, KIND_ORDER,
    KIND_QUOTE,
};
use crate::storage::ensure_schema_sync;

const CURRENCY_NOT_SUPPLIED: &str = "USD";

/// The lifecycle state a document returns to when it was never invoiced.
fn unapproved_status(kind: &'static str) -> &'static str {
    if kind == KIND_QUOTE {
        "draft"
    } else {
        "pending"
    }
}

fn set_status(
    conn: &mut PgConnection,
    branch: Uuid,
    kind: &'static str,
    id: Uuid,
    status: &str,
) -> Result<(), diesel::result::Error> {
    let table = if kind == KIND_QUOTE {
        "sales_quotes"
    } else {
        "sales_orders"
    };
    // `table` is one of the two literals above — never caller input.
    let sql = format!("UPDATE {table} SET status = $1 WHERE id = $2 AND branch_id = $3");
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Text, _>(status)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(conn)?;
    Ok(())
}

/// Releases an approval that never produced an invoice (#3077).
///
/// Older builds stored `approved` before reconciling, so a refused approval left
/// the document approved with no invoice: the CRM then hid its Approve action
/// and the row could never be retried or corrected. A document that is approved
/// while no invoice covers it — neither its own link nor the deal's invoice at
/// its total — is exactly that half-written state, so it is put back to its
/// entry status before the conflict is reported.
fn release_phantom_approval(
    conn: &mut PgConnection,
    branch: Uuid,
    kind: &'static str,
    id: Uuid,
    document: &Document,
) {
    if document.status != "approved" {
        return;
    }
    match document_invoice(conn, branch, document) {
        Ok(None) => {
            let status = unapproved_status(kind);
            match set_status(conn, branch, kind, id, status) {
                Ok(()) => log::warn!(
                    "{kind} {id} was approved without an invoice; released back to {status} (#3077)"
                ),
                Err(error) => log::error!(
                    "could not release {kind} {id} from a phantom approval: {error}"
                ),
            }
        }
        Ok(Some(_)) => {}
        Err(error) => log::error!("could not check the invoice link of {kind} {id}: {error}"),
    }
}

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

    // Reconcile first and persist the approval in the same transaction: when
    // the deal is already invoiced for another total the whole transaction rolls
    // back, so the document keeps the status the user can act on (#3077).
    let outcome = match conn.transaction::<InvoiceOutcome, ReconcileError, _>(|tx| {
        let outcome = ensure_invoice(tx, branch, &document)?;
        set_status(tx, branch, kind, id, "approved")?;
        Ok(outcome)
    }) {
        Ok(outcome) => outcome,
        Err(ReconcileError::Db(error)) => return Err(db::map_diesel_err(error)),
        Err(ReconcileError::Conflict { existing, incoming }) => {
            release_phantom_approval(&mut conn, branch, kind, id, &document);
            return Err((
                StatusCode::CONFLICT,
                format!(
                    "this deal is already invoiced for {existing}; \
                     approve a change order instead of a second document ({incoming})"
                ),
            ));
        }
    };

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_refused_approval_puts_the_document_back_to_its_entry_status() {
        assert_eq!(unapproved_status(KIND_QUOTE), "draft");
        assert_eq!(unapproved_status(KIND_ORDER), "pending");
    }
}
