use super::*;
use crate::api::invoice_writer::{
    allocate_invoice_number, invoice_request_fingerprint, load_invoice_operation,
    lock_branch_for_write, validate_invoice_references,
};
use crate::invoice_money::{
    calculate_invoice, canonical_percent, recalculate_invoice_totals, InvoiceLineNumbers,
};

pub async fn create_invoice(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Json(req): Json<CreateInvoiceRequest>,
) -> Result<Json<BillingInvoice>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| internal_error(e, "botbilling::api::pool"))?;

    // #3081 — an invoice is created inside the caller's branch, never in the
    // process-wide default bot's branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    // The column is named org_id but its constraint is
    // `FOREIGN KEY (org_id) REFERENCES branches(id)`; writing the
    // organizations id here fails with a FK violation.
    let (_org, bot_id) = scope_for_branch(&mut conn, branch_id);
    let org_id = branch_id;
    let id = Uuid::new_v4();
    let now = Utc::now();

    let customer_name = req
        .customer_name
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if req.customer_id.is_none() && customer_name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Select an account before saving the invoice".to_string(),
        ));
    }
    if customer_name.chars().count() > 255 {
        return Err((
            StatusCode::BAD_REQUEST,
            "customer_name must be at most 255 characters".to_string(),
        ));
    }

    let currency = req
        .currency
        .as_deref()
        .unwrap_or("USD")
        .trim()
        .to_uppercase();
    if currency.is_empty() || currency.chars().count() != 3 {
        return Err((
            StatusCode::BAD_REQUEST,
            "currency must be a 3-letter code".to_string(),
        ));
    }

    let items = req.items.as_deref().unwrap_or(&[]);
    if items.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Add at least one described line item".to_string(),
        ));
    }
    for item in &items {
        let description = item.description.trim();
        if description.is_empty() {
            return Err((
                StatusCode::BAD_REQUEST,
                "Each line item needs a description".to_string(),
            ));
        }
        if description.chars().count() > 500 {
            return Err((
                StatusCode::BAD_REQUEST,
                "Line item descriptions must be at most 500 characters".to_string(),
            ));
        }
    }

    validate_invoice_references(&mut conn, branch_id, req.customer_id, items)?;

    let operation_id = req
        .operation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    if operation_id.chars().count() > 200 {
        return Err((
            StatusCode::BAD_REQUEST,
            "operation_id must be at most 200 characters".to_string(),
        ));
    }
    let actor = crate::scope::email_from_jwt(&headers)
        .or_else(|| crate::scope::email_from_session(&headers))
        .map(|email| email.chars().take(160).collect::<String>())
        .unwrap_or_else(|| "local-user".to_string());

    let line_inputs: Vec<InvoiceLineNumbers> = items
        .iter()
        .map(|item| InvoiceLineNumbers {
            quantity: &item.quantity,
            unit_price: &item.unit_price,
            discount_percent: item.discount_percent.as_ref(),
            tax_rate: item.tax_rate.as_ref(),
        })
        .collect();
    let calculated = calculate_invoice(
        &currency,
        req.tax_rate.as_ref(),
        req.discount_percent.as_ref(),
        &line_inputs,
    )
    .map_err(|message| (StatusCode::BAD_REQUEST, message))?;
    let fingerprint = invoice_request_fingerprint(&req, &calculated.currency, &calculated, items);

    let issue_date = req
        .issue_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
        .unwrap_or_else(|| now.date_naive());

    let due_date = req
        .due_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
        .unwrap_or_else(|| issue_date + chrono::Duration::days(30));

    let totals = &calculated.totals;
    let invoice = BillingInvoice {
        id,
        org_id,
        bot_id,
        branch_id,
        invoice_number: String::new(),
        customer_name,
        customer_email: req.customer_email.clone(),
        status: "draft".to_string(),
        total: totals.total.clone(),
        currency: calculated.currency.clone(),
        due_date,
        paid_at: None,
        notes: req.notes.clone(),
        created_at: now,
        updated_at: now,
        customer_id: req.customer_id,
        customer_address: req.customer_address.clone(),
        issue_date,
        subtotal: totals.subtotal.clone(),
        tax_rate: totals.tax_rate.clone(),
        tax_amount: totals.tax_amount.clone(),
        discount_percent: totals.discount_percent.clone(),
        discount_amount: totals.discount_amount.clone(),
        amount_paid: totals.amount_paid.clone(),
        amount_due: totals.amount_due.clone(),
        terms: req.terms.clone(),
        footer: None,
        sent_at: None,
        voided_at: None,
    };

    let mut prepared_items = Vec::with_capacity(items.len());
    for (idx, (item, line)) in items.iter().zip(calculated.lines.iter()).enumerate() {
        prepared_items.push(BillingInvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: id,
            product_id: item.product_id,
            description: item.description.trim().to_string(),
            quantity: line.quantity.clone(),
            unit_price: line.unit_price.clone(),
            discount_percent: line.discount_percent.clone(),
            tax_rate: line.tax_rate.clone(),
            amount: line.amount.clone(),
            sort_order: idx as i32,
            created_at: now,
        });
    }

    let mut operation_conflict = false;
    let tx_result = conn.transaction::<BillingInvoice, diesel::result::Error, _>(|conn| {
        lock_branch_for_write(conn, branch_id)?;
        if let Some(stored) = load_invoice_operation(conn, branch_id, &operation_id)? {
            if stored.request_fingerprint != fingerprint {
                operation_conflict = true;
                return Err(diesel::result::Error::RollbackTransaction);
            }
            return billing_invoices::table
                .filter(billing_invoices::id.eq(stored.invoice_id))
                .filter(billing_invoices::branch_id.eq(branch_id))
                .first::<BillingInvoice>(conn);
        }
        let mut created_invoice = invoice;
        created_invoice.invoice_number = allocate_invoice_number(conn, branch_id)?;
        diesel::insert_into(billing_invoices::table)
            .values(&created_invoice)
            .execute(conn)?;
        for inv_item in &prepared_items {
            diesel::insert_into(billing_invoice_items::table)
                .values(inv_item)
                .execute(conn)?;
        }
        diesel::sql_query(
            "INSERT INTO billing_invoice_operations \
             (branch_id, operation_id, invoice_id, request_fingerprint, actor, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Text, _>(&operation_id)
        .bind::<diesel::sql_types::Uuid, _>(created_invoice.id)
        .bind::<diesel::sql_types::Text, _>(&fingerprint)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(actor.as_str()))
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .execute(conn)?;
        Ok(created_invoice)
    });
    let created = match tx_result {
        Ok(invoice) => invoice,
        Err(_) if operation_conflict => {
            return Err((
                StatusCode::CONFLICT,
                "operation_id was already used with different invoice data".to_string(),
            ));
        }
        Err(e) => return Err(internal_error(e, "botbilling::create_invoice::insert")),
    };

    Ok(Json(created))
}

pub async fn update_invoice(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateInvoiceRequest>,
) -> Result<Json<BillingInvoice>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| internal_error(e, "botbilling::api::pool"))?;

    // #2667/#3081 — scope every by-id write to the caller's verified branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let now = Utc::now();

    // #3199 — load first so an unknown or foreign id answers 404 before any
    // write, then rewrite the row through the branch-scoped statement. The
    // request fields that used to be accepted and silently ignored
    // (`due_date`, `customer_address`, `tax_rate`, `discount_percent`,
    // `terms`) are now stored and the money columns are recomputed from them.
    let mut invoice: BillingInvoice = billing_invoices::table
        .filter(billing_invoices::id.eq(id))
        .filter(billing_invoices::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Invoice not found".to_string()))?;

    if let Some(customer_name) = req.customer_name {
        invoice.customer_name = customer_name;
    }
    if let Some(customer_email) = req.customer_email {
        invoice.customer_email = Some(customer_email);
    }
    if let Some(customer_address) = req.customer_address {
        invoice.customer_address = Some(customer_address);
    }
    if let Some(notes) = req.notes {
        invoice.notes = Some(notes);
    }
    if let Some(terms) = req.terms {
        invoice.terms = Some(terms);
    }
    if let Some(due_date) = req.due_date {
        invoice.due_date = NaiveDate::parse_from_str(&due_date, "%Y-%m-%d")
            .map_err(|_| (StatusCode::BAD_REQUEST, "due_date must be YYYY-MM-DD".to_string()))?;
    }
    if let Some(tax_rate) = req.tax_rate.as_ref() {
        let (canonical, _) = canonical_percent(Some(tax_rate), "tax_rate")
            .map_err(|message| (StatusCode::BAD_REQUEST, message))?;
        invoice.tax_rate = canonical;
    }
    if let Some(discount_percent) = req.discount_percent.as_ref() {
        let (canonical, _) = canonical_percent(Some(discount_percent), "discount_percent")
            .map_err(|message| (StatusCode::BAD_REQUEST, message))?;
        invoice.discount_percent = canonical;
    }

    // A rate change must not leave `tax_amount`/`total`/`amount_due`
    // describing the previous rates; recompute with the shared exact
    // calculation used by `create_invoice`.
    let totals = recalculate_invoice_totals(
        &invoice.currency,
        &invoice.subtotal,
        &invoice.discount_percent,
        &invoice.tax_rate,
        &invoice.amount_paid,
    )
    .map_err(|message| (StatusCode::BAD_REQUEST, message))?;
    invoice.tax_rate = totals.tax_rate;
    invoice.discount_percent = totals.discount_percent;
    invoice.discount_amount = totals.discount_amount;
    invoice.tax_amount = totals.tax_amount;
    invoice.amount_due = totals.amount_due;
    invoice.total = totals.total;
    invoice.updated_at = now;

    diesel::update(
        billing_invoices::table
            .filter(billing_invoices::id.eq(id))
            .filter(billing_invoices::branch_id.eq(branch_id)),
    )
    .set(&invoice)
    .execute(&mut conn)
    .map_err(|e| internal_error(e, "botbilling::invoices::update"))?;

    Ok(Json(invoice))
}
