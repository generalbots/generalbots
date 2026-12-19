//! The `sales_billing_links` table: one invoice per reconciliation key (#3077).
//!
//! Kept apart from [`crate::reconcile`] because the link table is the
//! idempotency key the approval relies on — the row is inserted before the
//! invoice, so two concurrent approvals cannot both create one. The query that
//! answers "does this document own an invoice?" is what keeps a refused
//! approval from leaving the document approved without one.

use diesel::{OptionalExtension, RunQueryDsl};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::reconcile::Document;

#[derive(diesel::QueryableByName)]
pub(crate) struct LinkRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) invoice_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) invoice_number: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub(crate) total: Decimal,
}

/// The invoice already linked to a reconciliation key, if any.
pub(crate) fn find_link(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    deal_key: Uuid,
) -> Result<Option<LinkRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT l.invoice_id, i.invoice_number, i.total \
         FROM sales_billing_links l \
         JOIN billing_invoices i ON i.id = l.invoice_id \
         WHERE l.branch_id = $1 AND l.deal_key = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(deal_key)
    .get_result::<LinkRow>(conn)
    .optional()
}

/// Claims the reconciliation key. Returns `false` when another approval owns it.
pub(crate) fn claim_key(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    deal_key: Uuid,
    document: &Document,
    invoice_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    let inserted = diesel::sql_query(
        "INSERT INTO sales_billing_links \
            (branch_id, deal_key, deal_id, document_kind, document_id, invoice_id, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, NOW()) \
         ON CONFLICT (branch_id, deal_key) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(deal_key)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(document.deal_id)
    .bind::<diesel::sql_types::Text, _>(document.kind)
    .bind::<diesel::sql_types::Uuid, _>(document.id)
    .bind::<diesel::sql_types::Uuid, _>(invoice_id)
    .execute(conn)?;
    Ok(inserted == 1)
}

/// The total the invoice must carry for this document, matching
/// [`crate::reconcile::ensure_invoice`]: the shared exact Billing calculation.
pub(crate) fn document_total(document: &Document) -> Decimal {
    match crate::reconcile::document_totals(document) {
        Ok(totals) => totals.total,
        Err(_) => document.amount,
    }
}

/// The invoice that covers this document, if any (#3077).
///
/// Two links can cover one document: its own (`document_id`, written when it
/// claimed the reconciliation key) and the deal's, written by the document that
/// raised the invoice first — a quote and its order share one invoice. The deal
/// link only counts when its total matches this document, so an older approval
/// at another amount is never presented as invoiced; that document is exactly
/// the phantom the approval repairs.
pub(crate) fn document_invoice(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    document: &Document,
) -> Result<Option<LinkRow>, diesel::result::Error> {
    let total = document_total(document);
    diesel::sql_query(
        "SELECT l.invoice_id, i.invoice_number, i.total \
         FROM sales_billing_links l \
         JOIN billing_invoices i ON i.id = l.invoice_id \
         WHERE l.branch_id = $1 \
           AND (l.document_id = $2 OR (l.deal_key = $3 AND ABS(i.total - $4) <= 0.01)) \
         ORDER BY (l.document_id = $2) DESC, l.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(document.id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(document.deal_id)
    .bind::<diesel::sql_types::Numeric, _>(total)
    .get_result::<LinkRow>(conn)
    .optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reconcile::KIND_QUOTE;

    fn document(amount: i64, tax_rate: i64) -> Document {
        Document {
            kind: KIND_QUOTE,
            id: Uuid::nil(),
            number: "Q-1".to_string(),
            description: String::new(),
            customer: "Acme".to_string(),
            amount: Decimal::new(amount, 0),
            currency: "USD".to_string(),
            tax_rate: Decimal::new(tax_rate, 0),
            product_id: None,
            contact_id: None,
            deal_id: None,
            status: "approved".to_string(),
        }
    }

    #[test]
    fn test_document_total_matches_the_invoice_total_the_reconcile_writes() {
        assert_eq!(document_total(&document(5000, 0)), Decimal::new(5000, 0));
        assert_eq!(document_total(&document(5000, 18)), Decimal::new(5900, 0));
        assert_eq!(document_total(&document(120, 0)), Decimal::new(120, 0));
    }
}
