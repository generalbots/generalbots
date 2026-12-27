//! Transactional downstream handoff for a committed POS order (#4440).
//!
//! The XRM order, Billing invoice (with every POS line), reconciliation link
//! and recorded receipt are written in one transaction. Any failure rolls the
//! whole downstream set back and marks the POS order pending with the step that
//! failed, so a retry never duplicates a record or replays a completed payment.

use axum::http::StatusCode;
use chrono::{Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Integer, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::db;
use crate::handlers::Order;
use crate::handoff::HandoffIntent;
use crate::handoff_store::{
    billing_scope, load_stored, order_from_stored, parse_price, product_description,
};

struct TxFailure {
    step: &'static str,
    error: diesel::result::Error,
}

impl From<diesel::result::Error> for TxFailure {
    fn from(error: diesel::result::Error) -> Self {
        Self::at("transaction", error)
    }
}

impl TxFailure {
    fn at(step: &'static str, error: diesel::result::Error) -> Self {
        Self { step, error }
    }
}

fn short_id(id: Uuid) -> String {
    id.simple().to_string().chars().take(12).collect()
}

struct InvoiceDoc<'a> {
    row: &'a crate::handoff_store::StoredOrder,
    intent: &'a HandoffIntent,
    xrm_order_id: Uuid,
    subtotal: Decimal,
    tax_rate: Decimal,
    now: chrono::DateTime<Utc>,
}

fn mark_walk_in(order: &mut crate::handoff_store::StoredOrder) {
    order.handoff_status = "walk_in".to_string();
    order.handoff_pending_step = None;
}

pub(crate) fn complete_handoff(
    conn: &mut PgConnection,
    branch: Uuid,
    order_id: Uuid,
    intent: &HandoffIntent,
) -> Result<Order, (StatusCode, String)> {
    let existing = load_stored(conn, branch, order_id, false)
        .map_err(db::map_diesel_err)?
        .ok_or((StatusCode::NOT_FOUND, format!("Order {order_id} not found")))?;
    if existing.contact_id.is_none() && existing.account_id.is_none() {
        let mut walk_in = existing;
        if walk_in.handoff_status != "walk_in" || walk_in.handoff_pending_step.is_some() {
            let _ = diesel::sql_query(
                "UPDATE pos_orders SET handoff_status = 'walk_in', handoff_pending_step = NULL \
                 WHERE id = $1 AND branch_id = $2",
            )
            .bind::<SqlUuid, _>(order_id)
            .bind::<SqlUuid, _>(branch)
            .execute(conn);
            mark_walk_in(&mut walk_in);
        }
        return Ok(order_from_stored(walk_in));
    }
    if existing.handoff_status == "completed"
        && existing.xrm_order_id.is_some()
        && existing.invoice_id.is_some()
        && existing.payment_id.is_some()
    {
        return Ok(order_from_stored(existing));
    }

    let result = conn.transaction::<(), TxFailure, _>(|tx| {
        let row = load_stored(tx, branch, order_id, true)
            .map_err(|error| TxFailure::at("xrm_order", error))?
            .ok_or(TxFailure::at(
                "xrm_order",
                diesel::result::Error::NotFound,
            ))?;
        let now = Utc::now();
        let subtotal = row.total - row.tax;
        let tax_rate = if subtotal.is_zero() {
            Decimal::ZERO
        } else {
            (row.tax * Decimal::new(100, 0) / subtotal).round_dp(2)
        };
        let (invoice_branch, org_id, bot_id) =
            billing_scope(tx, branch).map_err(|error| TxFailure::at("invoice", error))?;

        let xrm_order_id = ensure_xrm_order(tx, branch, &row, intent, subtotal, tax_rate, now)?;
        let invoice_id = ensure_invoice(
            tx,
            branch,
            invoice_branch,
            (org_id, bot_id),
            InvoiceDoc {
                row: &row,
                intent,
                xrm_order_id,
                subtotal,
                tax_rate,
                now,
            },
        )?;
        let payment_id = ensure_receipt(tx, branch, org_id, bot_id, &row, intent, invoice_id, now)?;

        diesel::sql_query(
            "UPDATE sales_orders SET status = 'approved' WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(xrm_order_id)
        .bind::<SqlUuid, _>(branch)
        .execute(tx)
        .map_err(|error| TxFailure::at("xrm_order", error))?;

        diesel::sql_query(
            "UPDATE pos_orders SET xrm_order_id = $3, invoice_id = $4, payment_id = $5, \
             handoff_status = 'completed', handoff_pending_step = NULL \
             WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(order_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Nullable<SqlUuid>, _>(Some(xrm_order_id))
        .bind::<Nullable<SqlUuid>, _>(Some(invoice_id))
        .bind::<Nullable<SqlUuid>, _>(Some(payment_id))
        .execute(tx)
        .map_err(|error| TxFailure::at("receipt", error))?;
        Ok(())
    });

    if let Err(failure) = result {
        log::warn!(
            "POS order {order_id} handoff pending at {}: {}",
            failure.step,
            failure.error
        );
        let _ = diesel::sql_query(
            "UPDATE pos_orders SET handoff_status = 'pending', handoff_pending_step = $3 \
             WHERE id = $1 AND branch_id = $2 AND handoff_status <> 'completed'",
        )
        .bind::<SqlUuid, _>(order_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Nullable<Text>, _>(Some(failure.step))
        .execute(conn);
    }

    let updated = load_stored(conn, branch, order_id, false)
        .map_err(db::map_diesel_err)?
        .ok_or((StatusCode::NOT_FOUND, format!("Order {order_id} not found")))?;
    Ok(order_from_stored(updated))
}

fn ensure_xrm_order(
    tx: &mut PgConnection,
    branch: Uuid,
    row: &crate::handoff_store::StoredOrder,
    intent: &HandoffIntent,
    subtotal: Decimal,
    tax_rate: Decimal,
    now: chrono::DateTime<Utc>,
) -> Result<Uuid, TxFailure> {
    if let Some(id) = row.xrm_order_id {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    let units: i64 = row.items.iter().map(|item| item.quantity.max(0)).sum();
    let item_count = units.min(i64::from(i32::MAX)) as i32;
    let first_product = row.items.first().map(|item| item.product_id);
    diesel::sql_query(
        "INSERT INTO sales_orders \
         (id, order_number, customer, items, total, currency, tax_rate, product_id, \
          status, delivery, deal_id, contact_id, account_id, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending', 'POS sale', NULL, \
                 $9, $10, $11, $12)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(format!("POS-{}", short_id(id)))
    .bind::<Text, _>(&intent.customer_name)
    .bind::<Integer, _>(item_count)
    .bind::<Numeric, _>(subtotal)
    .bind::<Text, _>(&intent.currency)
    .bind::<Numeric, _>(tax_rate)
    .bind::<Nullable<SqlUuid>, _>(first_product)
    .bind::<Nullable<SqlUuid>, _>(row.contact_id)
    .bind::<Nullable<SqlUuid>, _>(row.account_id)
    .bind::<Timestamptz, _>(now)
    .bind::<SqlUuid, _>(branch)
    .execute(tx)
    .map_err(|error| TxFailure::at("xrm_order", error))?;
    Ok(id)
}

fn ensure_invoice(
    tx: &mut PgConnection,
    branch: Uuid,
    invoice_branch: Uuid,
    scope: (Uuid, Uuid),
    doc: InvoiceDoc<'_>,
) -> Result<Uuid, TxFailure> {
    let (org_id, bot_id) = scope;
    let (row, intent, xrm_order_id, subtotal, tax_rate, now) = (
        doc.row,
        doc.intent,
        doc.xrm_order_id,
        doc.subtotal,
        doc.tax_rate,
        doc.now,
    );
    if let Some(id) = row.invoice_id {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    let issue_date = now.date_naive();
    let due_date = issue_date + Duration::days(30);
    let reference = row.payment_reference.as_deref().unwrap_or("");
    let notes = format!(
        "POS order {}; XRM order {}; payment reference {}; account {}",
        row.id,
        xrm_order_id,
        reference,
        row.account_id.map(|id| id.to_string()).unwrap_or_default()
    );
    let customer_id = row.contact_id.or(row.account_id);
    diesel::sql_query(
        "INSERT INTO billing_invoices \
         (id, org_id, bot_id, invoice_number, customer_id, customer_name, \
          customer_email, status, issue_date, due_date, subtotal, tax_rate, \
          tax_amount, discount_percent, discount_amount, total, amount_paid, \
          amount_due, currency, notes, sent_at, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'sent', $8, $9, $10, $11, $12, \
                 0, 0, $13, 0, $13, $14, $15, $16, $16, $16, $17)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(format!("POS-INV-{}", short_id(id)))
    .bind::<Nullable<SqlUuid>, _>(customer_id)
    .bind::<Text, _>(&intent.customer_name)
    .bind::<Nullable<Text>, _>(intent.customer_email.as_deref())
    .bind::<diesel::sql_types::Date, _>(issue_date)
    .bind::<diesel::sql_types::Date, _>(due_date)
    .bind::<Numeric, _>(subtotal)
    .bind::<Numeric, _>(tax_rate)
    .bind::<Numeric, _>(row.tax)
    .bind::<Numeric, _>(row.total)
    .bind::<Text, _>(&intent.currency)
    .bind::<Text, _>(&notes)
    .bind::<Timestamptz, _>(now)
    .bind::<SqlUuid, _>(invoice_branch)
    .execute(tx)
    .map_err(|error| TxFailure::at("invoice", error))?;
    for (index, line) in row.items.iter().enumerate() {
        let amount = parse_price(&line.unit_price) * Decimal::from(line.quantity);
        let description = product_description(tx, branch, line.product_id);
        diesel::sql_query(
            "INSERT INTO billing_invoice_items \
             (id, invoice_id, product_id, description, quantity, unit_price, \
              discount_percent, tax_rate, amount, sort_order, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, 0, $7, $8, $9, $10)",
        )
        .bind::<SqlUuid, _>(Uuid::new_v4())
        .bind::<SqlUuid, _>(id)
        .bind::<Nullable<SqlUuid>, _>(Some(line.product_id))
        .bind::<Text, _>(&description)
        .bind::<Numeric, _>(Decimal::from(line.quantity))
        .bind::<Numeric, _>(parse_price(&line.unit_price))
        .bind::<Numeric, _>(tax_rate)
        .bind::<Numeric, _>(amount)
        .bind::<Integer, _>(index.min(i32::MAX as usize) as i32)
        .bind::<Timestamptz, _>(now)
        .execute(tx)
        .map_err(|error| TxFailure::at("invoice", error))?;
    }
    diesel::sql_query(
        "INSERT INTO sales_billing_links \
         (branch_id, deal_key, deal_id, document_kind, document_id, invoice_id, created_at) \
         VALUES ($1, $2, NULL, 'order', $2, $3, $4)",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(xrm_order_id)
    .bind::<SqlUuid, _>(id)
    .bind::<Timestamptz, _>(now)
    .execute(tx)
    .map_err(|error| TxFailure::at("invoice", error))?;
    Ok(id)
}

fn ensure_receipt(
    tx: &mut PgConnection,
    branch: Uuid,
    org_id: Uuid,
    bot_id: Uuid,
    row: &crate::handoff_store::StoredOrder,
    intent: &HandoffIntent,
    invoice_id: Uuid,
    now: chrono::DateTime<Utc>,
) -> Result<Uuid, TxFailure> {
    if let Some(id) = row.payment_id {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    let reference = row
        .payment_reference
        .clone()
        .unwrap_or_else(|| format!("pos:{}", row.id));
    let notes = format!(
        "POS order {} receipt; payment method recorded, settlement not confirmed",
        row.id
    );
    diesel::sql_query(
        "INSERT INTO billing_payments \
         (id, org_id, bot_id, invoice_id, payment_number, amount, currency, \
          payment_method, payment_reference, status, payer_name, payer_email, \
          notes, paid_at, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'recorded', $10, $11, \
                 $12, $13, $13, $14)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Nullable<SqlUuid>, _>(Some(invoice_id))
    .bind::<Text, _>(format!("POS-{}", row.id))
    .bind::<Numeric, _>(row.total)
    .bind::<Text, _>(&intent.currency)
    .bind::<Text, _>(&row.payment_method)
    .bind::<Text, _>(&reference)
    .bind::<Text, _>(&intent.customer_name)
    .bind::<Nullable<Text>, _>(intent.customer_email.as_deref())
    .bind::<Text, _>(&notes)
    .bind::<Timestamptz, _>(now)
    .bind::<SqlUuid, _>(branch)
    .execute(tx)
    .map_err(|error| TxFailure::at("receipt", error))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff_store::StoredOrder;

    fn stored_order(handoff_status: &str, pending_step: Option<&str>) -> StoredOrder {
        StoredOrder {
            id: Uuid::nil(),
            items: Vec::new(),
            tax: Decimal::ZERO,
            total: Decimal::ZERO,
            status: "completed".to_string(),
            payment_method: "cash".to_string(),
            currency: "USD".to_string(),
            contact_id: None,
            account_id: None,
            settlement_status: "method_recorded".to_string(),
            handoff_status: handoff_status.to_string(),
            handoff_pending_step: pending_step.map(str::to_string),
            xrm_order_id: None,
            invoice_id: None,
            payment_id: None,
            payment_reference: None,
            client_reference: None,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn a_walk_in_retry_clears_stale_pending_fields_before_returning() {
        let mut order = stored_order("pending", Some("xrm_order"));
        mark_walk_in(&mut order);
        assert_eq!(order.handoff_status, "walk_in");
        assert!(order.handoff_pending_step.is_none());
    }

    #[test]
    fn short_id_is_stable_and_printable() {
        let id = Uuid::from_u128(0x1234_5678_9abc_def0_1234_5678_9abc_def0);
        assert_eq!(short_id(id), "123456789abc");
        assert_eq!(short_id(id).len(), 12);
    }
}
