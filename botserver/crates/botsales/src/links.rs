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

#[derive(diesel::QueryableByName)]
struct LinkInvoiceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    invoice_id: Uuid,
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

/// Whether this document already owns an invoice.
///
/// A document is invoiced exactly when its own link row exists; the deal link
/// can belong to a different document (a quote invoiced before its order), so
/// only `document_id` answers the question the approval needs (#3077).
pub(crate) fn document_has_invoice(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    document_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT invoice_id FROM sales_billing_links \
         WHERE branch_id = $1 AND document_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(document_id)
    .get_result::<LinkInvoiceRow>(conn)
    .optional()?;
    Ok(row.map(|link| link.invoice_id).is_some())
}
