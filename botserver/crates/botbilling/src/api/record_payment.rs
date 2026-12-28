use super::*;
use crate::invoice_money::{calculate_invoice, InvoiceLineNumbers};

pub async fn record_payment(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Json(req): Json<RecordPaymentRequest>,
) -> Result<Json<BillingPayment>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        tracing::error!("billing payment pool error: {e}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "The payment could not be processed".to_string(),
        )
    })?;
    let context = crate::payment_posting::resolve_posting_context(
        &headers,
        &mut conn,
        &state.pool,
        &state.get_default_bot,
    )
    .map_err(|error| error.into_http())?;
    let payment = conn
        .transaction::<BillingPayment, crate::payment_posting::PostingError, _>(|tx| {
            let payment = crate::payment_posting::record_manual_payment(tx, &context, &req)?;
            // #4390 — every confirmed manual receipt gets an append-only trace
            // linked to its org/branch/payment/invoice in the same transaction.
            // The operation id derives from the payment id, so a retry cannot
            // append a second event.
            let trace_metadata = serde_json::json!({
                "payment_number": payment.payment_number,
                "method": payment.payment_method,
                "has_reference": payment.payment_reference.is_some(),
            });
            let operation_id = format!("manual-payment:{}", payment.id);
            // A manual payment has no source statement import run; linking a
            // statement entry later writes a separate evidence trace that
            // carries the source connection and import run.
            let source_import_run: Option<&str> = None;
            crate::receipt_trace::ensure_schema(tx)?;
            crate::receipt_trace::append_trace(
                tx,
                &crate::receipt_trace::ReceiptTraceInput {
                    id: Uuid::new_v4(),
                    org_id: payment.org_id,
                    branch_id: payment.branch_id,
                    bot_id: Some(payment.bot_id),
                    operation_id: &operation_id,
                    event_type: "receipt.recorded",
                    actor: context.actor.as_str(),
                    source: "manual_payment",
                    reason: req.notes.as_deref().or(Some("Manual payment recorded")),
                    receipt_id: payment.id,
                    payment_id: Some(payment.id),
                    invoice_id: payment.invoice_id,
                    source_transaction_id: None,
                    import_run_id: source_import_run,
                    consent_connection_id: None,
                    account_masked: None,
                    reviewer_id: Some(context.actor.as_str()),
                    reviewer_decision: Some("recorded"),
                    reviewed_at: Some(payment.created_at),
                    amount: &payment.amount,
                    currency: payment.currency.as_str(),
                    before_amount: None,
                    after_amount: None,
                    booking_date: None,
                    payment_date: Some(payment.paid_at.date_naive()),
                    invoice_date: None,
                    reversal_of_payment_id: None,
                    erp_entry_id: None,
                    erp_account_code: None,
                    erp_journal_id: None,
                    erp_posting_path: None,
                    metadata: &trace_metadata,
                },
            )?;
            Ok(payment)
        })
        .map_err(|error| error.into_http())?;
    Ok(Json(payment))
}
pub async fn list_payments(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<BillingPayment>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — payments feed the dashboard totals; follow the caller's branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = billing_payments::table
        .filter(billing_payments::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(status) = query.status {
        if status != "all" {
            q = q.filter(billing_payments::status.eq(status));
        }
    }

    let payments: Vec<BillingPayment> = q
        .order(billing_payments::paid_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(payments))
}
pub async fn get_payment(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<BillingPayment>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #2667/#3081 — scope the by-id read to the caller's verified branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let payment: BillingPayment = billing_payments::table
        .filter(billing_payments::id.eq(id))
        .filter(billing_payments::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Payment not found".to_string()))?;

    Ok(Json(payment))
}
pub async fn get_payment_trace(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let payment: BillingPayment = billing_payments::table
        .filter(billing_payments::id.eq(id))
        .filter(billing_payments::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Payment not found".to_string()))?;
    let traces = crate::receipt_trace::load_trace_for_payment(&mut conn, branch_id, id)
        .map_err(|error| {
            tracing::error!("payment trace query failed: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "The payment trace could not be loaded".to_string(),
            )
        })?;
    let trace_json: Vec<serde_json::Value> = traces
        .into_iter()
        .map(|row| {
            let erp_projection = if row.erp_entry_id.is_some() {
                "already_posted"
            } else {
                "unposted_unmapped"
            };
            serde_json::json!({
                "id": row.id,
                "operation_id": row.operation_id,
                "event_type": row.event_type,
                "actor": row.actor,
                "event_time": row.event_time,
                "source": row.source,
                "reason": row.reason,
                "receipt_id": row.receipt_id,
                "payment_id": row.payment_id,
                "invoice_id": row.invoice_id,
                "source_transaction_id": row.source_transaction_id,
                "import_run_id": row.import_run_id,
                "consent_connection_id": row.consent_connection_id,
                "account_masked": row.account_masked,
                "reviewer_id": row.reviewer_id,
                "reviewer_decision": row.reviewer_decision,
                "currency": row.currency,
                "amount": row.amount.to_string(),
                "before_amount": row.before_amount.as_ref().map(|value| value.to_string()),
                "after_amount": row.after_amount.as_ref().map(|value| value.to_string()),
                "booking_date": row.booking_date.map(|value| value.to_string()),
                "payment_date": row.payment_date.map(|value| value.to_string()),
                "invoice_date": row.invoice_date.map(|value| value.to_string()),
                "reversal_of_payment_id": row.reversal_of_payment_id,
                "erp_entry_id": row.erp_entry_id,
                "erp_projection": erp_projection,
            })
        })
        .collect();
    let erp_projection = if trace_json
        .iter()
        .any(|row| row.get("erp_entry_id").is_some_and(|value| !value.is_null()))
    {
        "already_posted"
    } else {
        "unposted_unmapped"
    };
    let status = payment.status.trim().to_ascii_lowercase();
    let received = if matches!(status.as_str(), "completed" | "paid" | "refunded" | "reversed") {
        payment.amount.clone()
    } else {
        bd(0.0)
    };
    let reversed = if payment.refunded_at.is_some() || matches!(status.as_str(), "refunded" | "reversed") {
        payment.refund_amount.clone().unwrap_or_else(|| payment.amount.clone())
    } else {
        bd(0.0)
    };
    let applied = &received - &reversed;
    let currency = payment.currency.clone();
    Ok(Json(serde_json::json!({
        "payment": payment,
        "trace": trace_json,
        "amounts": {
            "received": received.to_string(),
            "applied": applied.to_string(),
            "reversed": reversed.to_string(),
            "currency": currency,
        },
        "states": [
            "received",
            "applied",
            "outstanding",
            "unresolved",
            "reversed",
        ],
        "erp_projection": erp_projection,
    })))
}
pub async fn create_quote(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Json(req): Json<CreateQuoteRequest>,
) -> Result<Json<BillingQuote>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — a quote is created inside the caller's branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    // The column is named org_id but its constraint is
    // `FOREIGN KEY (org_id) REFERENCES branches(id)`; writing the
    // organizations id here fails with a FK violation.
    let (_org, bot_id) = scope_for_branch(&mut conn, branch_id);
    let org_id = branch_id;
    let id = Uuid::new_v4();
    let now = Utc::now();
    let quote_number = generate_quote_number(&mut conn, branch_id);

    let action = req.action.as_deref().unwrap_or("draft");
    if !matches!(action, "draft" | "send") {
        return Err((
            StatusCode::BAD_REQUEST,
            "action must be draft or send".to_string(),
        ));
    }
    let status = if action == "send" { "sent" } else { "draft" };

    let issue_date = req
        .issue_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
        .unwrap_or_else(|| now.date_naive());

    let valid_until = req
        .valid_until
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
        .unwrap_or_else(|| issue_date + chrono::Duration::days(30));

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
    let totals = &calculated.totals;

    let quote = BillingQuote {
        id,
        org_id,
        bot_id,
        branch_id,
        quote_number,
        customer_name: req.customer_name.clone().unwrap_or_else(String::new),
        customer_email: req.customer_email.clone(),
        total: totals.total.clone(),
        currency: calculated.currency.clone(),
        status: status.to_string(),
        valid_until,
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
        terms: req.terms.clone(),
        accepted_at: None,
        rejected_at: None,
        converted_invoice_id: None,
        sent_at: (action == "send").then_some(now),
    };

    diesel::insert_into(billing_quotes::table)
        .values(&quote)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;

    for (idx, (item, line)) in items.iter().zip(calculated.lines.iter()).enumerate() {
        let quote_item = BillingQuoteItem {
            id: Uuid::new_v4(),
            quote_id: id,
            product_id: item.product_id,
            description: item.description.clone(),
            quantity: line.quantity.clone(),
            unit_price: line.unit_price.clone(),
            discount_percent: line.discount_percent.clone(),
            tax_rate: line.tax_rate.clone(),
            amount: line.amount.clone(),
            sort_order: idx as i32,
            created_at: now,
        };

        diesel::insert_into(billing_quote_items::table)
            .values(&quote_item)
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert item error: {e}")))?;
    }

    Ok(Json(quote))
}
pub async fn list_quotes(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<BillingQuote>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — quotes follow the caller's branch, like the billing UI grids.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = billing_quotes::table
        .filter(billing_quotes::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(status) = query.status {
        if status != "all" {
            q = q.filter(billing_quotes::status.eq(status));
        }
    }

    if let Some(search) = query.search {
        let pattern = format!("%{search}%");
        q = q.filter(
            billing_quotes::quote_number
                .ilike(pattern.clone())
                .or(billing_quotes::customer_name.ilike(pattern)),
        );
    }

    let quotes: Vec<BillingQuote> = q
        .order(billing_quotes::created_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(quotes))
}
pub async fn get_quote(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<QuoteWithItems>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    // #3081 — this read had no branch predicate at all, so any id from any
    // tenant was served. Scope it to the caller's verified branch.
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let quote: BillingQuote = billing_quotes::table
        .filter(billing_quotes::id.eq(id))
        .filter(billing_quotes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Quote not found".to_string()))?;

    let items: Vec<BillingQuoteItem> = billing_quote_items::table
        .filter(billing_quote_items::quote_id.eq(id))
        .order(billing_quote_items::sort_order.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(QuoteWithItems { quote, items }))
}
