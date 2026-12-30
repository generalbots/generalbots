use super::reconciliation::InboxState;
use super::*;
use super::invoice_repository::{
    find_invoice_by_external_id, insert_provider_payment, insert_renewal_invoice,
    resolve_recurring_for_event, update_recurring_after_invoice,
};
use super::processor_mapping::current_processor_identity;
use botbilling::api_models::{bd, bd_to_f64};
use botbilling::schema::{billing_invoices, billing_recurring};
#[path = "settlement_scope.rs"]
mod settlement_scope;
use settlement_scope::{bound_to_subscription, closed_to_settlement, lock_subscription};
use botbilling::commerce::money::{from_minor_units, normalize_currency};
use bigdecimal::BigDecimal;

fn matches_settlement(
    paid: &BigDecimal,
    currency: &str,
    total: &BigDecimal,
    invoice_currency: &str,
) -> bool {
    paid == total && normalize_currency(currency) == normalize_currency(invoice_currency)
}

/// Processes `invoice.paid` — recurring charge paid successfully. The
/// subscription is resolved only through the verified customer mapping and
/// external subscription marker, never through a shared buyer email.
pub(super) async fn process_invoice_paid(
    service: &SaasService,
    stripe_invoice: &botbilling::stripe_integration::StripeInvoice,
) -> Result<InboxState, String> {
    if !matches!(stripe_invoice.status, botbilling::stripe_integration::StripeInvoiceStatus::Paid)
        || stripe_invoice.id.trim().is_empty()
        || stripe_invoice.amount_paid < 0
    {
        return Ok(InboxState::NeedsReview);
    }
    let paid = from_minor_units(stripe_invoice.amount_paid, &stripe_invoice.currency)
        .map_err(|_| "invoice.paid has unsupported amount or currency".to_string())?;
    let now = chrono::Utc::now();
    let identity = current_processor_identity();
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| format!("DB pool: {e}"))?;

    let recurring = match resolve_recurring_for_event(
        &mut conn,
        &identity,
        &stripe_invoice.customer,
        stripe_invoice.subscription.as_deref(),
    )? {
        Some(recurring) => recurring,
        None => {
            tracing::warn!(
                "invoice.paid {} has no verified subscription mapping (needs review)",
                stripe_invoice.id
            );
            return Ok(InboxState::NeedsReview);
        }
    };

    let outcome = match conn
        .build_transaction()
        .read_write()
        .run::<_, diesel::result::Error, _>(|tx| {
            let recurring = lock_subscription(tx, &recurring)?;
            let existing = find_invoice_by_external_id(
                tx,
                &identity,
                recurring.branch_id,
                &stripe_invoice.id,
            )?;
            if let Some(invoice) = existing.as_ref() {
                if !bound_to_subscription(invoice, &recurring)
                    || !matches_settlement(&paid, &stripe_invoice.currency, &invoice.total, &invoice.currency)
                {
                    tracing::warn!("invoice.paid requires scope or amount review: {}", stripe_invoice.id);
                    return Err(diesel::result::Error::RollbackTransaction);
                }
            }
            let already_paid = existing
                .as_ref()
                .map(|invoice| invoice.status == "paid")
                .unwrap_or(false);

            let invoice = match existing {
                Some(mut invoice) => {
                    if closed_to_settlement(&invoice.status) {
                        return Ok((invoice, false));
                    }
                    if !already_paid {
                        let amount_paid = paid.clone();
                        let transitioned = diesel::update(
                            billing_invoices::table
                                .filter(billing_invoices::id.eq(invoice.id))
                                .filter(billing_invoices::branch_id.eq(recurring.branch_id))
                                .filter(billing_invoices::status.ne("paid"))
                                .filter(billing_invoices::status.ne("void"))
                                .filter(billing_invoices::status.ne("refunded")),
                        )
                        .set((
                            billing_invoices::status.eq("paid"),
                            billing_invoices::amount_paid.eq(amount_paid.clone()),
                            billing_invoices::amount_due.eq(bd(0.0)),
                            billing_invoices::paid_at.eq(Some(now)),
                            billing_invoices::updated_at.eq(now),
                        ))
                        .execute(tx)?;
                        if transitioned == 0 {
                            return Ok((invoice, false));
                        }
                        invoice.amount_paid = amount_paid;
                        invoice.amount_due = bd(0.0);
                        invoice.status = "paid".to_string();
                        invoice.paid_at = Some(now);
                        invoice.updated_at = now;
                    }
                    invoice
                }
                None => insert_renewal_invoice(
                    tx,
                    &identity,
                    &recurring,
                    &stripe_invoice.id,
                    None,
                    "paid",
                    &paid,
                    now,
                )?,
            };

            // Renewal lines, discounts and taxes determine the final amount.
            // Roll back the new invoice as well if the signed settlement differs.
            if !matches_settlement(&paid, &stripe_invoice.currency, &invoice.total, &invoice.currency) {
                tracing::warn!("invoice.paid requires amount review: {}", stripe_invoice.id);
                return Err(diesel::result::Error::RollbackTransaction);
            }
            let payment_reference = stripe_invoice.id.clone();
            let inserted_payment = insert_provider_payment(
                tx,
                &invoice,
                &payment_reference,
                &invoice.total,
                "completed",
                now,
            )?;
            let count_invoice = recurring.last_invoice_id != Some(invoice.id);
            update_recurring_after_invoice(tx, &recurring, invoice.id, now, count_invoice)?;
            Ok((invoice, inserted_payment || !already_paid))
        }) {
            Ok(outcome) => outcome,
            Err(diesel::result::Error::RollbackTransaction) => return Ok(InboxState::NeedsReview),
            Err(error) => return Err(format!("provider transaction: {error}")),
        };

    let (invoice, newly_applied) = outcome;
    if !newly_applied {
        tracing::info!(
            "invoice.paid replay ignored: stripe={}, local_invoice={}",
            stripe_invoice.id,
            invoice.id
        );
        return Ok(InboxState::Applied);
    }

    let total = bd_to_f64(&invoice.total);
    drop(conn);
    if let Some(previous) = recurring.last_invoice_id {
        integration::record_invoice_event(
            service.pool(), invoice.id, previous, integration::CommercialEventKind::RenewalCharged,
            invoice.id, None,
        );
    }
    if let Err(e) = integration::create_gl_entry_for_invoice(
        service.pool(),
        invoice.id,
        total,
        &invoice.customer_name,
    ) {
        tracing::warn!("GL entry for renewal failed: {e}");
    }

    let mut vars = notifier::EmailVars::new(
        &invoice.customer_name,
        invoice.customer_email.as_deref().unwrap_or(""),
        recurring
            .description
            .as_deref()
            .unwrap_or("Standard subscription"),
        total,
        &invoice.currency,
    );
    vars.invoice_id = invoice.id.to_string();
    notifier::notify_recurring_charge(&vars);

    tracing::info!(
        "invoice.paid: stripe={}, local_invoice={}, subscription={}, amount={total}",
        stripe_invoice.id,
        invoice.id,
        recurring.id
    );
    Ok(InboxState::Applied)
}

/// Processes `invoice.payment_failed`. Only the mapped subscription and its
/// exact invoice become overdue/past due; a stale failure never regresses an
/// invoice that is already settled or refunded.
pub(super) async fn process_invoice_payment_failed(
    service: &SaasService,
    stripe_invoice: &botbilling::stripe_integration::StripeInvoice,
) -> Result<InboxState, String> {
    let now = chrono::Utc::now();
    let identity = current_processor_identity();
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| format!("DB pool: {e}"))?;

    let recurring = match resolve_recurring_for_event(
        &mut conn,
        &identity,
        &stripe_invoice.customer,
        stripe_invoice.subscription.as_deref(),
    )? {
        Some(recurring) => recurring,
        None => {
            tracing::warn!(
                "invoice.payment_failed {} has no verified subscription mapping (needs review)",
                stripe_invoice.id
            );
            return Ok(InboxState::NeedsReview);
        }
    };

    let outcome = match conn
        .build_transaction()
        .read_write()
        .run::<_, diesel::result::Error, _>(|tx| {
            let recurring = lock_subscription(tx, &recurring)?;
            let existing = find_invoice_by_external_id(
                tx,
                &identity,
                recurring.branch_id,
                &stripe_invoice.id,
            )?;
            let invoice = match existing {
                Some(invoice) => invoice,
                None => insert_renewal_invoice(
                    tx,
                    &identity,
                    &recurring,
                    &stripe_invoice.id,
                    None,
                    "overdue",
                    &bd(0.0),
                    now,
                )?,
            };

            if !bound_to_subscription(&invoice, &recurring) {
                return Err(diesel::result::Error::RollbackTransaction);
            }
            if invoice.status == "paid" || closed_to_settlement(&invoice.status) {
                return Ok(None);
            }

            let marked_overdue = diesel::update(
                billing_invoices::table
                    .filter(billing_invoices::id.eq(invoice.id))
                    .filter(billing_invoices::branch_id.eq(recurring.branch_id))
                    .filter(billing_invoices::status.ne("paid"))
                    .filter(billing_invoices::status.ne("void"))
                    .filter(billing_invoices::status.ne("refunded")),
            )
            .set((
                billing_invoices::status.eq("overdue"),
                billing_invoices::updated_at.eq(now),
            ))
            .execute(tx)?;
            if marked_overdue == 0 {
                return Ok(None);
            }

            let failed_reference = format!("failed:{}", stripe_invoice.id);
            let inserted_attempt = insert_provider_payment(
                tx,
                &invoice,
                &failed_reference,
                &invoice.total,
                "failed",
                now,
            )?;
            if !inserted_attempt {
                return Ok(None);
            }

            diesel::update(
                billing_recurring::table
                    .filter(billing_recurring::id.eq(recurring.id))
                    .filter(billing_recurring::branch_id.eq(recurring.branch_id)),
            )
            .set((
                billing_recurring::status.eq("past_due"),
                billing_recurring::updated_at.eq(now),
            ))
            .execute(tx)?;

            if recurring.last_invoice_id != Some(invoice.id) {
                update_recurring_after_invoice(tx, &recurring, invoice.id, now, true)?;
                diesel::update(
                    billing_recurring::table
                        .filter(billing_recurring::id.eq(recurring.id))
                        .filter(billing_recurring::branch_id.eq(recurring.branch_id)),
                )
                .set(billing_recurring::status.eq("past_due"))
                .execute(tx)?;
            }
            Ok(Some(invoice))
        }) {
            Ok(outcome) => outcome,
            Err(diesel::result::Error::RollbackTransaction) => return Ok(InboxState::NeedsReview),
            Err(error) => return Err(format!("provider transaction: {error}")),
        };

    let Some(invoice) = outcome else {
        tracing::info!(
            "invoice.payment_failed replay/stale ignored: stripe={}, subscription={}",
            stripe_invoice.id,
            recurring.id
        );
        return Ok(InboxState::Applied);
    };

    let amount = bd_to_f64(&invoice.total);
    drop(conn);
    if let Some(previous) = recurring.last_invoice_id {
        integration::record_invoice_event(
            service.pool(), invoice.id, previous, integration::CommercialEventKind::PaymentFailed,
            invoice.id, None,
        );
    }
    let mut vars = notifier::EmailVars::new(
        &recurring.customer_name,
        recurring.customer_email.as_deref().unwrap_or(""),
        recurring
            .description
            .as_deref()
            .unwrap_or("Standard subscription"),
        amount,
        &invoice.currency,
    );
    vars.invoice_id = invoice.id.to_string();
    notifier::notify_payment_failed(&vars);

    tracing::warn!(
        "invoice.payment_failed: stripe={}, local_invoice={}, subscription={}",
        stripe_invoice.id,
        invoice.id,
        recurring.id
    );
    Ok(InboxState::Applied)
}

/// Processes subscription lifecycle events. Updates exactly the mapped
/// subscription row, including reactivation, and never all rows for a branch
/// or every row sharing an email.
pub(super) async fn process_subscription_lifecycle(
    service: &SaasService,
    stripe_subscription_id: &str,
    stripe_customer_id: &str,
    metadata: &std::collections::HashMap<String, String>,
    status: &str,
) -> Result<InboxState, String> {
    let now = chrono::Utc::now();
    let metadata_keys = metadata.len();
    let identity = current_processor_identity();
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| format!("DB pool: {e}"))?;

    let recurring = match resolve_recurring_for_event(
        &mut conn,
        &identity,
        stripe_customer_id,
        Some(stripe_subscription_id),
    )? {
        Some(recurring) => recurring,
        None => {
            tracing::warn!(
                "subscription lifecycle {stripe_subscription_id} has no verified mapping (needs review)"
            );
            return Ok(InboxState::NeedsReview);
        }
    };

    let mapped_status = match status {
        "active" | "trialing" => "active",
        "past_due" => "past_due",
        "paused" => "paused",
        "cancelled" | "canceled" => "cancelled",
        "incomplete" => "incomplete",
        _ => status,
    };

    diesel::update(
        billing_recurring::table
            .filter(billing_recurring::id.eq(recurring.id))
            .filter(billing_recurring::branch_id.eq(recurring.branch_id)),
    )
    .set((
        billing_recurring::status.eq(mapped_status),
        billing_recurring::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| format!("subscription lifecycle update: {e}"))?;

    drop(conn);
    if mapped_status == "cancelled" {
        if let Some(invoice) = recurring.last_invoice_id {
            integration::record_invoice_event(
                service.pool(), invoice, invoice, integration::CommercialEventKind::SubscriptionEnded,
                recurring.id, None,
            );
        }
        let vars = notifier::EmailVars::new(
            &recurring.customer_name,
            recurring.customer_email.as_deref().unwrap_or(""),
            recurring
                .description
                .as_deref()
                .unwrap_or("Standard subscription"),
            0.0,
            &recurring.currency,
        );
        notifier::notify_subscription_cancelled(&vars);
    }

    tracing::info!(
        "subscription.lifecycle: stripe_sub={stripe_subscription_id}, customer={stripe_customer_id}, local_sub={}, status={mapped_status}, metadata_keys={metadata_keys}",
        recurring.id
    );
    Ok(InboxState::Applied)
}

#[cfg(test)]
#[path = "settlement_tests.rs"]
mod settlement_tests;
