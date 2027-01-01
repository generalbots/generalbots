//! Both verified Stripe session paths use the same settlement evidence.
use botbilling::api_models::BillingInvoice;
use botbilling::commerce::money::from_minor_units;
use botbilling::commerce::QuoteSnapshot;
use botbilling::stripe_integration::StripeCheckoutSession;

pub(crate) fn confirmed(
    session: &StripeCheckoutSession,
    total: &bigdecimal::BigDecimal,
    currency: &str,
) -> bool {
    let (Some(minor), Some(code)) = (session.amount_total, session.currency.as_deref()) else {
        return false;
    };
    session.status == "complete"
        && session.mode == "subscription"
        && !session.id.trim().is_empty()
        && session
            .subscription
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty())
        && (session.payment_status.as_deref() == Some("paid")
            || (minor == 0 && session.payment_status.as_deref() == Some("no_payment_required")))
        && minor >= 0
        && currency.trim().eq_ignore_ascii_case(code.trim())
        && from_minor_units(minor, code).is_ok_and(|amount| amount == *total)
}

pub(crate) fn matches_invoice(
    session: &StripeCheckoutSession,
    invoice: &BillingInvoice,
    quote: Option<&QuoteSnapshot>,
) -> bool {
    let paid = matches!(invoice.status.as_str(), "paid" | "partial");
    if paid {
        use crate::webhook::processor_mapping::{
            current_processor_identity, find_invoice_marker, find_subscription_marker,
        };
        let notes = invoice.notes.as_deref().unwrap_or_default();
        let (Some(payment), Some(subscription)) =
            (find_invoice_marker(notes), find_subscription_marker(notes))
        else {
            return false;
        };
        if payment.processor != current_processor_identity()
            || payment.processor != subscription.processor
            || payment.local_subscription_id != subscription.local_subscription_id
            || payment.external_invoice_id != session.id
            || session.subscription.as_deref()
                != Some(subscription.external_subscription_id.as_str())
        {
            return false;
        }
    }
    let Some(quote) = quote else {
        let amount = if paid {
            &invoice.amount_paid
        } else {
            &invoice.amount_due
        };
        return *amount == invoice.total && confirmed(session, &invoice.total, &invoice.currency);
    };
    let Ok(due) = from_minor_units(quote.due_now_minor, &quote.currency) else {
        return false;
    };
    let expected = if paid {
        &invoice.amount_paid
    } else {
        &invoice.amount_due
    };
    due == *expected
        && due <= invoice.total
        && (due == invoice.total || (quote.trial_days > 0 && quote.due_now_minor > 0))
        && confirmed(session, &due, &invoice.currency)
}

/// Claim an unchanged invoice once, whether the redirect or the webhook won.
pub(crate) fn settle(
    db: &mut diesel::PgConnection,
    invoice: &BillingInvoice,
    now: chrono::DateTime<chrono::Utc>,
) -> diesel::result::QueryResult<usize> {
    use botbilling::schema::billing_invoices as inv;
    use diesel::prelude::*;
    let partial = invoice.amount_due < invoice.total;
    diesel::update(
        inv::table
            .filter(inv::id.eq(invoice.id))
            .filter(inv::org_id.eq(invoice.org_id))
            .filter(inv::branch_id.eq(invoice.branch_id))
            .filter(inv::total.eq(&invoice.total))
            .filter(inv::currency.eq(&invoice.currency))
            .filter(inv::amount_due.eq(&invoice.amount_due))
            .filter(inv::amount_paid.eq(bigdecimal::BigDecimal::from(0)))
            .filter(inv::status.eq_any(["draft", "sent", "pending", "open", "overdue", "unpaid"])),
    )
    .set((
        inv::status.eq(if partial { "partial" } else { "paid" }),
        inv::amount_paid.eq(&invoice.amount_due),
        inv::amount_due.eq(&invoice.total - &invoice.amount_due),
        inv::paid_at.eq((!partial).then_some(now)),
        inv::updated_at.eq(now),
    ))
    .execute(db)
}

/// A paid invoice must have its recurring row and processor links before commit.
pub(crate) fn activate(
    db: &mut diesel::PgConnection,
    invoice: &BillingInvoice,
    session: &StripeCheckoutSession,
    quote: Option<&QuoteSnapshot>,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
    Ok(activate_with_partner(db, invoice, session, quote, now, None, None)?.0)
}

/// Same activation, optionally binding the created subscription to a
/// customer branch and explicit partner plan key, and returning the created
/// subscription id so the caller can pin the accepted offer revision.
pub(crate) fn activate_with_partner(
    db: &mut diesel::PgConnection,
    invoice: &BillingInvoice,
    session: &StripeCheckoutSession,
    quote: Option<&QuoteSnapshot>,
    now: chrono::DateTime<chrono::Utc>,
    subscription_branch_id: Option<uuid::Uuid>,
    plan_key_override: Option<&str>,
) -> Result<(usize, Option<uuid::Uuid>), Box<dyn std::error::Error + Send + Sync>> {
    use crate::integration::{create_billing_subscription, NewSubscription};
    use crate::webhook::processor_mapping::{
        append_marker, current_processor_identity, encode_invoice_marker,
        encode_subscription_marker, InvoiceMarker, SubscriptionMarker,
    };
    use botbilling::schema::billing_invoices as inv;
    use diesel::prelude::*;
    if !matches_invoice(session, invoice, quote) {
        return Err("unconfirmed checkout".into());
    }
    let outcome = db.transaction::<
        (usize, Option<uuid::Uuid>),
        Box<dyn std::error::Error + Send + Sync>,
        _,
    >(|db| {
        if settle(db, invoice, now)? == 0 {
            return Ok((0, None));
        }
        let (plan, amount, period, next_invoice) = if let Some(q) = quote {
            (
                q.entitlement_plan.as_str(),
                from_minor_units(q.recurring_amount_minor, &q.currency)
                    .map_err(|_| "invalid recurring amount")?,
                q.period.as_str(),
                q.next_charge_date,
            )
        } else {
            let plan = session
                .metadata
                .as_ref()
                .and_then(|m| m.get("plan"))
                .ok_or("missing plan")?;
            (plan.as_str(), invoice.total.clone(), "monthly", None)
        };
        let local_subscription_id = create_billing_subscription(NewSubscription {
            conn: db,
            branch_id: subscription_branch_id.unwrap_or(invoice.branch_id),
            customer_name: &invoice.customer_name,
            customer_email: invoice.customer_email.as_deref().unwrap_or(""),
            plan,
            plan_key_override,
            total: &amount,
            currency: &invoice.currency,
            invoice_id: invoice.id,
            period,
            next_invoice,
        })?;
        let processor = current_processor_identity();
        let subscription = encode_subscription_marker(&SubscriptionMarker {
            processor: processor.clone(),
            local_subscription_id,
            external_subscription_id: session.subscription.clone().ok_or("missing subscription")?,
        })?;
        let payment = encode_invoice_marker(&InvoiceMarker {
            processor,
            local_subscription_id,
            external_invoice_id: session.id.clone(),
            external_payment_id: None,
        })?;
        let row = inv::table.find(invoice.id);
        let notes = row.select(inv::notes).first::<Option<String>>(db)?;
        let linked = append_marker(notes.as_deref(), &subscription);
        let updated = diesel::update(row)
            .set(inv::notes.eq(Some(append_marker(Some(&linked), &payment))))
            .execute(db)?;
        if updated != 1 {
            return Err("invoice marker update failed".into());
        }
        if let Some(q) = quote {
            botbilling::plans::record_settlement_confirmed_evidence(
                db,
                q.quote_id,
                q.customer_account_branch_id,
                session.id.as_str(),
                u64::try_from(q.due_now_minor).unwrap_or(0),
                &q.currency,
                now,
                Some(invoice.id),
                Some(session.id.as_str()),
            )?;
            crate::quote_service::persist_order_paid(
                db,
                q.quote_id,
                invoice.id,
                session.id.as_str(),
            )?;
        }
        Ok((1, Some(local_subscription_id)))
    })?;
    if outcome.0 > 0 {
        if let Some(q) = quote {
            if let Ok(mut quotes) = crate::quote_service::global_quote_service().lock() {
                quotes.mark_order_paid(q.quote_id, invoice.id, session.id.as_str());
            }
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bigdecimal::BigDecimal;

    #[test]
    fn completion_alone_never_settles_an_invoice() -> Result<(), Box<dyn std::error::Error>> {
        let mut session: StripeCheckoutSession = serde_json::from_value(serde_json::json!({
            "id":"cs_1","status":"complete","mode":"subscription","subscription":"sub_1"
        }))?;
        let total = BigDecimal::from(125);
        assert!(!confirmed(&session, &total, "USD"));
        session.amount_total = Some(12500);
        session.currency = Some("usd".into());
        session.payment_status = Some("unpaid".into());
        assert!(!confirmed(&session, &total, "USD"));
        session.payment_status = Some("paid".into());
        assert!(confirmed(&session, &total, "USD"));
        assert!(!confirmed(&session, &total, "EUR"));
        session.amount_total = Some(125);
        assert!(!confirmed(&session, &total, "USD"));
        session.currency = Some("jpy".into());
        assert!(confirmed(&session, &total, "JPY"));
        session.payment_status = Some("no_payment_required".into());
        assert!(!confirmed(&session, &total, "JPY"));
        session.amount_total = Some(0);
        assert!(confirmed(&session, &BigDecimal::from(0), "JPY"));
        Ok(())
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires CLOUD_TEST_DATABASE_URL pointing to migrated PostgreSQL"]
fn checkout_settlement_claims_once_and_preserves_refunds() -> Result<(), Box<dyn std::error::Error>>
{
    use botbilling::schema::billing_invoices as inv;
    use diesel::{connection::SimpleConnection, prelude::*};
    let mut db = PgConnection::establish(&std::env::var("CLOUD_TEST_DATABASE_URL")?)?;
    db.batch_execute("SET search_path TO pg_temp;
        CREATE TEMP TABLE billing_invoices (LIKE public.billing_invoices INCLUDING ALL);
        INSERT INTO billing_invoices
        (org_id,branch_id,bot_id,invoice_number,customer_name,issue_date,due_date,total,amount_due,amount_paid,status)
        VALUES (gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),'test','Synthetic',CURRENT_DATE,CURRENT_DATE,125,125,0,'draft')")?;
    let invoice = inv::table.first::<BillingInvoice>(&mut db)?;
    let now = chrono::Utc::now();
    let session: StripeCheckoutSession = serde_json::from_value(serde_json::json!({
        "id":"cs_1","status":"complete","mode":"subscription","subscription":"sub_1",
        "metadata":{"plan":"shared"},"amount_total":12500,"currency":invoice.currency,"payment_status":"paid"
    }))?;
    // A missing recurring table forces a write error after the claim.
    assert!(activate(&mut db, &invoice, &session, None, now).is_err());
    assert_eq!(inv::table.first::<BillingInvoice>(&mut db)?.status, "draft");
    db.batch_execute(
        "CREATE TEMP TABLE billing_recurring (LIKE public.billing_recurring INCLUDING ALL)",
    )?;
    assert_eq!(
        activate(&mut db, &invoice, &session, None, now).map_err(|e| e.to_string())?,
        1
    );
    assert_eq!(
        activate(&mut db, &invoice, &session, None, now).map_err(|e| e.to_string())?,
        0
    );
    assert_eq!(settle(&mut db, &invoice, now)?, 0);
    let paid = inv::table.first::<BillingInvoice>(&mut db)?;
    assert_eq!(paid.status, "paid");
    assert!(matches_invoice(&session, &paid, None));
    let mut unrelated = session.clone();
    unrelated.id = "cs_other".to_string();
    assert!(!matches_invoice(&unrelated, &paid, None));
    assert_eq!(paid.amount_paid, invoice.total);
    assert_eq!(paid.amount_due, bigdecimal::BigDecimal::from(0));
    db.batch_execute("UPDATE billing_invoices SET status='refunded',amount_paid=0,amount_due=125")?;
    assert_eq!(settle(&mut db, &invoice, now)?, 0);
    db.batch_execute("UPDATE billing_invoices SET status='draft',total=135,amount_due=135")?;
    assert_eq!(settle(&mut db, &invoice, now)?, 0);
    Ok(())
}
