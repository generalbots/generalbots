use super::internal_error;
use crate::api_models::{CreateInvoiceRequest, InvoiceItemRequest};
use crate::invoice_money::{fingerprint_parts, CalculatedInvoice};
use axum::http::StatusCode;
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
pub(crate) struct StoredInvoiceOperation {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(crate) invoice_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(crate) request_fingerprint: String,
}

#[derive(diesel::QueryableByName)]
struct ReferenceExistsRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    present: bool,
}

#[derive(diesel::QueryableByName)]
struct InvoiceNumberRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    invoice_number: String,
}

#[derive(diesel::QueryableByName)]
struct LockRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

pub(crate) fn lock_branch_for_write(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> diesel::result::QueryResult<()> {
    let locked = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count \
         FROM (SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))) AS branch_lock",
    )
    .bind::<diesel::sql_types::Text, _>(branch_id.to_string())
    .get_result::<LockRow>(conn)?;
    if locked.count == 0 {
        return Err(diesel::result::Error::RollbackTransaction);
    }
    Ok(())
}

pub(crate) fn allocate_invoice_number(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> diesel::result::QueryResult<String> {
    let rows: Vec<InvoiceNumberRow> = diesel::sql_query(
        "SELECT invoice_number FROM billing_invoices \
         WHERE branch_id = $1 ORDER BY invoice_number FOR UPDATE",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load(conn)?;
    let mut max_sequence: i64 = 0;
    let mut used = std::collections::HashSet::new();
    for row in rows {
        if let Some(sequence) = row
            .invoice_number
            .strip_prefix("INV-")
            .and_then(|suffix| suffix.parse::<i64>().ok())
        {
            if sequence > max_sequence {
                max_sequence = sequence;
            }
        }
        used.insert(row.invoice_number);
    }
    let mut next = max_sequence
        .checked_add(1)
        .ok_or(diesel::result::Error::RollbackTransaction)?;
    loop {
        let candidate = format!("INV-{next:06}");
        if !used.contains(&candidate) {
            return Ok(candidate);
        }
        next = next
            .checked_add(1)
            .ok_or(diesel::result::Error::RollbackTransaction)?;
    }
}

pub(crate) fn load_invoice_operation(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    operation_id: &str,
) -> diesel::result::QueryResult<Option<StoredInvoiceOperation>> {
    diesel::sql_query(
        "SELECT invoice_id, request_fingerprint FROM billing_invoice_operations \
         WHERE branch_id = $1 AND operation_id = $2 FOR UPDATE",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(operation_id)
    .get_result::<StoredInvoiceOperation>(conn)
    .optional()
}

pub(crate) fn validate_invoice_references(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    customer_id: Option<Uuid>,
    items: &[InvoiceItemRequest],
) -> Result<(), (StatusCode, String)> {
    if let Some(account_id) = customer_id {
        let row: ReferenceExistsRow = diesel::sql_query(
            "SELECT EXISTS(SELECT 1 FROM xrm_accounts \
             WHERE id = $1 AND branch_id = $2) AS present",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result(conn)
        .map_err(|e| internal_error(e, "botbilling::create_invoice::account_lookup"))?;
        if !row.present {
            return Err((
                StatusCode::BAD_REQUEST,
                "Selected account was not found in this workspace".to_string(),
            ));
        }
    }
    for item in items {
        if let Some(product_id) = item.product_id {
            let row: ReferenceExistsRow = diesel::sql_query(
                "SELECT EXISTS(SELECT 1 FROM products \
                 WHERE id = $1 AND branch_id = $2 AND is_active = true) AS present",
            )
            .bind::<diesel::sql_types::Uuid, _>(product_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .get_result(conn)
            .map_err(|e| internal_error(e, "botbilling::create_invoice::product_lookup"))?;
            if !row.present {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "Selected product was not found in this workspace".to_string(),
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn invoice_request_fingerprint(
    req: &CreateInvoiceRequest,
    currency: &str,
    calculated: &CalculatedInvoice,
    items: &[InvoiceItemRequest],
) -> String {
    let mut parts = vec![
        "invoice-create-v1".to_string(),
        req.customer_id.map(|id| id.to_string()).unwrap_or_default(),
        req.customer_name
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
        req.customer_email
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
        req.customer_address
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
        req.issue_date
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
        req.due_date
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
        currency.to_string(),
        req.notes.as_deref().unwrap_or("").to_string(),
        req.terms.as_deref().unwrap_or("").to_string(),
        calculated.totals.tax_rate.to_string(),
        calculated.totals.discount_percent.to_string(),
        items.len().to_string(),
    ];
    for (index, (item, line)) in items.iter().zip(calculated.lines.iter()).enumerate() {
        parts.push(index.to_string());
        parts.push(item.description.trim().to_string());
        parts.push(
            item.product_id
                .map(|id| id.to_string())
                .unwrap_or_default(),
        );
        parts.push(line.quantity.normalized().to_string());
        parts.push(line.unit_price.normalized().to_string());
        parts.push(line.discount_percent.normalized().to_string());
        parts.push(line.tax_rate.normalized().to_string());
    }
    fingerprint_parts(&parts)
}
