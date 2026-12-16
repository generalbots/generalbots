//! Provider refund reconciliation (#4234).
//!
//! A refund is posted against the exact original invoice selected by the
//! verified external invoice marker. Refund history is append-only: the
//! original invoice lines, tax snapshot, currency and issuer number are never
//! rewritten, and a replayed refund id is ignored.

use super::*;
use super::invoice_repository::{
    find_invoice_by_external_id, insert_provider_payment, load_branch_for_customer,
};
use super::processor_mapping::current_processor_identity;
use bigdecimal::BigDecimal;
use diesel::Connection;
use diesel::OptionalExtension;
use botbilling::api_models::{bd, bd_to_f64, BillingInvoice};
use botbilling::schema::billing_invoices;
use std::collections::HashMap;

#[derive(Debug, serde::Deserialize)]
struct RefundList {
    #[serde(default)]
    data: Vec<RefundItem>,
}

#[derive(Debug, serde::Deserialize)]
struct RefundItem {
    id: String,
    #[serde(default)]
    amount: Option<i64>,
}

#[derive(Debug, serde::Deserialize)]
struct RefundEventObject {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    invoice: Option<String>,
    #[serde(default)]
    customer: Option<String>,
    #[serde(default)]
    amount: Option<i64>,
    #[serde(default)]
    amount_refunded: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    refunds: Option<RefundList>,
    #[serde(default)]
    metadata: Option<HashMap<String, String>>,
}

struct RefundDetails {
    refund_id: String,
    external_invoice_id: String,
    customer_id: String,
    amount_minor: i64,
    currency: String,
}

fn parse_refund_details(object: &serde_json::Value) -> Result<RefundDetails, String> {
    let parsed: RefundEventObject =
        serde_json::from_value(object.clone()).map_err(|e| format!("parse refund event: {e}"))?;
    let last_refund = parsed
        .refunds
        .as_ref()
        .and_then(|list| list.data.last());
    let refund_id = match last_refund {
        Some(item) => item.id.clone(),
        None => parsed
            .id
            .clone()
            .ok_or_else(|| "refund event has no refund or charge id".to_string())?,
    };
    let amount_minor = last_refund
        .and_then(|item| item.amount)
        .or(parsed.amount_refunded)
        .or(parsed.amount)
        .ok_or_else(|| "refund event has no amount".to_string())?;
    let external_invoice_id = parsed
        .invoice
        .or_else(|| {
            parsed
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.get("external_invoice_id").cloned())
        })
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "refund event has no external invoice id".to_string())?;
    let customer_id = parsed
        .customer
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "refund event has no customer id".to_string())?;
    let currency = parsed
        .currency
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "refund event has no currency".to_string())?;
    if amount_minor <= 0 {
        return Err("refund amount must be positive".to_string());
    }
    Ok(RefundDetails {
        refund_id,
        external_invoice_id,
        customer_id,
        amount_minor,
        currency,
    })
}

fn refund_major(amount_minor: i64) -> BigDecimal {
    bd(amount_minor as f64 / 100.0)
}

/// Applies one verified `charge.refunded` / `refund.created` object against
/// the original local invoice. Missing mappings produce no financial mutation.
pub(super) async fn process_refund_event(
    service: &SaasService,
    object: &serde_json::Value,
) -> Result<(), String> {
    let details = match parse_refund_details(object) {
        Ok(details) => details,
        Err(reason) => {
            tracing::warn!("refund event left in review: {reason}");
            return Ok(());
        }
    };
    let identity = current_processor_identity();
    let now = chrono::Utc::now();
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| format!("DB pool: {e}"))?;

    let branch_id = match load_branch_for_customer(&mut conn, &details.customer_id)? {
        Some(branch_id) => branch_id,
        None => {
            tracing::warn!(
                "refund {} has no verified customer mapping (needs review)",
                details.refund_id
            );
            return Ok(());
        }
    };

    let outcome = conn
        .build_transaction()
        .read_write()
        .run::<_, diesel::result::Error, _>(|tx| {
            let Some(invoice) = find_invoice_by_external_id(
                tx,
                &identity,
                branch_id,
                &details.external_invoice_id,
            )?
            else {
                return Ok(None);
            };
            if !invoice.currency.eq_ignore_ascii_case(&details.currency)
                || invoice.amount_paid <= bd(0.0)
                || matches!(invoice.status.as_str(), "void" | "voided")
            {
                return Ok(None);
            }
            let amount = refund_major(details.amount_minor);
            if &amount > &invoice.amount_paid {
                return Ok(None);
            }

            let reference = format!("refund:{}", details.refund_id);
            let inserted = insert_provider_payment(
                tx,
                &invoice,
                &reference,
                &amount,
                "refunded",
                now,
            )?;
            if !inserted {
                return Ok(None);
            }

            let new_amount_paid = invoice.amount_paid.clone() - amount.clone();
            let new_amount_due = invoice.amount_due.clone() + amount.clone();
            let new_status = if new_amount_paid <= bd(0.0) {
                "refunded"
            } else {
                "partially_refunded"
            };
            diesel::update(
                billing_invoices::table
                    .filter(billing_invoices::id.eq(invoice.id))
                    .filter(billing_invoices::branch_id.eq(branch_id))
                    .filter(billing_invoices::status.ne("void"))
                    .filter(billing_invoices::status.ne("voided")),
            )
            .set((
                billing_invoices::amount_paid.eq(new_amount_paid.clone()),
                billing_invoices::amount_due.eq(new_amount_due),
                billing_invoices::status.eq(new_status),
                billing_invoices::updated_at.eq(now),
            ))
            .execute(tx)?;

            let mut updated: BillingInvoice = billing_invoices::table
                .filter(billing_invoices::id.eq(invoice.id))
                .filter(billing_invoices::branch_id.eq(branch_id))
                .first::<BillingInvoice>(tx)
                .optional()?
                .unwrap_or(invoice);
            updated.status = new_status.to_string();
            Ok(Some((updated, amount)))
        })
        .map_err(|e| format!("refund transaction {}: {e}", details.refund_id))?;

    match outcome {
        Some((invoice, amount)) => {
            tracing::info!(
                "refund applied: refund={}, invoice={}, amount={}, status={}",
                details.refund_id,
                invoice.id,
                bd_to_f64(&amount),
                invoice.status
            );
        }
        None => {
            tracing::warn!(
                "refund {} skipped (missing/stale mapping or replay)",
                details.refund_id
            );
        }
    }
    Ok(())
}
