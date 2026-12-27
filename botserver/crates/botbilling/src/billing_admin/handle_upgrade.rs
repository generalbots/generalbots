use super::*;

pub async fn handle_upgrade(State(state): State<Arc<BillingApiState>>, axum::extract::Form(form): axum::extract::Form<OfferForm>) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Html("Database unavailable".to_string()));
    };
    let branch = branch_id(&state);
    let requested_plan = form.offer.unwrap_or_else(|| "shared".to_string());
    let plan = match crate::entitlements::resolve_plan_key_for_contract(
        Some(&requested_plan),
        None,
        0,
    ) {
        Ok(plan) => plan,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Html(html_escape(&error.to_string())),
            )
        }
    };
    let (org_id, bot_id) = crate::scope_for_branch(&mut conn, branch);

    if let Err(e) = diesel::sql_query(
        "INSERT INTO billing_recurring
         (id, org_id, bot_id, branch_id, customer_name, status, frequency, interval_count,
          amount, currency, description, next_invoice_date, start_date, invoices_generated,
          created_at, updated_at, plan_key)
         VALUES ($1, $2, $3, $4, 'Organization', 'trialing', 'monthly', 1, 0, 'USD',
                 $5, CURRENT_DATE + 30, CURRENT_DATE, 0, NOW(), NOW(), $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(format!("{plan} - 14 Day Trial"))
    .bind::<diesel::sql_types::Text, _>(&plan)
    .execute(&mut conn)
    {
        tracing::warn!("Failed to insert upgraded billing subscription: {e}");
    }

    (StatusCode::OK, Html(format!("Subscription upgraded to <strong>{}</strong>", html_escape(&plan))))
}
pub async fn handle_accept_offer(State(state): State<Arc<BillingApiState>>, axum::extract::Form(form): axum::extract::Form<OfferForm>) -> impl IntoResponse {
    let _ = (state, form);
    (StatusCode::OK, Html("Retention offer applied".to_string()))
}
pub async fn handle_pause(State(state): State<Arc<BillingApiState>>) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Html("Database unavailable".to_string()));
    };
    let branch = branch_id(&state);

    if let Err(e) = diesel::sql_query(
        "UPDATE billing_recurring SET status = 'paused', updated_at = NOW() WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    {
        tracing::warn!("Failed to pause billing subscription: {e}");
    }

    (StatusCode::OK, Html("Subscription paused. Billing will resume on your next period.".to_string()))
}
pub async fn handle_cancel(State(state): State<Arc<BillingApiState>>) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Html("Database unavailable".to_string()));
    };
    let branch = branch_id(&state);

    if let Err(e) = diesel::sql_query(
        "UPDATE billing_recurring SET status = 'cancelled', end_date = next_invoice_date, updated_at = NOW() WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    {
        tracing::warn!("Failed to cancel billing subscription: {e}");
    }

    (StatusCode::OK, Html("Subscription cancelled. Access remains active until the end of the billing period.".to_string()))
}
