//! Provider refund reconciliation (#4234).
//!
//! A refund is posted against the exact original invoice selected by the
//! verified external invoice marker. Refund history is append-only: the
//! original invoice lines, tax snapshot, currency and issuer number are never
//! rewritten, and a replayed refund id is ignored.

use super::reconciliation::InboxState;
use super::*;
use super::invoice_repository::{
    find_invoice_by_external_id, insert_provider_payment, load_branch_for_customer,
};
use super::processor_mapping::current_processor_identity;
use bigdecimal::BigDecimal;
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
    #[serde(default)]
    created: Option<i64>,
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
    // Stripe lists refunds newest-first; when timestamps are present use the
    // latest one so a second partial refund never reuses the first refund id.
    let latest_refund = match parsed.refunds.as_ref() {
        Some(list) if list.data.iter().any(|item| item.created.is_some()) => {
            list.data.iter().rev().max_by_key(|item| item.created.unwrap_or(i64::MIN))
        }
        Some(list) => list.data.first(),
        None => None,
    };
    let refund_id = match latest_refund {
        Some(item) => item.id.trim().to_string(),
        None => parsed
            .id
            .as_deref()
            .map(str::trim)
            .map(str::to_string)
            .ok_or_else(|| "refund event has no refund or charge id".to_string())?,
    };
    if refund_id.is_empty() {
        return Err("refund event has no refund or charge id".to_string());
    }
    // A charge contains a cumulative refund total and the original charge
    // amount. Neither is the amount of an individual incremental refund.
    let amount_minor = match latest_refund {
        Some(item) => item.amount,
        None if parsed.refunds.is_some() || parsed.amount_refunded.is_some()
            || refund_id.starts_with("ch_") => None,
        None => parsed.amount,
    }
    .ok_or_else(|| "refund event has no individual refund amount".to_string())?;
    if amount_minor <= 0 {
        return Err("refund amount must be positive".to_string());
    }
    let external_invoice_id = parsed
        .invoice
        .or_else(|| {
            parsed
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.get("external_invoice_id").cloned())
        })
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "refund event has no external invoice id".to_string())?;
    let customer_id = parsed
        .customer
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "refund event has no customer id".to_string())?;
    let currency = parsed
        .currency
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "refund event has no currency".to_string())?;
    Ok(RefundDetails {
        refund_id,
        external_invoice_id,
        customer_id,
        amount_minor,
        currency,
    })
}

fn refund_major(amount_minor: i64, currency: &str) -> Result<BigDecimal, String> {
    botbilling::commerce::money::from_minor_units(amount_minor, currency)
        .map_err(|_| "refund has unsupported amount or currency".to_string())
}

/// Applies one verified `charge.refunded` / `refund.created` object against
/// the original local invoice. Missing mappings produce no financial mutation.
pub(super) async fn process_refund_event(
    service: &SaasService,
    object: &serde_json::Value,
) -> Result<InboxState, String> {
    let details = match parse_refund_details(object) {
        Ok(details) => details,
        Err(reason) => {
            tracing::warn!("refund event left in review: {reason}");
            return Ok(InboxState::NeedsReview);
        }
    };
    let amount = refund_major(details.amount_minor, &details.currency)?;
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
            return Ok(InboxState::NeedsReview);
        }
    };

    let mut replayed = false;
    let outcome = match conn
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
            let reference = format!("refund:{}", details.refund_id);
            use crate::schema_ext::billing_payments as payments;
            replayed = payments::table
                .filter(payments::branch_id.eq(branch_id))
                .filter(payments::org_id.eq(invoice.org_id))
                .filter(payments::invoice_id.eq(Some(invoice.id)))
                .filter(payments::payment_reference.eq(Some(reference.clone())))
                .filter(payments::amount.eq(&amount))
                .filter(payments::currency.eq(&invoice.currency))
                .filter(payments::status.eq("refunded"))
                .count()
                .get_result::<i64>(tx)? == 1
                && invoice.currency.trim().eq_ignore_ascii_case(&details.currency);
            if replayed {
                return Ok(None);
            }
            if !invoice.currency.trim().eq_ignore_ascii_case(&details.currency)
                || invoice.amount_paid <= bd(0.0)
                || matches!(invoice.status.as_str(), "void" | "voided")
            {
                return Ok(None);
            }
            if &amount > &invoice.amount_paid {
                return Ok(None);
            }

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
        }) {
            Ok(outcome) => outcome,
            Err(diesel::result::Error::RollbackTransaction) => return Ok(InboxState::NeedsReview),
            Err(error) => return Err(format!("provider transaction: {error}")),
        };

    drop(conn);
    match outcome {
        Some((invoice, amount)) => {
            let source = uuid::Uuid::new_v5(&invoice.id, details.refund_id.as_bytes());
            crate::integration::record_invoice_event(
                service.pool(), invoice.id, invoice.id, crate::integration::CommercialEventKind::Refunded,
                source, Some(&amount),
            );
            tracing::info!(
                "refund applied: refund={}, invoice={}, amount={}, status={}",
                details.refund_id,
                invoice.id,
                bd_to_f64(&amount),
                invoice.status
            );
        }
        None if replayed => return Ok(InboxState::Applied),
        None => {
            tracing::warn!(
                "refund {} skipped (missing/stale mapping)",
                details.refund_id
            );
            return Ok(InboxState::NeedsReview);
        }
    }
    Ok(InboxState::Applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn charge_refunded_selects_the_newest_refund_in_stripe_order() {
        let object = json!({
            "id": "ch_1",
            "invoice": " in_1 ",
            "customer": " cus_1 ",
            "currency": " usd ",
            "amount_refunded": 1000,
            "refunds": {
                "data": [
                    {"id": " re_2 ", "amount": 600, "created": 200},
                    {"id": "re_1", "amount": 400, "created": 100}
                ]
            }
        });
        let details = parse_refund_details(&object).expect("parses");
        assert_eq!(details.refund_id, "re_2");
        assert_eq!(details.amount_minor, 600);
        assert_eq!(details.external_invoice_id, "in_1");
        assert_eq!(details.customer_id, "cus_1");
        assert_eq!(details.currency, "usd");
    }

    #[test]
    fn unstamped_refund_lists_prefer_the_first_entry_and_reject_bad_amounts() {
        let object = json!({
            "id": "ch_1",
            "invoice": "in_1",
            "customer": "cus_1",
            "currency": "USD",
            "refunds": {
                "data": [
                    {"id": "re_new", "amount": 250},
                    {"id": "re_old", "amount": 100}
                ]
            }
        });
        let details = parse_refund_details(&object).expect("parses");
        assert_eq!(details.refund_id, "re_new");
        assert_eq!(details.amount_minor, 250);

        let zero = json!({
            "id": "re_zero",
            "invoice": "in_1",
            "customer": "cus_1",
            "currency": "USD",
            "amount": 0
        });
        assert!(parse_refund_details(&zero).is_err());

        let blank_id = json!({
            "id": "  ",
            "invoice": "in_1",
            "customer": "cus_1",
            "currency": "USD",
            "amount": 100
        });
        assert!(parse_refund_details(&blank_id).is_err());
    }

    #[test]
    fn same_second_refunds_keep_provider_order_and_never_apply_charge_totals() -> Result<(), String> {
        let mut charge = json!({
            "id": "ch_1", "invoice": "in_1", "customer": "cus_1",
            "currency": "JPY", "amount": 5000, "amount_refunded": 450,
            "refunds": {"data": [
                {"id": "re_latest", "amount": 250, "created": 123},
                {"id": "re_first", "amount": 200, "created": 123}
            ]}
        });
        let details = parse_refund_details(&charge)?;
        assert_eq!(details.refund_id, "re_latest");
        assert_eq!(details.amount_minor, 250);
        charge["refunds"]["data"][0]["amount"] = json!(null);
        assert!(parse_refund_details(&charge).is_err());
        charge["refunds"]["data"] = json!([]);
        assert!(parse_refund_details(&charge).is_err());
        charge["refunds"] = json!(null);
        assert!(parse_refund_details(&charge).is_err());
        Ok(())
    }

    #[test]
    fn minor_units_convert_exactly_without_binary_float_drift() -> Result<(), String> {
        for (minor, currency, expected) in [
            (1, "USD", "0.01"),
            (1999, "usd", "19.99"),
            (100000001, "BRL", "1000000.01"),
            (1999, "jpy", "1999"),
            (1999, "KWD", "1.999"),
        ] {
            assert_eq!(refund_major(minor, currency)?.to_string(), expected);
        }
        assert!(refund_major(1, "invalid").is_err());
        Ok(())
    }
}
