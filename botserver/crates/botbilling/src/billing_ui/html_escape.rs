use super::*;

pub(super) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub(super) fn format_currency(amount: f64, currency: &str) -> String {
    // The floating-point sum of an empty invoice set can be negative zero.
    let amount = if amount == 0.0 { 0.0 } else { amount };
    match currency.to_uppercase().as_str() {
        "USD" => format!("${:.2}", amount),
        "EUR" => format!("\u{20ac}{:.2}", amount),
        "GBP" => format!("\u{00a3}{:.2}", amount),
        "BRL" => format!("R${:.2}", amount),
        _ => format!("{:.2} {}", amount, currency),
    }
}
pub fn configure_billing_routes() -> Router<Arc<BillingApiState>> {
    Router::new()
        .route("/api/ui/billing/invoices", get(handle_invoices))
        .route("/api/ui/billing/payments", get(handle_payments))
        .route("/api/ui/billing/quotes", get(handle_quotes))
        .route("/api/ui/billing/stats/pending", get(handle_stats_pending))
        .route("/api/ui/billing/stats/revenue-month", get(handle_revenue_month))
        .route("/api/ui/billing/stats/paid-month", get(handle_paid_month))
        .route("/api/ui/billing/stats/overdue", get(handle_overdue))
        .route("/api/ui/billing/search", get(handle_billing_search))
        .route("/api/ui/billing/dashboard/metrics", get(handle_dashboard_metrics))
        .route("/api/ui/billing/dashboard/spending-chart", get(handle_spending_chart))
        .route("/api/ui/billing/dashboard/cost-breakdown", get(handle_cost_breakdown))
        .route("/api/ui/billing/dashboard/quotas", get(handle_dashboard_quotas))
        .route("/api/ui/billing/invoices/export", get(handle_invoices_export))
        .route("/api/ui/billing/subscription/upgrade", post(handle_subscription_upgrade))
        .route("/api/ui/billing/subscription/cancel", post(handle_subscription_cancel))
        .route("/api/admin/billing/quotas", put(handle_admin_billing_quotas))
        .route("/api/admin/billing/alerts", put(handle_admin_billing_alerts))
}
/// `/api/ui/billing/dashboard/metrics` — the billing dashboard cards.
///
/// #3081 — every figure is computed from rows of the caller's branch. The
/// previous version invented a `$4000` budget and a `-12% vs last period`
/// trend, and "Current Period" summed every invoice the branch had ever
/// issued. A number that has no row behind it is now omitted, never faked.
pub(super) async fn handle_dashboard_metrics(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html("Error connecting to DB".to_string());
    };

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));

    let today = Utc::now().date_naive();
    let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let (previous_year, previous_month) = if today.month() == 1 {
        (today.year() - 1, 12)
    } else {
        (today.year(), today.month() - 1)
    };
    let previous_start =
        NaiveDate::from_ymd_opt(previous_year, previous_month, 1).unwrap_or(month_start);

    let mut period_total = |from: NaiveDate, until: Option<NaiveDate>| -> f64 {
        let mut query = billing_invoices::table
            .filter(billing_invoices::branch_id.eq(branch_id))
            .filter(billing_invoices::status.ne("voided"))
            .filter(billing_invoices::issue_date.ge(from))
            .into_boxed::<diesel::pg::Pg>();
        if let Some(until) = until {
            query = query.filter(billing_invoices::issue_date.lt(until));
        }
        let total: Option<BigDecimal> = query
            .select(diesel::dsl::sum(billing_invoices::total))
            .first(&mut conn)
            .unwrap_or(None);
        bd_to_f64(&total.unwrap_or_else(|| BigDecimal::from(0)))
    };

    let current_period = period_total(month_start, None);
    let previous_period = period_total(previous_start, Some(month_start));

    // Projected = issued this period + the active recurring plans the branch
    // has configured; both sides are real rows.
    let recurring: Option<BigDecimal> = billing_recurring::table
        .filter(billing_recurring::branch_id.eq(branch_id))
        .filter(billing_recurring::status.eq("active"))
        .select(diesel::dsl::sum(billing_recurring::amount))
        .first(&mut conn)
        .unwrap_or(None);
    let projected = current_period + bd_to_f64(&recurring.unwrap_or_else(|| BigDecimal::from(0)));

    // Savings = discounts actually granted on this period's invoices.
    let savings: Option<BigDecimal> = billing_invoices::table
        .filter(billing_invoices::branch_id.eq(branch_id))
        .filter(billing_invoices::status.ne("voided"))
        .filter(billing_invoices::issue_date.ge(month_start))
        .select(diesel::dsl::sum(billing_invoices::discount_amount))
        .first(&mut conn)
        .unwrap_or(None);
    let savings = bd_to_f64(&savings.unwrap_or_else(|| BigDecimal::from(0)));

    // A trend line exists only when the previous period has a real total;
    // otherwise the card would state a percentage nobody measured.
    let trend = if previous_period > 0.0 {
        let change = (current_period - previous_period) / previous_period * 100.0;
        let class = if change < 0.0 { "negative" } else { "positive" };
        format!(r#"<span class="metric-trend {class}">{change:+.1}% vs previous period</span>"#)
    } else {
        String::new()
    };

    let html = format!(
        r#"<div class="metric-card spending">
            <div class="metric-icon">
                <svg viewBox="0 0 24 24" width="24" height="24" stroke="currentColor" stroke-width="2" fill="none"><line x1="12" y1="1" x2="12" y2="23"></line><path d="M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6"></path></svg>
            </div>
            <div class="metric-content">
                <span class="metric-value">${current_period:.2}</span>
                <span class="metric-label">Current Period</span>
            </div>
            {trend}
        </div>
        <div class="metric-card forecast">
            <div class="metric-icon">
                <svg viewBox="0 0 24 24" width="24" height="24" stroke="currentColor" stroke-width="2" fill="none"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"></polyline></svg>
            </div>
            <div class="metric-content">
                <span class="metric-value">${projected:.2}</span>
                <span class="metric-label">Projected</span>
            </div>
            <span class="metric-trend">End of period</span>
        </div>
        <div class="metric-card savings">
            <div class="metric-icon">
                <svg viewBox="0 0 24 24" width="24" height="24" stroke="currentColor" stroke-width="2" fill="none"><path d="M19 5c-1.5 0-2.8 1.4-3 2-3.5-1.5-11-.3-11 5 0 1.8 0 3 2 4.5V20h4v-2h3v2h4v-4c1-.5 1.7-1 2-2h2v-4h-2c0-1-.5-1.5-1-2V5z"></path><path d="M2 9v1c0 1.1.9 2 2 2h1"></path></svg>
            </div>
            <div class="metric-content">
                <span class="metric-value">${savings:.2}</span>
                <span class="metric-label">Savings</span>
            </div>
            <span class="metric-trend positive">This period</span>
        </div>"#
    );
    Html(html)
}
pub(super) async fn handle_spending_chart(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));

    #[derive(diesel::QueryableByName)]
    struct BarRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        label: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)]
        total: BigDecimal,
    }
    let rows: Vec<BarRow> = diesel::sql_query(
        "SELECT to_char(issue_date, 'Mon') AS label, COALESCE(SUM(total), 0) AS total \
         FROM billing_invoices WHERE branch_id = $1 \
         AND issue_date >= date_trunc('month', NOW()) - interval '6 months' \
         GROUP BY to_char(issue_date, 'Mon') ORDER BY MIN(issue_date)",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load(&mut conn)
    .unwrap_or_else(|e| {
        tracing::warn!("Failed to load billing UI rows ({e}); using empty list");
        Vec::new()
    });

    if rows.is_empty() {
        return Html(r#"<div class="chart-empty">No invoice data yet</div>"#.to_string());
    }

    let max = rows.iter().map(|r| bd_to_f64(&r.total)).fold(0.0_f64, f64::max).max(1.0);
    let mut html = String::from(r#"<div class="chart-bars">"#);
    for r in &rows {
        let v = bd_to_f64(&r.total);
        let pct = (v / max * 100.0).max(4.0) as u32;
        html.push_str(&format!(
            r#"<div class="chart-bar" style="height: {pct}%"><span class="bar-label">{}</span><span class="bar-value">${:.0}</span></div>"#,
            html_escape(&r.label), v
        ));
    }
    html.push_str("</div>");
    Html(html)
}
pub(super) async fn handle_cost_breakdown(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));

    #[derive(diesel::QueryableByName)]
    struct StatusRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)]
        total: BigDecimal,
    }
    let rows: Vec<StatusRow> = diesel::sql_query(
        "SELECT COALESCE(status, 'draft') AS status, COALESCE(SUM(total), 0) AS total \
         FROM billing_invoices WHERE branch_id = $1 GROUP BY COALESCE(status, 'draft')",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load(&mut conn)
    .unwrap_or_else(|e| {
        tracing::warn!("Failed to load billing UI rows ({e}); using empty list");
        Vec::new()
    });

    if rows.is_empty() {
        return Html(r#"<div class="breakdown-empty">No invoice data yet</div>"#.to_string());
    }

    let grand: f64 = rows.iter().map(|r| bd_to_f64(&r.total)).sum();
    let colors = ["#3b82f6", "#10b981", "#f59e0b", "#8b5cf6", "#ef4444", "#06b6d4", "#84cc16"];
    let mut html = String::new();
    for (i, r) in rows.iter().enumerate() {
        let v = bd_to_f64(&r.total);
        let pct = if grand > 0.0 { v / grand * 100.0 } else { 0.0 };
        let color = colors[i % colors.len()];
        html.push_str(&format!(
            r#"<div class="breakdown-item"><div class="breakdown-color" style="background: {color}"></div><span class="breakdown-label">{}</span><span class="breakdown-value">${:.2}</span><span class="breakdown-percent">{:.0}%</span></div>"#,
            html_escape(&r.status), v, pct
        ));
    }
    Html(html)
}
pub(super) async fn handle_dashboard_quotas(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html("Error connecting to DB".to_string());
    };

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));

    // Dynamic counts
    let bot_count = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM bots WHERE branch_id = $1"
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<CountRow>(&mut conn)
    .map(|r| r.count)
    .unwrap_or(0);

    let contact_count = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM xrm_contacts WHERE org_id = $1"
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<CountRow>(&mut conn)
    .map(|r| r.count)
    .unwrap_or(0);

    let invoice_count = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM billing_invoices WHERE branch_id = $1"
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<CountRow>(&mut conn)
    .map(|r| r.count)
    .unwrap_or(0);

    #[derive(diesel::QueryableByName)]
    struct QuotaRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        quota_key: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        quota_limit: i64,
    }
    let quota_rows: Vec<QuotaRow> = diesel::sql_query(
        "SELECT quota_key, quota_limit FROM billing_quota_settings WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load(&mut conn)
    .unwrap_or_else(|e| {
        tracing::warn!("Failed to load billing UI rows ({e}); using empty list");
        Vec::new()
    });

    let mut quota_limits: HashMap<String, i64> = HashMap::new();
    for &(key, default) in DEFAULT_QUOTA_LIMITS {
        quota_limits.insert(key.to_string(), default);
    }
    for row in quota_rows {
        quota_limits.insert(row.quota_key, row.quota_limit);
    }

    let invoice_limit = quota_limits.get("invoices").copied().unwrap_or(100).max(0) as u64;
    let default_team_limit = quota_limits.get("team").copied().unwrap_or(50).max(0) as u64;
    let default_bot_limit = quota_limits.get("bots").copied().unwrap_or(10).max(0) as u64;
    drop(conn);

    // #4645 — the dashboard bars report the same plan limits the middleware
    // enforces, with billing_quota_settings overrides already applied by the
    // scope resolver. Fall back to Free (fail closed), never fake defaults.
    let manager = crate::quotas::QuotaManager::new_persistent((*state.pool).clone());
    let limits = manager
        .resolve_organization_scope(None, Some(branch_id))
        .await
        .map(|scope| scope.limits)
        .unwrap_or_else(|_| crate::quotas::resolve_plan(None).1);
    let team_limit = limits.users.value().unwrap_or(default_team_limit);
    let bot_limit = limits.bots.value().unwrap_or(default_bot_limit);
    let team_label = limits
        .users
        .value()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "Unlimited".to_string());
    let bot_label = limits
        .bots
        .value()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "Unlimited".to_string());

    let percent = |used: i64, limit: u64| -> f64 {
        if limit == 0 {
            0.0
        } else {
            (used.max(0) as f64 / limit as f64 * 100.0).min(100.0)
        }
    };
    let bot_pct = percent(bot_count, bot_limit);
    let team_pct = percent(contact_count, team_limit);
    let invoice_pct = percent(invoice_count, invoice_limit);

    let html = format!(
        r#"<div class="quota-item"><div class="quota-header"><span class="quota-name">Invoices</span><span class="quota-usage">{invoice_count} / {invoice_limit}</span></div><div class="quota-bar"><div class="quota-fill" style="width: {invoice_pct:.1}%"></div></div></div>
        <div class="quota-item"><div class="quota-header"><span class="quota-name">Team Members</span><span class="quota-usage">{contact_count} / {team_label}</span></div><div class="quota-bar"><div class="quota-fill" style="width: {team_pct:.1}%"></div></div></div>
        <div class="quota-item"><div class="quota-header"><span class="quota-name">Bots</span><span class="quota-usage">{bot_count} / {bot_label}</span></div><div class="quota-bar"><div class="quota-fill" style="width: {bot_pct:.1}%"></div></div></div>"#
    );
    Html(html)
}

#[cfg(test)]
mod currency_display_tests {
    use super::format_currency;

    #[test]
    fn empty_totals_are_unsigned_and_credits_keep_their_sign() {
        assert_eq!(format_currency(-0.0, "USD"), "$0.00");
        assert_eq!(format_currency(-1.25, "USD"), "$-1.25");
    }
}
