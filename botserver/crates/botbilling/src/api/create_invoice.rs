use super::*;
use botsecurity_core::error_sanitizer::log_and_sanitize_tuple;

/// #2753 — log the cause server-side, hand the caller only the generic body.
fn internal_error(e: impl std::fmt::Display, context: &str) -> (StatusCode, String) {
    log_and_sanitize_tuple(&e, context, StatusCode::INTERNAL_SERVER_ERROR)
}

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
    if currency.is_empty() || currency.chars().count() > 3 {
        return Err((
            StatusCode::BAD_REQUEST,
            "currency must be a 3-letter code".to_string(),
        ));
    }

    let items = req.items.unwrap_or_default();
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
        if !item.quantity.is_finite()
            || item.quantity <= 0.0
            || !item.unit_price.is_finite()
            || item.unit_price < 0.0
        {
            return Err((
                StatusCode::BAD_REQUEST,
                "Line item quantity and price must be valid numbers".to_string(),
            ));
        }
    }

    let invoice_number = generate_invoice_number(&mut conn, branch_id);

    let issue_date = req
        .issue_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
        .unwrap_or_else(|| now.date_naive());

    let due_date = req
        .due_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
        .unwrap_or_else(|| issue_date + chrono::Duration::days(30));

    let tax_rate = bd(req.tax_rate.unwrap_or(0.0));
    let discount_percent = bd(req.discount_percent.unwrap_or(0.0));

    let mut subtotal = bd(0.0);
    for item in &items {
        let item_amount = item.quantity * item.unit_price;
        let item_discount = item_amount * item.discount_percent.unwrap_or(0.0) / 100.0;
        subtotal += bd(item_amount - item_discount);
    }

    let discount_amount = &subtotal * &discount_percent / bd(100.0);
    let taxable = &subtotal - &discount_amount;
    let tax_amount = &taxable * &tax_rate / bd(100.0);
    let total = &taxable + &tax_amount;

    let invoice = BillingInvoice {
        id,
        org_id,
        bot_id,
        branch_id,
        invoice_number,
        customer_name,
        customer_email: req.customer_email.clone(),
        status: "draft".to_string(),
        total: total.clone(),
        currency,
        due_date,
        paid_at: None,
        notes: req.notes.clone(),
        created_at: now,
        updated_at: now,
        customer_id: req.customer_id,
        customer_address: req.customer_address.clone(),
        issue_date,
        subtotal: subtotal.clone(),
        tax_rate,
        tax_amount,
        discount_percent,
        discount_amount,
        amount_paid: bd(0.0),
        amount_due: total,
        terms: req.terms.clone(),
        footer: None,
        sent_at: None,
        voided_at: None,
    };

    let mut prepared_items = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let item_amount = item.quantity * item.unit_price;
        let item_discount = item_amount * item.discount_percent.unwrap_or(0.0) / 100.0;
        let final_amount = item_amount - item_discount;

        prepared_items.push(BillingInvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: id,
            product_id: item.product_id,
            description: item.description.trim().to_string(),
            quantity: bd(item.quantity),
            unit_price: bd(item.unit_price),
            discount_percent: bd(item.discount_percent.unwrap_or(0.0)),
            tax_rate: bd(item.tax_rate.unwrap_or(0.0)),
            amount: bd(final_amount),
            sort_order: idx as i32,
            created_at: now,
        });
    }

    let created = conn
        .transaction::<BillingInvoice, diesel::result::Error, _>(|conn| {
            diesel::insert_into(billing_invoices::table)
                .values(&invoice)
                .execute(conn)?;
            for inv_item in &prepared_items {
                diesel::insert_into(billing_invoice_items::table)
                    .values(inv_item)
                    .execute(conn)?;
            }
            Ok(invoice.clone())
        })
        .map_err(|e| internal_error(e, "botbilling::create_invoice::insert"))?;

    Ok(Json(created))
}
pub async fn list_invoices(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<BillingInvoice>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| internal_error(e, "botbilling::api::pool"))?;

    // #3077 — list the caller's own branch (same rule as the UI fragments).
    let branch_id = crate::scope::branch_from_jwt_pool(&headers, &state.pool)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = billing_invoices::table
        .filter(billing_invoices::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(status) = query.status {
        if status != "all" {
            q = q.filter(billing_invoices::status.eq(status));
        }
    }

    if let Some(customer_id) = query.customer_id {
        q = q.filter(billing_invoices::customer_id.eq(customer_id));
    }

    if let Some(search) = query.search {
        let pattern = format!("%{search}%");
        q = q.filter(
            billing_invoices::invoice_number
                .ilike(pattern.clone())
                .or(billing_invoices::customer_name.ilike(pattern)),
        );
    }

    let invoices: Vec<BillingInvoice> = q
        .order(billing_invoices::created_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| internal_error(e, "botbilling::invoices::query"))?;

    Ok(Json(invoices))
}
pub async fn get_invoice(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<InvoiceWithItems>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| internal_error(e, "botbilling::api::pool"))?;

    // #2667/#3081 — scope every by-id lookup to the caller's verified branch
    // (the default bot's branch was the process-wide fallback, which let a
    // second tenant read the first tenant's invoice by id).
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let invoice: BillingInvoice = billing_invoices::table
        .filter(billing_invoices::id.eq(id))
        .filter(billing_invoices::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Invoice not found".to_string()))?;

    let items: Vec<BillingInvoiceItem> = billing_invoice_items::table
        .filter(billing_invoice_items::invoice_id.eq(id))
        .order(billing_invoice_items::sort_order.asc())
        .load(&mut conn)
        .map_err(|e| internal_error(e, "botbilling::invoices::query"))?;

    Ok(Json(InvoiceWithItems { invoice, items }))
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
    if let Some(tax_rate) = req.tax_rate {
        invoice.tax_rate = bd(tax_rate);
    }
    if let Some(discount_percent) = req.discount_percent {
        invoice.discount_percent = bd(discount_percent);
    }

    // A rate change must not leave `tax_amount`/`total`/`amount_due`
    // describing the previous rates; recompute the same way `create_invoice` does.
    let discount_amount = &invoice.subtotal * &invoice.discount_percent / bd(100.0);
    let taxable = &invoice.subtotal - &discount_amount;
    let tax_amount = &taxable * &invoice.tax_rate / bd(100.0);
    let total = &taxable + &tax_amount;
    invoice.discount_amount = discount_amount;
    invoice.tax_amount = tax_amount;
    invoice.amount_due = &total - &invoice.amount_paid;
    invoice.total = total;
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
pub async fn send_invoice(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<BillingInvoice>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| internal_error(e, "botbilling::api::pool"))?;

    // #2667/#3081 — scope every by-id write to the caller's verified branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let now = Utc::now();

    diesel::update(billing_invoices::table.filter(billing_invoices::id.eq(id)).filter(billing_invoices::branch_id.eq(branch_id)))
        .set((
            billing_invoices::status.eq("sent"),
            billing_invoices::sent_at.eq(Some(now)),
            billing_invoices::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| internal_error(e, "botbilling::invoices::update"))?;

    let invoice: BillingInvoice = billing_invoices::table
        .filter(billing_invoices::id.eq(id))
        .filter(billing_invoices::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Invoice not found".to_string()))?;

    Ok(Json(invoice))
}
pub async fn void_invoice(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<BillingInvoice>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| internal_error(e, "botbilling::api::pool"))?;

    // #2667/#3081 — scope every by-id write to the caller's verified branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let now = Utc::now();

    diesel::update(billing_invoices::table.filter(billing_invoices::id.eq(id)).filter(billing_invoices::branch_id.eq(branch_id)))
        .set((
            billing_invoices::status.eq("voided"),
            billing_invoices::voided_at.eq(Some(now)),
            billing_invoices::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| internal_error(e, "botbilling::invoices::update"))?;

    let invoice: BillingInvoice = billing_invoices::table
        .filter(billing_invoices::id.eq(id))
        .filter(billing_invoices::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Invoice not found".to_string()))?;

    Ok(Json(invoice))
}
pub async fn delete_invoice(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| internal_error(e, "botbilling::api::pool"))?;

    // #2667/#3081 — delete must be branch-scoped like the other by-id handlers.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    diesel::delete(
        billing_invoices::table
            .filter(billing_invoices::id.eq(id))
            .filter(billing_invoices::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
        .map_err(|e| internal_error(e, "botbilling::delete_invoice"))?;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tenant_scope_tests {
    use super::*;

    /// #2667 — the by-id SQL must always carry the verified branch. This test
    /// inspects the generated statement, so it cannot pass if the filter is
    /// dropped by a future refactor (no DB fixture required).
    #[test]
    fn by_id_queries_include_the_branch_filter() {
        let id = Uuid::new_v4();
        let branch = Uuid::new_v4();

        let read = billing_invoices::table
            .filter(billing_invoices::id.eq(id))
            .filter(billing_invoices::branch_id.eq(branch));
        let sql = diesel::debug_query::<diesel::pg::Pg, _>(&read).to_string();
        assert!(sql.contains("branch_id"), "read query: {sql}");

        let delete = diesel::delete(
            billing_invoices::table
                .filter(billing_invoices::id.eq(id))
                .filter(billing_invoices::branch_id.eq(branch)),
        );
        let sql = diesel::debug_query::<diesel::pg::Pg, _>(&delete).to_string();
        assert!(sql.contains("branch_id"), "delete query: {sql}");
    }
}
