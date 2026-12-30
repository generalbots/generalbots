//! Both verified Stripe session paths use the same settlement evidence.
use botbilling::api_models::BillingInvoice;
use botbilling::commerce::money::from_minor_units;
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

/// Claim an unchanged invoice once, whether the redirect or the webhook won.
pub(crate) fn settle(
    db: &mut diesel::PgConnection,
    invoice: &BillingInvoice,
    now: chrono::DateTime<chrono::Utc>,
) -> diesel::result::QueryResult<usize> {
    use botbilling::schema::billing_invoices as inv;
    use diesel::prelude::*;
    diesel::update(
        inv::table
            .filter(inv::id.eq(invoice.id))
            .filter(inv::org_id.eq(invoice.org_id))
            .filter(inv::branch_id.eq(invoice.branch_id))
            .filter(inv::total.eq(&invoice.total))
            .filter(inv::currency.eq(&invoice.currency))
            .filter(inv::amount_due.eq(&invoice.total))
            .filter(inv::amount_paid.eq(bigdecimal::BigDecimal::from(0)))
            .filter(inv::status.eq_any(["draft", "sent", "pending", "open", "overdue", "unpaid"])),
    )
    .set((
        inv::status.eq("paid"),
        inv::amount_paid.eq(inv::total),
        inv::amount_due.eq(bigdecimal::BigDecimal::from(0)),
        inv::paid_at.eq(Some(now)),
        inv::updated_at.eq(now),
    ))
    .execute(db)
}

/// A paid invoice must have its recurring row and processor links before commit.
pub(crate) fn activate(
    db: &mut diesel::PgConnection,
    invoice: &BillingInvoice,
    session: &StripeCheckoutSession,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
    use crate::integration::{create_billing_subscription, NewSubscription};
    use crate::webhook::processor_mapping::{
        append_marker, current_processor_identity, encode_invoice_marker,
        encode_subscription_marker, InvoiceMarker, SubscriptionMarker,
    };
    use botbilling::schema::billing_invoices as inv;
    use diesel::prelude::*;
    if !confirmed(session, &invoice.total, &invoice.currency) {
        return Err("unconfirmed checkout".into());
    }
    db.transaction(|db| {
        if settle(db, invoice, now)? == 0 {
            return Ok(0);
        }
        let plan = session.metadata.as_ref().and_then(|m| m.get("plan")).ok_or("missing plan")?;
        let local_subscription_id = create_billing_subscription(NewSubscription {
            conn: db,
            branch_id: invoice.branch_id,
            customer_name: &invoice.customer_name,
            customer_email: invoice.customer_email.as_deref().unwrap_or(""),
            plan,
            total: &invoice.total,
            currency: &invoice.currency,
            invoice_id: invoice.id,
            period: "monthly",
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
        Ok(1)
    })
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
    assert!(activate(&mut db, &invoice, &session, now).is_err());
    assert_eq!(inv::table.first::<BillingInvoice>(&mut db)?.status, "draft");
    db.batch_execute("CREATE TEMP TABLE billing_recurring (LIKE public.billing_recurring INCLUDING ALL)")?;
    assert_eq!(activate(&mut db, &invoice, &session, now).map_err(|e|e.to_string())?, 1);
    assert_eq!(activate(&mut db, &invoice, &session, now).map_err(|e|e.to_string())?, 0);
    assert_eq!(settle(&mut db, &invoice, now)?, 0);
    let paid = inv::table.first::<BillingInvoice>(&mut db)?;
    assert_eq!(paid.status, "paid");
    assert_eq!(paid.amount_paid, invoice.total);
    assert_eq!(paid.amount_due, bigdecimal::BigDecimal::from(0));
    db.batch_execute("UPDATE billing_invoices SET status='refunded',amount_paid=0,amount_due=125")?;
    assert_eq!(settle(&mut db, &invoice, now)?, 0);
    db.batch_execute("UPDATE billing_invoices SET status='draft',total=135,amount_due=135")?;
    assert_eq!(settle(&mut db, &invoice, now)?, 0);
    Ok(())
}
