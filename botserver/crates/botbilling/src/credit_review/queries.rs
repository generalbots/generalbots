//! Database reads and correction detection for imported-credit review (#4389).

use axum::http::StatusCode;
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

use crate::api_models::{BillingInvoice, BillingPayment};
use crate::schema::{billing_invoices, billing_payments};

use super::model::{
    bd_from_minor, db_err, err, minor_from_bd, AllocationRow, CreditRow, DiscrepancyRow, IdRow,
    ReviewRow,
};

#[derive(diesel::QueryableByName)]
struct RegRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    name: Option<String>,
}

pub(crate) fn banking_tables_exist(conn: &mut PgConnection) -> Result<bool, (StatusCode, String)> {
    let row: RegRow = diesel::sql_query("SELECT to_regclass('public.banking_transactions')::text AS name")
        .get_result(conn)
        .map_err(|error| db_err(error, "billing credit review schema check"))?;
    Ok(row.name.is_some())
}

/// Legacy fallback link from the branch consent when an older imported credit
/// row carries no source `connection_id`. Older databases without
/// `banking_consents` return no link instead of failing.
pub(crate) fn active_connection_for_credit(
    conn: &mut PgConnection,
    branch_id: Uuid,
    bot_id: Uuid,
) -> Result<Option<Uuid>, (StatusCode, String)> {
    let table: RegRow = diesel::sql_query("SELECT to_regclass('public.banking_consents')::text AS name")
        .get_result(conn)
        .map_err(|error| db_err(error, "billing credit review consent schema check"))?;
    if table.name.is_none() {
        return Ok(None);
    }
    #[derive(diesel::QueryableByName)]
    struct ConsentConnectionRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        connection_id: Option<Uuid>,
    }
    let row: Option<ConsentConnectionRow> = diesel::sql_query(
        "SELECT connection_id FROM banking_consents \
         WHERE branch_id = $1 AND bot_id = $2 AND status = 'active' \
         ORDER BY updated_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .get_result(conn)
    .optional()
    .map_err(|error| db_err(error, "billing credit review consent lookup"))?;
    Ok(row.and_then(|value| value.connection_id))
}

/// Resolves trace links for one imported credit. The source statement entry's
/// consented connection and import run are authoritative; only legacy rows
/// without a connection fall back to the branch's latest active consent.
pub(crate) fn credit_trace_links(
    conn: &mut PgConnection,
    branch_id: Uuid,
    bot_id: Uuid,
    row: &CreditRow,
) -> Result<(Option<Uuid>, Option<String>), (StatusCode, String)> {
    let source_connection = row.connection_id.map(|value| value.to_string());
    let fallback_connection = if source_connection.is_some() {
        None
    } else {
        active_connection_for_credit(conn, branch_id, bot_id)?.map(|value| value.to_string())
    };
    let links = crate::receipt_journey::resolve_credit_trace_links(
        source_connection.as_deref(),
        row.import_run_id.as_deref(),
        fallback_connection.as_deref(),
    );
    let connection_id = links
        .consent_connection_id
        .as_deref()
        .and_then(|value| Uuid::parse_str(value.trim()).ok());
    Ok((connection_id, links.import_run_id))
}

const CREDIT_SELECT: &str = "SELECT t.id, t.kind, t.side, t.amount, t.currency, t.status, \
    t.external_reference, t.source_reference, t.counterparty, t.booked_at, t.connection_id, t.import_run_id, \
    a.bank AS account_bank, a.account_number AS account_number, \
    a.branch_id AS account_branch, a.status AS account_status \
    FROM banking_transactions t \
    LEFT JOIN banking_accounts a ON a.id = t.account_id ";

pub(crate) fn load_credit_rows(
    conn: &mut PgConnection,
    branch_id: Uuid,
    currency: &str,
) -> Result<Vec<CreditRow>, (StatusCode, String)> {
    if !banking_tables_exist(conn)? {
        return Ok(Vec::new());
    }
    let sql = format!(
        "{CREDIT_SELECT} WHERE t.branch_id = $1 \
         AND LOWER(t.currency) = LOWER($2) AND t.amount > 0 \
         AND COALESCE(LOWER(t.side), 'bank') = 'bank' \
         AND LOWER(t.status) IN ('posted', 'completed') \
         AND LOWER(t.kind) NOT IN ('debit','withdrawal','out','outgoing','transfer_out','pix_out','fee','chargeback') \
         AND (a.id IS NULL OR (a.branch_id = t.branch_id \
              AND LOWER(a.status) NOT IN ('disconnected','revoked','denied','disabled','failed'))) \
         ORDER BY t.booked_at DESC, t.id ASC LIMIT 200"
    );
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Text, _>(currency)
        .load::<CreditRow>(conn)
        .map_err(|error| db_err(error, "billing credit review load credits"))
}

pub(crate) fn load_credit_row(
    conn: &mut PgConnection,
    branch_id: Uuid,
    credit_id: Uuid,
    lock: bool,
) -> Result<Option<CreditRow>, (StatusCode, String)> {
    if !banking_tables_exist(conn)? {
        return Ok(None);
    }
    if lock {
        let found: Option<IdRow> = diesel::sql_query(
            "SELECT id FROM banking_transactions WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        )
        .bind::<diesel::sql_types::Uuid, _>(credit_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result(conn)
        .optional()
        .map_err(|error| db_err(error, "billing credit review lock credit"))?;
        if found.map(|row| row.id) != Some(credit_id) {
            return Ok(None);
        }
    }
    let sql = format!("{CREDIT_SELECT} WHERE t.id = $1 AND t.branch_id = $2");
    let row: Option<CreditRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(credit_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result(conn)
        .optional()
        .map_err(|error| db_err(error, "billing credit review load credit"))?;
    Ok(row)
}

pub(crate) fn load_invoice(
    conn: &mut PgConnection,
    branch_id: Uuid,
    invoice_id: Uuid,
    lock: bool,
) -> Result<BillingInvoice, (StatusCode, String)> {
    if lock {
        let found: Option<IdRow> = diesel::sql_query(
            "SELECT id FROM billing_invoices WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        )
        .bind::<diesel::sql_types::Uuid, _>(invoice_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result(conn)
        .optional()
        .map_err(|error| db_err(error, "billing credit review lock invoice"))?;
        if found.is_none() {
            return Err(err(StatusCode::NOT_FOUND, "Invoice not found"));
        }
    }
    billing_invoices::table
        .filter(billing_invoices::id.eq(invoice_id))
        .filter(billing_invoices::branch_id.eq(branch_id))
        .first::<BillingInvoice>(conn)
        .map_err(|_| err(StatusCode::NOT_FOUND, "Invoice not found"))
}

pub(crate) fn load_payments(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<BillingPayment>, (StatusCode, String)> {
    billing_payments::table
        .filter(billing_payments::branch_id.eq(branch_id))
        .order(billing_payments::paid_at.desc())
        .limit(500)
        .load::<BillingPayment>(conn)
        .map_err(|error| db_err(error, "billing credit review load payments"))
}

pub(crate) fn load_allocations(
    conn: &mut PgConnection,
    branch_id: Uuid,
    invoice_id: Option<Uuid>,
) -> Result<Vec<AllocationRow>, (StatusCode, String)> {
    let sql = if invoice_id.is_some() {
        "SELECT id, invoice_id, payment_id, allocation_identity, source_type, source_transaction_id, \
         amount, currency, status, actor, reason, old_amount_paid, new_amount_paid, \
         old_amount_due, new_amount_due, created_at \
         FROM billing_payment_allocations \
         WHERE branch_id = $1 AND invoice_id = $2 ORDER BY created_at DESC"
    } else {
        "SELECT id, invoice_id, payment_id, allocation_identity, source_type, source_transaction_id, \
         amount, currency, status, actor, reason, old_amount_paid, new_amount_paid, \
         old_amount_due, new_amount_due, created_at \
         FROM billing_payment_allocations \
         WHERE branch_id = $1 AND source_type = 'bank_credit' ORDER BY created_at DESC"
    };
    if let Some(invoice_id) = invoice_id {
        diesel::sql_query(sql)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .bind::<diesel::sql_types::Uuid, _>(invoice_id)
            .load::<AllocationRow>(conn)
            .map_err(|error| db_err(error, "billing credit review load allocations"))
    } else {
        diesel::sql_query(sql)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .load::<AllocationRow>(conn)
            .map_err(|error| db_err(error, "billing credit review load allocations"))
    }
}

pub(crate) fn load_allocations_for_source(
    conn: &mut PgConnection,
    branch_id: Uuid,
    source_id: &str,
) -> Result<Vec<AllocationRow>, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT id, invoice_id, payment_id, allocation_identity, source_type, source_transaction_id, \
         amount, currency, status, actor, reason, old_amount_paid, new_amount_paid, \
         old_amount_due, new_amount_due, created_at \
         FROM billing_payment_allocations \
         WHERE branch_id = $1 AND source_type = 'bank_credit' AND source_transaction_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(source_id)
    .load::<AllocationRow>(conn)
    .map_err(|error| db_err(error, "billing credit review load source allocation"))
}

pub(crate) fn load_reviews(
    conn: &mut PgConnection,
    branch_id: Uuid,
    invoice_id: Uuid,
) -> Result<Vec<ReviewRow>, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT id, invoice_id, credit_id, action, reviewer, reason, before_due, after_due, \
         allocation_id, payment_id, created_at \
         FROM billing_credit_reviews \
         WHERE branch_id = $1 AND invoice_id = $2 ORDER BY created_at ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(invoice_id)
    .load::<ReviewRow>(conn)
    .map_err(|error| db_err(error, "billing credit review load reviews"))
}

pub(crate) fn load_discrepancies(
    conn: &mut PgConnection,
    branch_id: Uuid,
    invoice_id: Uuid,
) -> Result<Vec<DiscrepancyRow>, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT id, allocation_id, credit_id, invoice_id, reason, original_amount, \
         corrected_amount, corrected_status, raised_at, resolved, resolution, resolved_by, resolved_at \
         FROM billing_credit_discrepancies \
         WHERE branch_id = $1 AND invoice_id = $2 ORDER BY raised_at ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(invoice_id)
    .load::<DiscrepancyRow>(conn)
    .map_err(|error| db_err(error, "billing credit review load discrepancies"))
}

/// Compares confirmed bank-credit allocations with the current imported source
/// row. A reversal, removal or amount change keeps the allocation and invoice
/// intact and opens one reviewable discrepancy.
pub(crate) fn detect_corrections(
    conn: &mut PgConnection,
    branch_id: Uuid,
    invoice_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    let allocations = load_allocations(conn, branch_id, Some(invoice_id))?;
    for allocation in allocations {
        if !allocation.source_type.eq_ignore_ascii_case("bank_credit") {
            continue;
        }
        let Some(source_id) = allocation
            .source_transaction_id
            .as_deref()
            .and_then(|value| Uuid::parse_str(value.trim()).ok())
        else {
            continue;
        };
        let source = load_credit_row(conn, branch_id, source_id, false)?;
        let original = minor_from_bd(&allocation.amount);
        let (reason, corrected_amount, corrected_status) = match source.as_ref() {
            None => ("source_missing".to_string(), None, None),
            Some(row) => {
                let status = row.status.trim().to_ascii_lowercase();
                let amount = minor_from_bd(&row.amount);
                if status != "posted" && status != "completed" {
                    (
                        format!("source_{}", status.replace(' ', "_")),
                        Some(amount),
                        Some(status),
                    )
                } else if amount != original {
                    ("source_amount_changed".to_string(), Some(amount), Some(status))
                } else {
                    continue;
                }
            }
        };
        let corrected_bd = corrected_amount.map(bd_from_minor);
        diesel::sql_query(
            "INSERT INTO billing_credit_discrepancies \
             (id, branch_id, allocation_id, credit_id, invoice_id, reason, original_amount, \
              corrected_amount, corrected_status, raised_at, resolved) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW(), FALSE) \
             ON CONFLICT (branch_id, allocation_id) WHERE resolved = FALSE DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Uuid, _>(allocation.id)
        .bind::<diesel::sql_types::Uuid, _>(source_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(allocation.invoice_id)
        .bind::<diesel::sql_types::Text, _>(&reason)
        .bind::<diesel::sql_types::Numeric, _>(&allocation.amount)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Numeric>, _>(corrected_bd)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(corrected_status)
        .execute(conn)
        .map_err(|error| db_err(error, "billing credit review detect correction"))?;
    }
    Ok(())
}
