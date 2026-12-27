use super::*;

pub(super) fn bd_to_f64(bd: &BigDecimal) -> f64 {
    bd.to_f64().unwrap_or(0.0)
}
pub(super) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub(super) fn branch_id(state: &BillingApiState) -> Uuid {
    crate::get_bot_context(&state.pool, &state.get_default_bot)
}
pub fn configure_admin_billing_routes() -> Router<Arc<BillingApiState>> {
    Router::new()
        .route("/api/billing/usage", get(handle_usage))
        .route("/api/billing/payment-methods", get(handle_payment_methods))
        .route("/api/billing/address", get(handle_address))
        .route("/api/ui/billing/invoices/admin", get(handle_invoices))
        .route("/api/billing/retention-offers", get(handle_retention_offers))
        .route("/api/billing/upgrade", post(handle_upgrade))
        .route("/api/billing/accept-offer", post(handle_accept_offer))
        .route("/api/billing/pause", post(handle_pause))
        .route("/api/billing/cancel", post(handle_cancel))
        .route("/api/billing/subscription/upgrade", post(handle_subscription_upgrade))
        .route("/api/billing/subscription/cancel", post(handle_subscription_cancel))
        .route("/api/billing/invoices/export", get(handle_invoices_export))
        .route("/api/billing/invoices/unpaid", get(handle_invoices_unpaid))
        .route("/api/ui/billing/dashboard/alerts", get(handle_dashboard_alerts))
        .route("/api/ui/billing/dashboard/bot-usage", get(handle_dashboard_bot_usage))
        .route("/api/ui/billing/dashboard/recent-invoices", get(handle_dashboard_recent_invoices))
}
pub async fn handle_usage(
    State(state): State<Arc<BillingApiState>>,
    headers: axum::http::HeaderMap,
    auth_user: Option<axum::Extension<botsecurity_auth::AuthenticatedUser>>,
) -> impl IntoResponse {
    let branch = branch_id(&state);
    let manager = crate::quotas::QuotaManager::new_persistent((*state.pool).clone());
    let user_org = auth_user
        .as_ref()
        .and_then(|axum::Extension(user)| user.organization_id);
    let current_bot = auth_user
        .as_ref()
        .and_then(|axum::Extension(user)| user.current_bot_id);
    let resolved = crate::quotas::resolve_request_org_branch(
        &state.pool,
        user_org,
        current_bot,
        &headers,
    )
    .ok();
    let scoped = match resolved {
        Some((org_id, branch_id)) => manager
            .resolve_organization_scope(Some(org_id), branch_id)
            .await
            .ok(),
        None => manager
            .resolve_organization_scope(None, Some(branch))
            .await
            .ok(),
    };
    let scope = scoped.unwrap_or_else(|| crate::quotas::ResolvedQuotaScope {
        org_id: Uuid::nil(),
        branch_id: Some(branch),
        plan_id: "free".to_string(),
        limits: crate::quotas::resolve_plan(None).1,
    });
    let usage = manager
        .get_quotas(scope.org_id)
        .await
        .map(|quotas| quotas.usage)
        .unwrap_or_default();

    let (bots, storage_bytes_db): (i64, i64) = state
        .pool
        .get()
        .ok()
        .map(|mut conn| {
            let bots = diesel::sql_query(
                "SELECT COUNT(*)::bigint AS count FROM bots \
                 WHERE org_id = $1 AND COALESCE(is_active, true) = true",
            )
            .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
            .get_result::<CountRow>(&mut conn)
            .ok()
            .map(|r| r.count)
            .unwrap_or(0);
            let storage = diesel::sql_query(
                "SELECT COALESCE(SUM(df.file_size), 0)::bigint AS count FROM drive_files df \
                 JOIN branches b ON b.id = df.branch_id \
                 WHERE b.org_id = $1 AND df.file_size IS NOT NULL",
            )
            .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
            .get_result::<CountRow>(&mut conn)
            .ok()
            .map(|r| r.count)
            .unwrap_or(0);
            (bots, storage)
        })
        .unwrap_or((0, 0));
    let storage_bytes = usage.storage_bytes.max(storage_bytes_db.max(0) as u64);

    let label = |value: crate::LimitValue| -> String {
        match value {
            crate::LimitValue::Limited(limit) => limit.to_string(),
            crate::LimitValue::Unlimited => "Unlimited".to_string(),
        }
    };
    let storage_gb = storage_bytes as f64 / 1_073_741_824.0;
    let storage_limit_label = match scope.limits.storage_bytes {
        crate::LimitValue::Limited(bytes) => format!("{:.2} GB", bytes as f64 / 1_073_741_824.0),
        crate::LimitValue::Unlimited => "Unlimited".to_string(),
    };

    Html(format!(
        r#"<div class="usage-items">
    <div class="usage-item"><span class="usage-label">Messages (today)</span><span class="usage-value">{messages} / {message_limit}</span></div>
    <div class="usage-item"><span class="usage-label">Storage</span><span class="usage-value">{storage_gb:.2} GB / {storage_limit_label}</span></div>
    <div class="usage-item"><span class="usage-label">API Calls (today)</span><span class="usage-value">{api_calls} / {api_limit}</span></div>
    <div class="usage-item"><span class="usage-label">Bots</span><span class="usage-value">{bots} / {bot_limit}</span></div>
</div>"#,
        messages = usage.messages_today,
        message_limit = label(scope.limits.messages_per_day),
        api_calls = usage.api_calls_today,
        api_limit = label(scope.limits.api_calls_per_day),
        bots = bots,
        bot_limit = label(scope.limits.bots),
    ))
}
pub async fn handle_payment_methods(State(state): State<Arc<BillingApiState>>) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = branch_id(&state);

    #[derive(diesel::QueryableByName)]
    struct MethodRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        method: Option<String>,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }

    let methods: Vec<MethodRow> = diesel::sql_query(
        "SELECT COALESCE(payment_method, 'unknown') AS method, COUNT(*)::bigint AS count
         FROM billing_payments WHERE branch_id = $1 GROUP BY method ORDER BY count DESC LIMIT 5",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .unwrap_or_else(|e| {
        tracing::warn!("Failed to load billing summary rows ({e}); using empty list");
        Vec::new()
    });

    if methods.is_empty() {
        return Html(
            r#"<div class="payment-methods"><div class="payment-method"><span class="method-icon">💳</span><span class="method-label">No payment method on file</span></div></div>"#
                .to_string(),
        );
    }

    let mut html = String::new();
    for m in methods {
        let label = m.method.unwrap_or_else(|| "—".to_string());
        html.push_str(&format!(
            r#"<div class="payment-method"><span class="method-icon">💳</span><span class="method-label">{label}</span><span class="method-meta">{count} payment(s)</span></div>"#,
            count = m.count,
        ));
    }
    Html(html)
}
pub async fn handle_address(State(state): State<Arc<BillingApiState>>) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };

    #[derive(diesel::QueryableByName)]
    struct AddressRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        address: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
        email: Option<String>,
    }

    let row: Option<AddressRow> = diesel::sql_query(
        "SELECT customer_address AS address, customer_name AS name, customer_email AS email
         FROM billing_recurring ORDER BY created_at DESC LIMIT 1",
    )
    .get_result(&mut conn)
    .ok();

    match row {
        Some(r) => Html(format!(
            r#"<div class="address-card">
    <div class="address-line">{name}</div>
    <div class="address-line">{email}</div>
    <div class="address-line">{address}</div>
</div>"#,
            name = html_escape(&r.name),
            email = html_escape(r.email.as_deref().unwrap_or("")),
            address = html_escape(r.address.as_deref().unwrap_or("No billing address on file.")),
        )),
        None => Html(
            r#"<div class="address-card"><div class="address-line">No billing address on file.</div></div>"#.to_string(),
        ),
    }
}
pub async fn handle_invoices(State(state): State<Arc<BillingApiState>>) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = branch_id(&state);

    #[derive(diesel::QueryableByName)]
    struct InvRow {
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        number: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
        total: Option<BigDecimal>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
        status: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<Utc>,
    }

    let rows: Vec<InvRow> = diesel::sql_query(
        "SELECT invoice_number AS number, total, status, created_at FROM billing_invoices
         WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 12",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .unwrap_or_else(|e| {
        tracing::warn!("Failed to load billing summary rows ({e}); using empty list");
        Vec::new()
    });

    if rows.is_empty() {
        return Html(r#"<tr><td colspan="4" class="empty-cell">No invoices yet</td></tr>"#.to_string());
    }

    let mut html = String::new();
    for r in rows {
        html.push_str(&format!(
            r#"<tr>
    <td>#{number}</td>
    <td>{date}</td>
    <td>{total}</td>
    <td><span class="status-badge {status}">{status}</span></td>
</tr>"#,
            number = html_escape(&r.number),
            date = r.created_at.format("%b %d, %Y"),
            total = format_currency(r.total.as_ref().map(bd_to_f64).unwrap_or(0.0)),
            status = r.status.unwrap_or_else(|| "unknown".to_string()),
        ));
    }
    Html(html)
}
pub async fn handle_retention_offers(State(state): State<Arc<BillingApiState>>) -> impl IntoResponse {
    let _ = state;
    Html(
        r#"<div class="retention-offers">
    <div class="retention-offer">
        <div class="offer-info"><span class="offer-name">Annual discount</span><span class="offer-desc">Switch to yearly billing and save 25%</span></div>
        <button class="btn-secondary btn-sm" hx-post="/api/billing/accept-offer" hx-vals='{"offer": "discount_25"}' hx-swap="none">Apply</button>
    </div>
    <div class="retention-offer">
        <div class="offer-info"><span class="offer-name">Pause subscription</span><span class="offer-desc">Keep your data and pause billing for 30 days</span></div>
        <button class="btn-secondary btn-sm" hx-post="/api/billing/pause" hx-swap="none">Pause</button>
    </div>
</div>"#
            .to_string(),
    )
}
