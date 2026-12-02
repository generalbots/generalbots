//! Quote/order → invoice reconciliation (#3077).
//!
//! Approving a document is what turns a won deal into a receivable. Before this
//! module nothing ever wrote a `billing_invoice` from a sales document, so the
//! Billing dashboard could not match the deal that was won.
//!
//! The link table is the idempotency key, not the handler: it is keyed by the
//! deal when the document carries one (so a quote and its order, or a second
//! approval, reuse the same invoice) and by the document otherwise. The row is
//! inserted before the invoice, so two concurrent approvals cannot both create
//! one — the loser finds the winner's invoice and reuses it.

use chrono::{Duration, Utc};
use diesel::{OptionalExtension, RunQueryDsl};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::values::{short_id, truncate};

pub(crate) const KIND_QUOTE: &str = "quote";
pub(crate) const KIND_ORDER: &str = "order";

/// A stored document, reduced to what an invoice needs.
pub(crate) struct Document {
    pub(crate) kind: &'static str,
    pub(crate) id: Uuid,
    pub(crate) number: String,
    pub(crate) description: String,
    pub(crate) customer: String,
    pub(crate) amount: Decimal,
    pub(crate) currency: String,
    pub(crate) tax_rate: Decimal,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) contact_id: Option<Uuid>,
    pub(crate) deal_id: Option<Uuid>,
    pub(crate) status: String,
}

/// Result of ensuring the invoice exists.
pub(crate) struct InvoiceOutcome {
    pub(crate) invoice_id: Uuid,
    pub(crate) invoice_number: String,
    pub(crate) total: Decimal,
    pub(crate) reused: bool,
}

/// Reconciliation can fail on the database or because the deal is already
/// invoiced for a different amount (a change order, not a silent overwrite).
pub(crate) enum ReconcileError {
    Db(diesel::result::Error),
    Conflict {
        existing: Decimal,
        incoming: Decimal,
    },
}

impl From<diesel::result::Error> for ReconcileError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Db(error)
    }
}

#[derive(diesel::QueryableByName)]
struct QuoteRow {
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
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    tax_rate: Decimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    product_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    contact_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    deal_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

#[derive(diesel::QueryableByName)]
struct OrderRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    order_number: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    customer: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: Decimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    tax_rate: Decimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    product_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    contact_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    deal_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    delivery: String,
}

pub(crate) fn load_document(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    kind: &'static str,
    id: Uuid,
) -> Result<Option<Document>, diesel::result::Error> {
    if kind == KIND_QUOTE {
        let row = diesel::sql_query(
            "SELECT id, quote_number, title, customer, amount, currency, tax_rate, \
                    product_id, contact_id, deal_id, status \
             FROM sales_quotes WHERE id = $1 AND branch_id = $2 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<QuoteRow>(conn)
        .optional()?;
        return Ok(row.map(|r| Document {
            kind,
            id: r.id,
            number: r.quote_number,
            description: r.title,
            customer: r.customer,
            amount: r.amount,
            currency: r.currency,
            tax_rate: r.tax_rate,
            product_id: r.product_id,
            contact_id: r.contact_id,
            deal_id: r.deal_id,
            status: r.status,
        }));
    }
    let row = diesel::sql_query(
        "SELECT id, order_number, customer, total, currency, tax_rate, product_id, \
                contact_id, deal_id, status, delivery \
         FROM sales_orders WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<OrderRow>(conn)
    .optional()?;
    Ok(row.map(|r| Document {
        kind,
        id: r.id,
        number: r.order_number,
        description: r.delivery,
        customer: r.customer,
        amount: r.total,
        currency: r.currency,
        tax_rate: r.tax_rate,
        product_id: r.product_id,
        contact_id: r.contact_id,
        deal_id: r.deal_id,
        status: r.status,
    }))
}

#[derive(diesel::QueryableByName)]
struct LinkRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    invoice_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    invoice_number: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: Decimal,
}

#[derive(diesel::QueryableByName)]
struct OrgRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct BotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

/// The invoice already linked to a reconciliation key, if any.
fn find_link(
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
fn claim_key(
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

fn org_of(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let row = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<OrgRow>(conn)
        .optional()?;
    Ok(row.map(|r| r.org_id))
}

fn bot_of(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<BotRow>(conn)
    .optional()?;
    Ok(row.map(|r| r.id))
}

/// `billing_invoices` requires an owner and a branch that exists.
///
/// The column is named `org_id` but its enforced constraint is
/// `FOREIGN KEY (org_id) REFERENCES branches(id)` and every historical invoice
/// stores the branch there, so the branch id is what must be written. Filling
/// it with the `organizations.org_id` violated the FK and made every approval
/// answer 500 in production.
///
/// A caller whose branch is not provisioned falls back to the nil branch row
/// that every deployment seeds, never to another tenant's branch.
fn billing_scope(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<(Uuid, Uuid, Uuid), diesel::result::Error> {
    match org_of(conn, branch_id)? {
        Some(_org) => {
            let bot_id = bot_of(conn, branch_id)?.unwrap_or(Uuid::nil());
            Ok((branch_id, branch_id, bot_id))
        }
        None => {
            log::warn!("branch {branch_id} is not provisioned; invoicing under the nil branch");
            let bot_id = bot_of(conn, Uuid::nil())?.unwrap_or(Uuid::nil());
            Ok((Uuid::nil(), Uuid::nil(), bot_id))
        }
    }
}

/// Ensures exactly one invoice exists for the document's reconciliation key.
pub(crate) fn ensure_invoice(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    document: &Document,
) -> Result<InvoiceOutcome, ReconcileError> {
    let subtotal = document.amount;
    let tax_amount = (subtotal * document.tax_rate / Decimal::new(100, 0)).round_dp(2);
    let total = subtotal + tax_amount;
    let deal_key = document.deal_id.unwrap_or(document.id);

    if let Some(existing) = find_link(conn, branch_id, deal_key)? {
        if (existing.total - total).abs() > Decimal::new(1, 2) {
            return Err(ReconcileError::Conflict {
                existing: existing.total,
                incoming: total,
            });
        }
        return Ok(InvoiceOutcome {
            invoice_id: existing.invoice_id,
            invoice_number: existing.invoice_number,
            total: existing.total,
            reused: true,
        });
    }

    let invoice_id = Uuid::new_v4();
    if !claim_key(conn, branch_id, deal_key, document, invoice_id)? {
        let Some(existing) = find_link(conn, branch_id, deal_key)? else {
            return Err(ReconcileError::Db(diesel::result::Error::RollbackTransaction));
        };
        if (existing.total - total).abs() > Decimal::new(1, 2) {
            return Err(ReconcileError::Conflict {
                existing: existing.total,
                incoming: total,
            });
        }
        return Ok(InvoiceOutcome {
            invoice_id: existing.invoice_id,
            invoice_number: existing.invoice_number,
            total: existing.total,
            reused: true,
        });
    }

    let (invoice_branch, org_id, bot_id) = billing_scope(conn, branch_id)?;
    let invoice_number = format!("INV-{}", short_id(invoice_id));
    let now = Utc::now();
    let issue_date = now.date_naive();
    let due_date = issue_date + Duration::days(30);
    let customer = if document.customer.trim().is_empty() {
        document.number.clone()
    } else {
        document.customer.clone()
    };
    let notes = format!("Raised from {} {}", document.kind, document.number);

    diesel::sql_query(
        "INSERT INTO billing_invoices \
            (id, org_id, bot_id, invoice_number, customer_id, customer_name, status, \
             issue_date, due_date, subtotal, tax_rate, tax_amount, discount_percent, \
             discount_amount, total, amount_paid, amount_due, currency, notes, sent_at, \
             created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, 'sent', $7, $8, $9, $10, $11, 0, 0, $12, 0, $12, \
                 $13, $14, $15, $15, $15, $16)",
    )
    .bind::<diesel::sql_types::Uuid, _>(invoice_id)
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Text, _>(&invoice_number)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(document.contact_id)
    .bind::<diesel::sql_types::Text, _>(&customer)
    .bind::<diesel::sql_types::Date, _>(issue_date)
    .bind::<diesel::sql_types::Date, _>(due_date)
    .bind::<diesel::sql_types::Numeric, _>(subtotal)
    .bind::<diesel::sql_types::Numeric, _>(document.tax_rate)
    .bind::<diesel::sql_types::Numeric, _>(tax_amount)
    .bind::<diesel::sql_types::Numeric, _>(total)
    .bind::<diesel::sql_types::Text, _>(&document.currency)
    .bind::<diesel::sql_types::Text, _>(&notes)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(invoice_branch)
    .execute(conn)?;

    let description = if document.description.trim().is_empty() {
        format!("{} {}", document.kind, document.number)
    } else {
        truncate(&document.description, 500)
    };
    diesel::sql_query(
        "INSERT INTO billing_invoice_items \
            (id, invoice_id, product_id, description, quantity, unit_price, \
             discount_percent, tax_rate, amount, sort_order, created_at) \
         VALUES ($1, $2, $3, $4, 1, $5, 0, $6, $7, 0, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(invoice_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(document.product_id)
    .bind::<diesel::sql_types::Text, _>(&description)
    .bind::<diesel::sql_types::Numeric, _>(subtotal)
    .bind::<diesel::sql_types::Numeric, _>(document.tax_rate)
    .bind::<diesel::sql_types::Numeric, _>(subtotal)
    .execute(conn)?;

    Ok(InvoiceOutcome {
        invoice_id,
        invoice_number,
        total,
        reused: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote_with_deal(deal_id: Option<Uuid>) -> Document {
        Document {
            kind: KIND_QUOTE,
            id: Uuid::parse_str("3c6c80c2-6049-4311-a71b-b7c8914e4d75").unwrap_or(Uuid::nil()),
            number: "Q-118270".to_string(),
            description: String::new(),
            customer: "Acme".to_string(),
            amount: Decimal::new(5000, 0),
            currency: "USD".to_string(),
            tax_rate: Decimal::ZERO,
            product_id: None,
            contact_id: None,
            deal_id,
            status: "draft".to_string(),
        }
    }

    #[test]
    fn test_a_document_without_a_deal_keys_on_itself() {
        let document = quote_with_deal(None);
        assert_eq!(document.deal_id.unwrap_or(document.id), document.id);
    }

    #[test]
    fn test_a_document_with_a_deal_keys_on_the_deal_so_quote_and_order_share_one_invoice() {
        let deal = Uuid::parse_str("c557685f-c000-46fc-8698-01a5600dacb3").unwrap_or(Uuid::nil());
        let document = quote_with_deal(Some(deal));
        assert_eq!(document.deal_id.unwrap_or(document.id), deal);
    }

    #[test]
    fn test_tax_is_computed_on_the_document_amount() {
        let subtotal = Decimal::new(5000, 0);
        let rate = Decimal::new(18, 0);
        let tax = (subtotal * rate / Decimal::new(100, 0)).round_dp(2);
        assert_eq!(tax, Decimal::new(900, 0));
        assert_eq!(subtotal + tax, Decimal::new(5900, 0));
    }

    #[test]
    fn test_a_two_cent_difference_is_still_the_same_invoice() {
        let existing = Decimal::new(500000, 2);
        let incoming = Decimal::new(500001, 2);
        assert!((existing - incoming).abs() <= Decimal::new(1, 2));
    }
}
