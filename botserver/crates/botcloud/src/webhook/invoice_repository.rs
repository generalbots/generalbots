use super::*;
use super::processor_mapping::{
    append_marker, encode_invoice_marker, encode_subscription_marker, find_invoice_marker,
    find_subscription_marker, InvoiceMarker,
};
use super::reconciliation::ProcessorIdentity;
use bigdecimal::BigDecimal;
use diesel::OptionalExtension;
use std::collections::HashSet;
use botbilling::api_models::{
    bd, generate_invoice_number, generate_payment_number, BillingInvoice, BillingInvoiceItem,
    BillingPayment, BillingRecurring,
};
use botbilling::schema::{billing_invoice_items, billing_invoices, billing_recurring};

#[derive(diesel::QueryableByName)]
struct InvoiceNotesRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    notes: Option<String>,
}

/// Resolves a Stripe customer id to the one local seller branch that owns it.
/// More than one owner is ambiguous and never silently picks the first row.
pub(super) fn load_branch_for_customer(
    conn: &mut diesel::PgConnection,
    stripe_customer_id: &str,
) -> Result<Option<Uuid>, String> {
    use crate::schema_ext::billing_customers::dsl::{
        billing_customers, branch_id as bc_branch, stripe_customer_id as bc_stripe,
    };
    let mut branches: Vec<Uuid> = billing_customers
        .filter(bc_stripe.eq(stripe_customer_id))
        .select(bc_branch)
        .load(conn)
        .map_err(|e| format!("billing_customers lookup: {e}"))?;
    branches.sort();
    branches.dedup();
    match branches.len() {
        0 => Ok(None),
        1 => Ok(Some(branches[0])),
        _ => {
            tracing::warn!(
                "ambiguous customer mapping for {stripe_customer_id}: {} branches (needs review)",
                branches.len()
            );
            Ok(None)
        }
    }
}

/// Finds the local subscription named by a verified external subscription
/// marker. Email and plan labels are deliberately never consulted.
pub(super) fn resolve_recurring_for_event(
    conn: &mut diesel::PgConnection,
    identity: &ProcessorIdentity,
    stripe_customer_id: &str,
    stripe_subscription_id: Option<&str>,
) -> Result<Option<BillingRecurring>, String> {
    let Some(branch_id) = load_branch_for_customer(conn, stripe_customer_id)? else {
        return Ok(None);
    };

    if let Some(external_sub) = stripe_subscription_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let external_sub = external_sub.trim();
        let rows: Vec<InvoiceNotesRow> = diesel::sql_query(
            "SELECT id, notes FROM billing_invoices \
             WHERE branch_id = $1 AND notes LIKE $2 \
             ORDER BY created_at DESC LIMIT 500",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Text, _>("%[gb-subscription]%")
        .load(conn)
        .map_err(|e| format!("invoice marker lookup: {e}"))?;

        let mut ids: HashSet<Uuid> = HashSet::new();
        for row in rows {
            let Some(notes) = row.notes.as_deref() else {
                continue;
            };
            let Some(marker) = find_subscription_marker(notes) else {
                continue;
            };
            if marker.processor == *identity
                && marker.external_subscription_id.trim() == external_sub
            {
                ids.insert(marker.local_subscription_id);
            }
        }
        if ids.len() > 1 {
            tracing::warn!(
                "ambiguous subscription mapping for {external_sub}: {} local subscriptions (needs review)",
                ids.len()
            );
            return Ok(None);
        }
        let Some(local_id) = ids.into_iter().next() else {
            return Ok(None);
        };
        return billing_recurring::table
            .filter(billing_recurring::id.eq(local_id))
            .filter(billing_recurring::branch_id.eq(branch_id))
            .first::<BillingRecurring>(conn)
            .optional()
            .map_err(|e| format!("subscription lookup: {e}"));
    }

    // Without an external subscription id the customer may still own several
    // subscriptions. Only a single unambiguous local subscription is allowed.
    let rows: Vec<BillingRecurring> = billing_recurring::table
        .filter(billing_recurring::branch_id.eq(branch_id))
        .load::<BillingRecurring>(conn)
        .map_err(|e| format!("branch subscriptions lookup: {e}"))?;
    let candidates: Vec<BillingRecurring> = rows
        .into_iter()
        .filter(|row| {
            matches!(
                row.status.to_ascii_lowercase().as_str(),
                "active" | "trialing" | "past_due"
            )
        })
        .collect();
    if candidates.len() == 1 {
        Ok(candidates.into_iter().next())
    } else {
        Ok(None)
    }
}

/// Finds the exact local invoice already bound to one external invoice id.
pub(super) fn find_invoice_by_external_id(
    conn: &mut diesel::PgConnection,
    identity: &ProcessorIdentity,
    branch_id: Uuid,
    external_invoice_id: &str,
) -> diesel::result::QueryResult<Option<BillingInvoice>> {
    let external_invoice_id = external_invoice_id.trim();
    if external_invoice_id.is_empty() {
        return Ok(None);
    }
    // Filter on the encoded identifier before loading candidates. The
    // processor and exact binding are checked on the parsed marker below.
    let encoded = serde_json::to_string(external_invoice_id)
        .map_err(|e| diesel::result::Error::SerializationError(Box::new(e)))?;
    let rows: Vec<InvoiceNotesRow> = diesel::sql_query(
        "SELECT id, notes FROM billing_invoices \
         WHERE branch_id = $1 AND notes LIKE $2 \
         AND strpos(notes, $3) > 0",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>("%[gb-invoice]%")
    .bind::<diesel::sql_types::Text, _>(encoded)
    .load(conn)?;

    let mut matching = rows.into_iter().filter(|row| {
        row.notes.as_deref().and_then(find_invoice_marker).is_some_and(|marker| {
            marker.processor == *identity && marker.external_invoice_id.trim() == external_invoice_id
        })
    });
    let Some(row) = matching.next() else { return Ok(None) };
    if matching.next().is_some() {
        return Err(diesel::result::Error::RollbackTransaction);
    }
    // A changed binding is a conflict, never permission to issue another invoice.
    billing_invoices::table
        .filter(billing_invoices::id.eq(row.id))
        .filter(billing_invoices::branch_id.eq(branch_id))
        .filter(billing_invoices::notes.eq(row.notes))
        .for_update()
        .first::<BillingInvoice>(conn)
        .map(Some)
}

/// Inserts a provider payment/refund row once per external reference.
pub(super) fn insert_provider_payment(
    conn: &mut diesel::PgConnection,
    invoice: &BillingInvoice,
    reference: &str,
    amount: &BigDecimal,
    status: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> diesel::result::QueryResult<bool> {
    use crate::schema_ext::billing_payments::dsl::{
        billing_payments as payments, branch_id as bp_branch, payment_reference as bp_ref,
    };
    let count: i64 = payments
        .filter(bp_branch.eq(invoice.branch_id))
        .filter(bp_ref.eq(Some(reference.to_string())))
        .count()
        .get_result(conn)?;
    if count > 0 {
        return Ok(false);
    }
    let (_org, bot_id) = botbilling::scope_for_branch(conn, invoice.branch_id);
    let payment = BillingPayment {
        id: Uuid::new_v4(),
        org_id: invoice.org_id,
        bot_id,
        invoice_id: Some(invoice.id),
        payment_number: generate_payment_number(conn, invoice.branch_id),
        amount: amount.clone(),
        currency: invoice.currency.clone(),
        payment_method: "stripe".to_string(),
        payment_reference: Some(reference.to_string()),
        status: status.to_string(),
        payer_name: Some(invoice.customer_name.clone()),
        payer_email: invoice.customer_email.clone(),
        notes: Some(format!("Stripe reference {reference}")),
        paid_at: now,
        refunded_at: if status == "refunded" { Some(now) } else { None },
        refund_amount: if status == "refunded" {
            Some(amount.clone())
        } else {
            None
        },
        created_at: now,
        branch_id: invoice.branch_id,
    };
    diesel::insert_into(payments).values(&payment).execute(conn)?;
    Ok(true)
}

/// Creates the renewal/period invoice for one external invoice id, preserving
/// the previous invoice's lines, currency, issuer number and tax snapshot.
pub(super) fn insert_renewal_invoice(
    tx: &mut diesel::PgConnection,
    identity: &ProcessorIdentity,
    recurring: &BillingRecurring,
    external_invoice_id: &str,
    external_payment_id: Option<&str>,
    status: &str,
    amount_paid: &BigDecimal,
    now: chrono::DateTime<chrono::Utc>,
) -> diesel::result::QueryResult<BillingInvoice> {
    let prev = match recurring.last_invoice_id {
        Some(prev_id) => billing_invoices::table
            .filter(billing_invoices::id.eq(prev_id))
            .filter(billing_invoices::branch_id.eq(recurring.branch_id))
            .first::<BillingInvoice>(tx)
            .optional()?,
        None => None,
    };
    let prev_items: Vec<BillingInvoiceItem> = match &prev {
        Some(invoice) => billing_invoice_items::table
            .filter(billing_invoice_items::invoice_id.eq(invoice.id))
            .order(billing_invoice_items::sort_order.asc())
            .load::<BillingInvoiceItem>(tx)?,
        None => Vec::new(),
    };

    let new_invoice_id = Uuid::new_v4();
    let invoice_number = generate_invoice_number(tx, recurring.branch_id);
    let (org_id, bot_id) = botbilling::scope_for_branch(tx, recurring.branch_id);
    let tax_rate = prev
        .as_ref()
        .map(|invoice| invoice.tax_rate.clone())
        .unwrap_or_else(|| bd(0.0));
    let discount_percent = prev
        .as_ref()
        .map(|invoice| invoice.discount_percent.clone())
        .unwrap_or_else(|| bd(0.0));
    let currency = prev
        .as_ref()
        .map(|invoice| invoice.currency.clone())
        .unwrap_or_else(|| recurring.currency.clone());
    let customer_name = prev
        .as_ref()
        .map(|invoice| invoice.customer_name.clone())
        .unwrap_or_else(|| recurring.customer_name.clone());
    let customer_email = prev
        .as_ref()
        .and_then(|invoice| invoice.customer_email.clone())
        .or_else(|| recurring.customer_email.clone());
    let customer_address = prev
        .as_ref()
        .and_then(|invoice| invoice.customer_address.clone());

    let items: Vec<BillingInvoiceItem> = if prev_items.is_empty() {
        let amount = recurring.amount.clone();
        vec![BillingInvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: new_invoice_id,
            product_id: None,
            description: recurring
                .description
                .clone()
                .unwrap_or_else(|| "Standard subscription".to_string()),
            quantity: bd(1.0),
            unit_price: amount.clone(),
            discount_percent: discount_percent.clone(),
            tax_rate: tax_rate.clone(),
            amount,
            sort_order: 0,
            created_at: now,
        }]
    } else {
        prev_items
            .into_iter()
            .enumerate()
            .map(|(idx, item)| BillingInvoiceItem {
                id: Uuid::new_v4(),
                invoice_id: new_invoice_id,
                product_id: item.product_id,
                description: item.description,
                quantity: item.quantity,
                unit_price: item.unit_price,
                discount_percent: item.discount_percent,
                tax_rate: item.tax_rate,
                amount: item.amount,
                sort_order: idx as i32,
                created_at: now,
            })
            .collect()
    };

    let subtotal = items
        .iter()
        .fold(bd(0.0), |acc, item| acc + item.amount.clone());
    let discount_amount = &subtotal * &discount_percent / bd(100.0);
    let taxable = &subtotal - &discount_amount;
    let tax_amount = &taxable * &tax_rate / bd(100.0);
    let total = &taxable + &tax_amount;
    let amount_paid_value = if status == "paid" {
        amount_paid.clone()
    } else {
        bd(0.0)
    };
    let amount_due = &total - &amount_paid_value;

    let mut notes = String::new();
    if let Some(previous_notes) = prev.as_ref().and_then(|invoice| invoice.notes.as_deref()) {
        if let Some(sub_marker) = find_subscription_marker(previous_notes) {
            if let Ok(encoded) = encode_subscription_marker(&sub_marker) {
                notes = append_marker(Some(&notes), &encoded);
            }
        }
    }
    let invoice_marker = InvoiceMarker {
        processor: identity.clone(),
        local_subscription_id: recurring.id,
        external_invoice_id: external_invoice_id.to_string(),
        external_payment_id: external_payment_id.map(str::to_string),
    };
    if let Ok(encoded) = encode_invoice_marker(&invoice_marker) {
        notes = append_marker(Some(&notes), &encoded);
    }

    let due_days = if recurring.frequency == "yearly" { 365 } else { 30 };
    let invoice = BillingInvoice {
        id: new_invoice_id,
        org_id,
        bot_id,
        invoice_number,
        customer_id: recurring.customer_id,
        customer_name,
        customer_email,
        customer_address,
        status: status.to_string(),
        issue_date: now.date_naive(),
        due_date: now.date_naive() + chrono::Duration::days(due_days),
        subtotal,
        tax_rate,
        tax_amount,
        discount_percent,
        discount_amount,
        total,
        amount_paid: amount_paid_value,
        amount_due,
        currency,
        notes: Some(notes),
        terms: prev.as_ref().and_then(|invoice| invoice.terms.clone()),
        footer: prev.as_ref().and_then(|invoice| invoice.footer.clone()),
        paid_at: if status == "paid" { Some(now) } else { None },
        sent_at: None,
        voided_at: None,
        created_at: now,
        updated_at: now,
        branch_id: recurring.branch_id,
    };
    diesel::insert_into(billing_invoices::table)
        .values(&invoice)
        .execute(tx)?;
    for item in &items {
        diesel::insert_into(billing_invoice_items::table)
            .values(item)
            .execute(tx)?;
    }
    Ok(invoice)
}

pub(super) fn update_recurring_after_invoice(
    tx: &mut diesel::PgConnection,
    recurring: &BillingRecurring,
    invoice_id: Uuid,
    now: chrono::DateTime<chrono::Utc>,
    count_invoice: bool,
) -> diesel::result::QueryResult<()> {
    if !count_invoice {
        return Ok(());
    }
    let due_days = if recurring.frequency == "yearly" { 365 } else { 30 };
    let next_invoice_date = now.date_naive() + chrono::Duration::days(due_days);
    let invoices_generated = recurring.invoices_generated + 1;
    diesel::update(
        billing_recurring::table
            .filter(billing_recurring::id.eq(recurring.id))
            .filter(billing_recurring::branch_id.eq(recurring.branch_id)),
    )
    .set((
        billing_recurring::last_invoice_date.eq(Some(now.date_naive())),
        billing_recurring::last_invoice_id.eq(Some(invoice_id)),
        billing_recurring::next_invoice_date.eq(next_invoice_date),
        billing_recurring::invoices_generated.eq(invoices_generated),
        billing_recurring::updated_at.eq(now),
    ))
    .execute(tx)?;
    Ok(())
}
