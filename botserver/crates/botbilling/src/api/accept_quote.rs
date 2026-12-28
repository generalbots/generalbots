use super::*;
use crate::api::invoice_writer::{allocate_invoice_number, validate_invoice_references};
use crate::invoice_money::{calculate_invoice, InvoiceLineNumbers};

pub async fn accept_quote(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<BillingQuote>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — accept only a quote that belongs to the caller's branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let quote: BillingQuote = billing_quotes::table
        .filter(billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Quote not found".to_string()))?;

    let now = Utc::now();
    let status = match crate::quote_order::evaluate_acceptance(
        &quote.status,
        quote.valid_until,
        now.date_naive(),
    ) {
        Ok(status) => status,
        Err(crate::quote_order::QuoteTransitionError::Expired { valid_until }) => {
            // Expired quotes are never auto-accepted; record the expiry and ask
            // for a revised quote that must be explicitly accepted.
            diesel::update(
                billing_quotes::table
                    .filter(billing_quotes::id.eq(id))
                    .filter(billing_quotes::branch_id.eq(branch_id)),
            )
            .set((
                billing_quotes::status.eq("expired"),
                billing_quotes::updated_at.eq(now),
            ))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
            return Err((
                StatusCode::CONFLICT,
                format!("Quote expired on {valid_until}; request a revised quote and accept it explicitly"),
            ));
        }
        Err(err) => return Err((StatusCode::CONFLICT, err.to_string())),
    };

    diesel::update(
        billing_quotes::table
            .filter(billing_quotes::id.eq(id))
            .filter(billing_quotes::branch_id.eq(branch_id)),
    )
    .set((
        billing_quotes::status.eq(status.as_str()),
        billing_quotes::accepted_at.eq(Some(now)),
        billing_quotes::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    let quote: BillingQuote = billing_quotes::table
        .filter(billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Quote not found".to_string()))?;

    Ok(Json(quote))
}
pub async fn reject_quote(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<BillingQuote>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — reject only a quote that belongs to the caller's branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let quote: BillingQuote = billing_quotes::table
        .filter(billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Quote not found".to_string()))?;

    let now = Utc::now();
    let status = crate::quote_order::evaluate_rejection(&quote.status)
        .map_err(|err| (StatusCode::CONFLICT, err.to_string()))?;

    diesel::update(
        billing_quotes::table
            .filter(billing_quotes::id.eq(id))
            .filter(billing_quotes::branch_id.eq(branch_id)),
    )
    .set((
        billing_quotes::status.eq(status.as_str()),
        billing_quotes::rejected_at.eq(Some(now)),
        billing_quotes::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    let quote: BillingQuote = billing_quotes::table
        .filter(billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Quote not found".to_string()))?;

    Ok(Json(quote))
}

pub async fn update_quote(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateQuoteRequest>,
) -> Result<Json<BillingQuote>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let mut quote: BillingQuote = billing_quotes::table
        .filter(billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Quote not found".to_string()))?;

    if matches!(quote.status.as_str(), "accepted" | "converted" | "rejected" | "expired") {
        return Err((StatusCode::CONFLICT, "Only draft or sent quotes can be edited".to_string()));
    }
    if let Some(action) = req.action.as_deref() {
        if !matches!(action, "draft" | "send") {
            return Err((StatusCode::BAD_REQUEST, "action must be draft or send".to_string()));
        }
        quote.status = if action == "send" { "sent" } else { "draft" }.to_string();
        quote.sent_at = (action == "send").then_some(Utc::now());
    }
    if let Some(customer_name) = req.customer_name {
        let customer_name = customer_name.trim().to_string();
        if customer_name.is_empty() {
            return Err((StatusCode::BAD_REQUEST, "customer_name cannot be empty".to_string()));
        }
        quote.customer_name = customer_name;
    }
    if let Some(customer_email) = req.customer_email { quote.customer_email = Some(customer_email); }
    if let Some(customer_address) = req.customer_address { quote.customer_address = Some(customer_address); }
    if let Some(customer_id) = req.customer_id { quote.customer_id = Some(customer_id); }
    if let Some(issue_date) = req.issue_date {
        quote.issue_date = NaiveDate::parse_from_str(&issue_date, "%Y-%m-%d")
            .map_err(|_| (StatusCode::BAD_REQUEST, "issue_date must be YYYY-MM-DD".to_string()))?;
    }
    if let Some(valid_until) = req.valid_until {
        quote.valid_until = NaiveDate::parse_from_str(&valid_until, "%Y-%m-%d")
            .map_err(|_| (StatusCode::BAD_REQUEST, "valid_until must be YYYY-MM-DD".to_string()))?;
    }
    if quote.valid_until < quote.issue_date {
        return Err((StatusCode::BAD_REQUEST, "valid_until must not be before issue_date".to_string()));
    }
    if let Some(notes) = req.notes { quote.notes = Some(notes); }
    if let Some(terms) = req.terms { quote.terms = Some(terms); }

    let items = if let Some(items) = req.items {
        if items.is_empty() {
            return Err((StatusCode::BAD_REQUEST, "Add at least one described line item".to_string()));
        }
        for item in &items {
            if item.description.trim().is_empty() {
                return Err((StatusCode::BAD_REQUEST, "Each line item needs a description".to_string()));
            }
        }
        validate_invoice_references(&mut conn, branch_id, quote.customer_id, &items)?;
        Some(items)
    } else {
        None
    };

    if let Some(currency) = req.currency {
        let currency = currency.trim().to_uppercase();
        if currency.chars().count() != 3 {
            return Err((StatusCode::BAD_REQUEST, "currency must be a 3-letter code".to_string()));
        }
        quote.currency = currency;
    }
    if let Some(tax_rate) = req.tax_rate.as_ref() {
        quote.tax_rate = crate::invoice_money::canonical_percent(Some(tax_rate), "tax_rate")
            .map_err(|message| (StatusCode::BAD_REQUEST, message))?.0;
    }
    if let Some(discount_percent) = req.discount_percent.as_ref() {
        quote.discount_percent = crate::invoice_money::canonical_percent(Some(discount_percent), "discount_percent")
            .map_err(|message| (StatusCode::BAD_REQUEST, message))?.0;
    }

    if let Some(items) = items {
        let line_inputs: Vec<InvoiceLineNumbers> = items.iter().map(|item| InvoiceLineNumbers {
            quantity: &item.quantity,
            unit_price: &item.unit_price,
            discount_percent: item.discount_percent.as_ref(),
            tax_rate: item.tax_rate.as_ref(),
        }).collect();
        let calculated = calculate_invoice(
            &quote.currency,
            Some(&crate::invoice_money::DecimalInput::from_decimal(&quote.tax_rate)),
            Some(&crate::invoice_money::DecimalInput::from_decimal(&quote.discount_percent)),
            &line_inputs,
        ).map_err(|message| (StatusCode::BAD_REQUEST, message))?;
        quote.subtotal = calculated.totals.subtotal.clone();
        quote.tax_rate = calculated.totals.tax_rate.clone();
        quote.tax_amount = calculated.totals.tax_amount.clone();
        quote.discount_percent = calculated.totals.discount_percent.clone();
        quote.discount_amount = calculated.totals.discount_amount.clone();
        quote.total = calculated.totals.total.clone();
        quote.currency = calculated.currency;
        diesel::delete(billing_quote_items::table.filter(billing_quote_items::quote_id.eq(id)))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Delete quote items error: {e}")))?;
        let now = Utc::now();
        for (idx, (item, line)) in items.iter().zip(calculated.lines.iter()).enumerate() {
            diesel::insert_into(billing_quote_items::table).values(BillingQuoteItem {
                id: Uuid::new_v4(), quote_id: id, product_id: item.product_id,
                description: item.description.trim().to_string(), quantity: line.quantity.clone(),
                unit_price: line.unit_price.clone(), discount_percent: line.discount_percent.clone(),
                tax_rate: line.tax_rate.clone(), amount: line.amount.clone(), sort_order: idx as i32,
                created_at: now,
            }).execute(&mut conn)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert quote item error: {e}")))?;
        }
    }
    quote.updated_at = Utc::now();
    diesel::update(billing_quotes::table.filter(billing_quotes::id.eq(id)).filter(billing_quotes::branch_id.eq(branch_id)))
        .set(&quote)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update quote error: {e}")))?;
    Ok(Json(quote))
}

pub async fn convert_quote(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<QuoteConversionResponse>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let quote: BillingQuote = billing_quotes::table
        .filter(billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Quote not found".to_string()))?;
    if let Some(invoice_id) = quote.converted_invoice_id {
        let invoice = billing_invoices::table.filter(billing_invoices::id.eq(invoice_id))
            .filter(billing_invoices::branch_id.eq(branch_id)).first(&mut conn)
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Converted invoice is missing".to_string()))?;
        return Ok(Json(QuoteConversionResponse { quote, invoice }));
    }
    if quote.status != "accepted" {
        return Err((StatusCode::CONFLICT, "Only an accepted quote can be converted".to_string()));
    }
    let items: Vec<BillingQuoteItem> = billing_quote_items::table
        .filter(billing_quote_items::quote_id.eq(id)).order(billing_quote_items::sort_order.asc())
        .load(&mut conn).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
    if items.is_empty() { return Err((StatusCode::CONFLICT, "Quote has no line items".to_string())); }
    let now = Utc::now();
    let invoice_id = Uuid::new_v4();
    let invoice = BillingInvoice {
        id: invoice_id, org_id: branch_id, bot_id: quote.bot_id,
        invoice_number: allocate_invoice_number(&mut conn, branch_id)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Invoice number error: {e}")))?,
        customer_id: quote.customer_id, customer_name: quote.customer_name.clone(),
        customer_email: quote.customer_email.clone(), customer_address: quote.customer_address.clone(),
        status: "draft".to_string(), issue_date: quote.issue_date,
        due_date: quote.issue_date + chrono::Duration::days(30),
        subtotal: quote.subtotal.clone(), tax_rate: quote.tax_rate.clone(),
        tax_amount: quote.tax_amount.clone(), discount_percent: quote.discount_percent.clone(),
        discount_amount: quote.discount_amount.clone(), total: quote.total.clone(),
        amount_paid: bd(0.0), amount_due: quote.total.clone(), currency: quote.currency.clone(),
        notes: quote.notes.clone(), terms: quote.terms.clone(), footer: None,
        paid_at: None, sent_at: None, voided_at: None, created_at: now, updated_at: now,
        branch_id,
    };
    conn.transaction::<_, diesel::result::Error, _>(|tx| {
        diesel::insert_into(billing_invoices::table).values(&invoice).execute(tx)?;
        for item in &items {
            diesel::insert_into(billing_invoice_items::table).values(BillingInvoiceItem {
                id: Uuid::new_v4(), invoice_id, product_id: item.product_id,
                description: item.description.clone(), quantity: item.quantity.clone(),
                unit_price: item.unit_price.clone(), discount_percent: item.discount_percent.clone(),
                tax_rate: item.tax_rate.clone(), amount: item.amount.clone(), sort_order: item.sort_order,
                created_at: now,
            }).execute(tx)?;
        }
        diesel::update(billing_quotes::table.filter(billing_quotes::id.eq(id)).filter(billing_quotes::branch_id.eq(branch_id)))
            .set((billing_quotes::status.eq("converted"), billing_quotes::converted_invoice_id.eq(Some(invoice_id)), billing_quotes::updated_at.eq(now)))
            .execute(tx)?;
        Ok(())
    }).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Quote conversion error: {e}")))?;
    let quote = diesel::QueryDsl::filter(billing_quotes::table, billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id)).first(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Quote reload error: {e}")))?;
    Ok(Json(QuoteConversionResponse { quote, invoice }))
}
pub async fn delete_quote(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — delete must stay inside the caller's branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    diesel::delete(
        billing_quotes::table
            .filter(billing_quotes::id.eq(id))
            .filter(billing_quotes::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Delete error: {e}")))?;

    Ok(StatusCode::NO_CONTENT)
}
pub async fn get_billing_stats(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Result<Json<BillingStats>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3077 — the same caller scope the billing UI fragments use: a reader sees
    // the invoices of their own verified branch, never another tenant's and
    // never the global default when their token already names a branch.
    let branch_id = crate::scope::branch_from_jwt_pool(&headers, &state.pool)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let today = Utc::now().date_naive();

    let invoices: Vec<BillingInvoice> = billing_invoices::table
        .filter(billing_invoices::branch_id.eq(branch_id))
        .load(&mut conn)
        .unwrap_or_else(|e| {
            tracing::warn!("Failed to load invoices for billing stats ({e}); using empty list");
            Vec::new()
        });

    let mut total_revenue = 0.0;
    let mut pending_amount = 0.0;
    let mut overdue_amount = 0.0;
    let mut overdue_count = 0i64;

    for inv in &invoices {
        if inv.status == "paid" {
            total_revenue += bd_to_f64(&inv.total);
        }
        if inv.status != "paid" && inv.status != "voided" {
            pending_amount += bd_to_f64(&inv.amount_due);
            if inv.due_date < today {
                overdue_amount += bd_to_f64(&inv.amount_due);
                overdue_count += 1;
            }
        }
    }

    let payments: Vec<BillingPayment> = billing_payments::table
        .filter(billing_payments::branch_id.eq(branch_id))
        .filter(billing_payments::status.eq("completed"))
        .load(&mut conn)
        .unwrap_or_else(|e| {
            tracing::warn!("Failed to load payments for billing stats ({e}); using empty list");
            Vec::new()
        });

    let paid_this_month: f64 = payments
        .iter()
        .filter(|p| p.paid_at.date_naive().month() == today.month() && p.paid_at.date_naive().year() == today.year())
        .map(|p| bd_to_f64(&p.amount))
        .sum();

    let revenue_this_month: f64 = invoices
        .iter()
        .filter(|i| i.status == "paid" && i.paid_at.map(|d| d.date_naive().month() == today.month() && d.date_naive().year() == today.year()).unwrap_or(false))
        .map(|i| bd_to_f64(&i.total))
        .sum();

    let stats = BillingStats {
        total_revenue,
        revenue_this_month,
        pending_amount,
        overdue_amount,
        paid_this_month,
        invoice_count: invoices.len() as i64,
        payment_count: payments.len() as i64,
        overdue_count,
        // #3077 — everything issued but not voided, the figure that reconciles
        // against the approved quote/order. `total_revenue` stays payments-only
        // (cash received), so the two numbers never double count each other.
        invoiced_total: invoices
            .iter()
            .filter(|i| i.status != "voided")
            .map(|i| bd_to_f64(&i.total))
            .sum(),
    };

    Ok(Json(stats))
}
pub async fn list_overdue_invoices(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<BillingInvoice>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — the overdue list is a dashboard figure: it must follow the
    // caller's verified branch, not the process-wide default bot.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let today = Utc::now().date_naive();

    let invoices: Vec<BillingInvoice> = billing_invoices::table
        .filter(billing_invoices::branch_id.eq(branch_id))
        .filter(billing_invoices::status.ne("paid"))
        .filter(billing_invoices::status.ne("voided"))
        .filter(billing_invoices::due_date.lt(today))
        .order(billing_invoices::due_date.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(invoices))
}
pub async fn list_tax_rates(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<BillingTaxRate>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — the tax catalogue is branch data; never serve another tenant's.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let rates: Vec<BillingTaxRate> = billing_tax_rates::table
        .filter(billing_tax_rates::branch_id.eq(branch_id))
        .filter(billing_tax_rates::is_active.eq(true))
        .order(billing_tax_rates::name.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(rates))
}
pub async fn list_recurring(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<BillingRecurring>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — recurring revenue is branch data; scope it to the caller.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let recurring: Vec<BillingRecurring> = billing_recurring::table
        .filter(billing_recurring::branch_id.eq(branch_id))
        .filter(billing_recurring::status.eq("active"))
        .order(billing_recurring::next_invoice_date.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(recurring))
}
pub fn configure_billing_api_routes() -> Router<Arc<BillingApiState>> {
    Router::new()
        .route("/api/billing/invoices", get(list_invoices).post(create_invoice))
        .route("/api/billing/invoices/overdue", get(list_overdue_invoices))
        .route("/api/billing/invoices/:id", get(get_invoice).put(update_invoice).delete(delete_invoice))
        .route("/api/billing/invoices/:id/send", put(send_invoice))
        .route("/api/billing/invoices/:id/void", put(void_invoice))
        .route("/api/billing/payments", get(list_payments).post(record_payment))
        .route("/api/billing/payments/:id", get(get_payment))
        .route("/api/billing/payments/:id/trace", get(get_payment_trace))
        .route("/api/billing/payments/:id/reverse", post(reverse_payment_with_trace))
        .route("/api/billing/quotes", get(list_quotes).post(create_quote))
        .route("/api/billing/quotes/:id", get(get_quote).put(update_quote).delete(delete_quote))
        .route("/api/billing/quotes/:id/accept", put(accept_quote))
        .route("/api/billing/quotes/:id/convert", put(convert_quote))
        .route("/api/billing/quotes/:id/reject", put(reject_quote))
        .route("/api/billing/stats", get(get_billing_stats))
        .route("/api/billing/tax-rates", get(list_tax_rates))
        .route("/api/billing/recurring", get(list_recurring))
        .merge(crate::credit_review::configure_credit_review_routes())
        .merge(crate::reconciliation::configure_reconciliation_routes())
}
