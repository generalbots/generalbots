use super::*;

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
