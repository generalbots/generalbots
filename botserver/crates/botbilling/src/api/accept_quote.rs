use super::*;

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
        .route("/api/billing/quotes/:id", get(get_quote).delete(delete_quote))
        .route("/api/billing/quotes/:id/accept", put(accept_quote))
        .route("/api/billing/quotes/:id/reject", put(reject_quote))
        .route("/api/billing/stats", get(get_billing_stats))
        .route("/api/billing/tax-rates", get(list_tax_rates))
        .route("/api/billing/recurring", get(list_recurring))
        .merge(crate::credit_review::configure_credit_review_routes())
        .merge(crate::reconciliation::configure_reconciliation_routes())
}
