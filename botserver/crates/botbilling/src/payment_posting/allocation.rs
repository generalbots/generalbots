//! #4384 single atomic allocator shared by manual receipts and confirmed
//! imported-credit postings.

use axum::http::StatusCode;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use crate::api_models::{BillingInvoice, BillingPayment};
use crate::receipt_core::ReviewError;
use crate::schema::{billing_invoices, billing_payments};

use super::{
    invoice_status_allows_posting, same_currency, PostingError,
};

pub struct NewPaymentAllocation<'a> {
    pub branch_id: Uuid,
    pub invoice: &'a BillingInvoice,
    pub payment: &'a BillingPayment,
    pub allocation_id: Uuid,
    pub allocation_identity: &'a str,
    pub source_type: &'a str,
    pub source_transaction_id: Option<&'a str>,
    pub amount: &'a BigDecimal,
    pub currency: &'a str,
    pub actor: &'a str,
    pub reason: &'a str,
    pub now: DateTime<Utc>,
}

pub struct ExistingPaymentAllocation<'a> {
    pub branch_id: Uuid,
    pub invoice_id: Uuid,
    pub payment_id: Uuid,
    pub allocation_id: Uuid,
    pub allocation_identity: &'a str,
    pub source_type: &'a str,
    pub source_transaction_id: Option<&'a str>,
    pub amount: &'a BigDecimal,
    pub currency: &'a str,
    pub actor: &'a str,
    pub reason: &'a str,
    pub old_amount_paid: &'a BigDecimal,
    pub new_amount_paid: &'a BigDecimal,
    pub old_amount_due: &'a BigDecimal,
    pub new_amount_due: &'a BigDecimal,
    pub now: DateTime<Utc>,
}

pub struct CommittedAllocation {
    pub payment_id: Uuid,
    pub allocation_id: Uuid,
    pub before_paid: BigDecimal,
    pub after_paid: BigDecimal,
    pub before_due: BigDecimal,
    pub after_due: BigDecimal,
    pub after_status: String,
    pub paid_at: Option<DateTime<Utc>>,
    pub updated_invoice: BillingInvoice,
}

struct AllocationRowInput<'a> {
    allocation_id: Uuid,
    branch_id: Uuid,
    invoice_id: Option<Uuid>,
    payment_id: Uuid,
    allocation_identity: &'a str,
    source_type: &'a str,
    source_transaction_id: Option<&'a str>,
    amount: &'a BigDecimal,
    currency: &'a str,
    actor: &'a str,
    reason: &'a str,
    old_amount_paid: &'a BigDecimal,
    new_amount_paid: &'a BigDecimal,
    old_amount_due: &'a BigDecimal,
    new_amount_due: &'a BigDecimal,
    now: DateTime<Utc>,
}

fn insert_allocation_row(
    conn: &mut PgConnection,
    row: AllocationRowInput<'_>,
) -> Result<(), PostingError> {
    diesel::sql_query(
        "INSERT INTO billing_payment_allocations \
         (id, branch_id, invoice_id, payment_id, allocation_identity, source_type, \
          source_transaction_id, amount, currency, status, actor, reason, \
          old_amount_paid, new_amount_paid, old_amount_due, new_amount_due, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'posted', $10, $11, \
                 $12, $13, $14, $15, $16)",
    )
    .bind::<diesel::sql_types::Uuid, _>(row.allocation_id)
    .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(row.invoice_id)
    .bind::<diesel::sql_types::Uuid, _>(row.payment_id)
    .bind::<diesel::sql_types::Text, _>(row.allocation_identity)
    .bind::<diesel::sql_types::Text, _>(row.source_type)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(row.source_transaction_id)
    .bind::<diesel::sql_types::Numeric, _>(row.amount)
    .bind::<diesel::sql_types::Text, _>(row.currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(row.actor))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(row.reason))
    .bind::<diesel::sql_types::Numeric, _>(row.old_amount_paid)
    .bind::<diesel::sql_types::Numeric, _>(row.new_amount_paid)
    .bind::<diesel::sql_types::Numeric, _>(row.old_amount_due)
    .bind::<diesel::sql_types::Numeric, _>(row.new_amount_due)
    .bind::<diesel::sql_types::Timestamptz, _>(row.now)
    .execute(conn)?;
    Ok(())
}

pub fn validate_invoice_for_posting(
    invoice: &BillingInvoice,
    branch_id: Uuid,
    amount: &BigDecimal,
    currency: &str,
) -> Result<(), PostingError> {
    if invoice.branch_id != branch_id {
        return Err(PostingError::api(
            StatusCode::NOT_FOUND,
            "Invoice not found",
        ));
    }
    if !same_currency(&invoice.currency, currency) {
        return Err(ReviewError::CurrencyMismatch.into());
    }
    if invoice.voided_at.is_some() || !invoice_status_allows_posting(&invoice.status) {
        return Err(ReviewError::InvoiceNotOpen.into());
    }
    if amount <= &BigDecimal::from(0) {
        return Err(ReviewError::InvalidAmount.into());
    }
    if amount > &invoice.amount_due {
        return Err(ReviewError::Overpayment.into());
    }
    Ok(())
}

pub fn commit_new_payment_allocation(
    conn: &mut PgConnection,
    input: NewPaymentAllocation<'_>,
) -> Result<CommittedAllocation, PostingError> {
    let invoice = input.invoice;
    validate_invoice_for_posting(invoice, input.branch_id, input.amount, input.currency)?;
    if input.payment.branch_id != input.branch_id
        || input.payment.amount != input.amount.clone()
        || !same_currency(&input.payment.currency, input.currency)
    {
        return Err(PostingError::api(
            StatusCode::BAD_REQUEST,
            "payment does not match the allocation amount, currency or branch",
        ));
    }
    let before_paid = invoice.amount_paid.clone();
    let before_due = invoice.amount_due.clone();
    let after_paid = &before_paid + input.amount.clone();
    let after_due = &before_due - input.amount.clone();
    if after_due < BigDecimal::from(0) {
        return Err(ReviewError::Overpayment.into());
    }
    let after_status = if after_due <= BigDecimal::from(0) {
        "paid".to_string()
    } else if after_paid > BigDecimal::from(0) {
        "partial".to_string()
    } else {
        invoice.status.clone()
    };
    let paid_at = if after_status == "paid" {
        Some(input.now)
    } else {
        invoice.paid_at
    };

    diesel::insert_into(billing_payments::table)
        .values(input.payment)
        .execute(conn)?;

    let updated_rows = diesel::update(
        billing_invoices::table
            .filter(billing_invoices::id.eq(invoice.id))
            .filter(billing_invoices::branch_id.eq(input.branch_id))
            .filter(billing_invoices::updated_at.eq(invoice.updated_at)),
    )
    .set((
        billing_invoices::amount_paid.eq(after_paid.clone()),
        billing_invoices::amount_due.eq(after_due.clone()),
        billing_invoices::status.eq(after_status.clone()),
        billing_invoices::paid_at.eq(paid_at),
        billing_invoices::updated_at.eq(input.now),
    ))
    .execute(conn)?;
    if updated_rows != 1 {
        return Err(ReviewError::StaleView.into());
    }

    insert_allocation_row(
        conn,
        AllocationRowInput {
            allocation_id: input.allocation_id,
            branch_id: input.branch_id,
            invoice_id: Some(invoice.id),
            payment_id: input.payment.id,
            allocation_identity: input.allocation_identity,
            source_type: input.source_type,
            source_transaction_id: input.source_transaction_id,
            amount: input.amount,
            currency: input.currency,
            actor: input.actor,
            reason: input.reason,
            old_amount_paid: &before_paid,
            new_amount_paid: &after_paid,
            old_amount_due: &before_due,
            new_amount_due: &after_due,
            now: input.now,
        },
    )?;

    let mut updated_invoice = invoice.clone();
    updated_invoice.amount_paid = after_paid.clone();
    updated_invoice.amount_due = after_due.clone();
    updated_invoice.status = after_status.clone();
    updated_invoice.paid_at = paid_at;
    updated_invoice.updated_at = input.now;
    Ok(CommittedAllocation {
        payment_id: input.payment.id,
        allocation_id: input.allocation_id,
        before_paid,
        after_paid,
        before_due,
        after_due,
        after_status,
        paid_at,
        updated_invoice,
    })
}

pub fn link_existing_allocation(
    conn: &mut PgConnection,
    input: ExistingPaymentAllocation<'_>,
) -> Result<(), PostingError> {
    if input.amount <= &BigDecimal::from(0) {
        return Err(ReviewError::InvalidAmount.into());
    }
    insert_allocation_row(
        conn,
        AllocationRowInput {
            allocation_id: input.allocation_id,
            branch_id: input.branch_id,
            invoice_id: Some(input.invoice_id),
            payment_id: input.payment_id,
            allocation_identity: input.allocation_identity,
            source_type: input.source_type,
            source_transaction_id: input.source_transaction_id,
            amount: input.amount,
            currency: input.currency,
            actor: input.actor,
            reason: input.reason,
            old_amount_paid: input.old_amount_paid,
            new_amount_paid: input.new_amount_paid,
            old_amount_due: input.old_amount_due,
            new_amount_due: input.new_amount_due,
            now: input.now,
        },
    )?;
    Ok(())
}
