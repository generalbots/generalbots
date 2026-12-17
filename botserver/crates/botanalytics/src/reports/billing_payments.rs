use super::*;
use uuid::Uuid;

/// Escape payer, method and category/priority labels before they reach the
/// report fragments (#3625 follow-up). They come from billing and support
/// rows, not from the constants in this file.
pub(super) fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn format_money(value: Option<&bigdecimal::BigDecimal>, currency: &str) -> String {
    let amount = value
        .map(|v| format!("{v:.2}"))
        .unwrap_or_else(|| "0.00".to_string());
    format!("{} {}", html_escape(currency), amount)
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CurrencySummaryRow {
    #[diesel(sql_type = diesel::sql_types::Text)] currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)] received: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)] reversed: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)] applied: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)] outstanding: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)] unresolved: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)] month_received: bigdecimal::BigDecimal,
}

const CONFIRMED_STATUS_SQL: &str =
    "LOWER(status) IN ('completed', 'paid', 'confirmed') AND paid_at IS NOT NULL AND refunded_at IS NULL";
const SUMMED_PAYMENT_SQL: &str =
    "LOWER(p.status) IN ('completed', 'paid', 'confirmed', 'reversed') AND p.paid_at IS NOT NULL";
fn load_currency_summaries(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Vec<CurrencySummaryRow> {
    let confirmed_payment = SUMMED_PAYMENT_SQL;
    let sql = format!(
        "WITH scoped AS ( \
            SELECT DISTINCT org_id, branch_id, UPPER(currency) AS currency \
              FROM billing_payments WHERE branch_id = $1 \
            UNION \
            SELECT DISTINCT org_id, branch_id, UPPER(currency) AS currency \
              FROM billing_invoices WHERE branch_id = $1 \
         ) \
         SELECT s.currency, \
            COALESCE((SELECT SUM(p.amount) FROM billing_payments p \
              WHERE p.branch_id = s.branch_id AND p.org_id = s.org_id \
                AND UPPER(p.currency) = s.currency AND {confirmed_payment}), 0) AS received, \
            COALESCE((SELECT SUM(r.amount) FROM billing_payment_reversals r \
              WHERE r.branch_id = s.branch_id AND UPPER(r.currency) = s.currency), 0) AS reversed, \
            COALESCE((SELECT SUM(p.amount) FROM billing_payments p \
              WHERE p.branch_id = s.branch_id AND p.org_id = s.org_id \
                AND UPPER(p.currency) = s.currency AND {confirmed_payment}), 0) \
              - COALESCE((SELECT SUM(r.amount) FROM billing_payment_reversals r \
              WHERE r.branch_id = s.branch_id AND UPPER(r.currency) = s.currency), 0) AS applied, \
            COALESCE((SELECT SUM(i.amount_due) FROM billing_invoices i \
              WHERE i.branch_id = s.branch_id AND i.org_id = s.org_id \
                AND UPPER(i.currency) = s.currency \
                AND LOWER(i.status) NOT IN ('paid', 'void', 'voided', 'cancelled', 'canceled')), 0) AS outstanding, \
            COALESCE((SELECT SUM(d.original_amount) FROM billing_credit_discrepancies d \
              JOIN billing_payment_allocations a ON a.id = d.allocation_id \
              WHERE d.branch_id = s.branch_id AND d.resolved = FALSE \
                AND UPPER(a.currency) = s.currency), 0) AS unresolved, \
            COALESCE((SELECT SUM(p.amount) FROM billing_payments p \
              WHERE p.branch_id = s.branch_id AND p.org_id = s.org_id \
                AND UPPER(p.currency) = s.currency AND {confirmed_payment} \
                AND p.paid_at >= date_trunc('month', CURRENT_DATE) \
                AND p.paid_at < date_trunc('month', CURRENT_DATE) + INTERVAL '1 month'), 0) AS month_received \
         FROM scoped s ORDER BY s.branch_id, s.currency"
    );
    match diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load::<CurrencySummaryRow>(conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("billing currency summary query failed: {error}");
            Vec::new()
        }
    }
}

pub async fn billing_payments(
    State(state): State<Arc<ReportsState>>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = (state.default_bot)(&mut conn);

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct PaymentRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        payer: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        method: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
        amount: Option<bigdecimal::BigDecimal>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        currency: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        paid_at: chrono::DateTime<Utc>,
    }

    let confirmed = CONFIRMED_STATUS_SQL;
    let sql = format!(
        "SELECT COALESCE(payer_name, payer_email, '—') AS payer, \
                COALESCE(payment_method, '—') AS method, amount, UPPER(currency) AS currency, paid_at \
         FROM billing_payments WHERE branch_id = $1 AND paid_at IS NOT NULL \
           AND {confirmed} \
         ORDER BY paid_at DESC, id ASC LIMIT 6"
    );
    let payments: Vec<PaymentRow> = match diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load(&mut conn)
    {
        Ok(payments) => payments,
        Err(error) => {
            log::warn!("recent payments query failed: {error}");
            Vec::new()
        }
    };

    let mut rows = String::new();
    for p in payments {
        rows.push_str(&format!(
            r#"<tr><td>{payer}</td><td>{method}</td><td>{amount}</td><td>{date}</td></tr>"#,
            payer = html_escape(&p.payer),
            method = html_escape(&p.method),
            amount = format_money(p.amount.as_ref(), &p.currency),
            date = p.paid_at.format("%b %d, %Y"),
        ));
    }

    Html(format!(
        r##"<div class="report-card-header"><h4>Recent Payments</h4><span class="report-badge">Table</span></div>
<div class="report-card-body"><table class="report-table"><thead><tr><th>Payer</th><th>Method</th><th>Amount</th><th>Date</th></tr></thead><tbody>{rows}</tbody></table></div>"##
    ))
}

pub async fn billing_revenue(
    State(state): State<Arc<ReportsState>>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = (state.default_bot)(&mut conn);
    let summaries = load_currency_summaries(&mut conn, branch);

    let mut rows = String::new();
    for summary in &summaries {
        let currency = html_escape(&summary.currency);
        rows.push_str(&format!(
            r##"<tr data-currency="{currency}"><td>{currency}</td><td>{received}</td><td>{applied}</td><td>{outstanding}</td><td>{unresolved}</td><td>{reversed}</td><td>{month}</td></tr>"##,
            currency = currency,
            received = format_money(Some(&summary.received), &summary.currency),
            applied = format_money(Some(&summary.applied), &summary.currency),
            outstanding = format_money(Some(&summary.outstanding), &summary.currency),
            unresolved = format_money(Some(&summary.unresolved), &summary.currency),
            reversed = format_money(Some(&summary.reversed), &summary.currency),
            month = format_money(Some(&summary.month_received), &summary.currency),
        ));
    }
    if rows.is_empty() {
        rows.push_str("<tr><td colspan=\"7\" data-i18n=\"billing-receipt-summary-empty\">No confirmed receipts yet</td></tr>");
    }

    Html(format!(
        r##"<div class="report-card-header"><h4>Revenue</h4><span class="report-badge">KPI</span></div>
<div class="report-card-body"><table class="report-table" data-i18n-table="billing-receipt-summary"><thead><tr>
<th data-i18n="billing-currency">Currency</th>
<th data-i18n="billing-receipt-received">Received</th>
<th data-i18n="billing-receipt-applied">Applied</th>
<th data-i18n="billing-receipt-outstanding">Outstanding</th>
<th data-i18n="billing-receipt-unresolved">Unresolved</th>
<th data-i18n="billing-receipt-reversed">Reversed</th>
<th data-i18n="billing-this-month">This Month</th>
</tr></thead><tbody>{rows}</tbody></table></div>"##
    ))
}

pub async fn billing_receipts(
    State(state): State<Arc<ReportsState>>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = (state.default_bot)(&mut conn);

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct TraceRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)] receipt_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] payment_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] invoice_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] reversal_of_payment_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Text)] event_type: String,
        #[diesel(sql_type = diesel::sql_types::Text)] actor: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] event_time: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)] source: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)] reason: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Text)] currency: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)] amount: bigdecimal::BigDecimal,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)] before_amount: Option<bigdecimal::BigDecimal>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)] after_amount: Option<bigdecimal::BigDecimal>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] erp_entry_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Text)] operation_id: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)] booking_date: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)] payment_date: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)] invoice_date: Option<chrono::NaiveDate>,
    }

    let traces: Vec<TraceRow> = match diesel::sql_query(
        "SELECT receipt_id, payment_id, invoice_id, reversal_of_payment_id, \
                event_type, actor, event_time, source, reason, UPPER(currency) AS currency, \
                amount, before_amount, after_amount, erp_entry_id, operation_id, \
                booking_date, payment_date, invoice_date \
         FROM billing_receipt_traces WHERE branch_id = $1 \
         ORDER BY event_time DESC, id DESC LIMIT 25",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("billing receipt trace query failed: {error}");
            Vec::new()
        }
    };

    let mut rows = String::new();
    for trace in traces {
        let erp = if trace.erp_entry_id.is_some() {
            "<span data-i18n=\"billing-receipt-erp-posted\">ERP posted</span>".to_string()
        } else {
            "<span data-i18n=\"billing-receipt-erp-unposted\">ERP unposted (no supported mapping)</span>".to_string()
        };
        rows.push_str(&format!(
            r#"<tr data-operation-id="{operation}" data-receipt-id="{receipt}" data-payment-id="{payment}" data-invoice-id="{invoice_id}" data-reversal-of-payment-id="{reversal}"><td>{time}</td><td>{event}</td><td>{source}</td><td>{actor}</td><td>{amount}</td><td>{before} → {after}</td><td>{booked}</td><td>{paid}</td><td>{invoice}</td><td>{reason}</td><td>{erp}</td></tr>"#,
            operation = html_escape(&trace.operation_id),
            receipt = trace.receipt_id,
            payment = trace.payment_id.map(|value| value.to_string()).unwrap_or_default(),
            invoice_id = trace.invoice_id.map(|value| value.to_string()).unwrap_or_default(),
            reversal = trace.reversal_of_payment_id.map(|value| value.to_string()).unwrap_or_default(),
            time = trace.event_time.format("%Y-%m-%d %H:%M"),
            event = html_escape(&trace.event_type),
            source = html_escape(&trace.source),
            actor = html_escape(&trace.actor),
            amount = format_money(Some(&trace.amount), &trace.currency),
            before = format_money(trace.before_amount.as_ref(), &trace.currency),
            after = format_money(trace.after_amount.as_ref(), &trace.currency),
            booked = trace.booking_date.map(|date| date.to_string()).unwrap_or_else(|| "—".to_string()),
            paid = trace.payment_date.map(|date| date.to_string()).unwrap_or_else(|| "—".to_string()),
            invoice = trace.invoice_date.map(|date| date.to_string()).unwrap_or_else(|| "—".to_string()),
            reason = html_escape(trace.reason.as_deref().unwrap_or("—")),
            erp = erp,
        ));
    }
    if rows.is_empty() {
        rows.push_str("<tr><td colspan=\"11\" data-i18n=\"billing-receipt-trace-empty\">No receipt trace events yet</td></tr>");
    }

    Html(format!(
        r##"<div class="report-card-header"><h4 data-i18n="billing-receipt-trace-title">Receipt trace</h4><span class="report-badge" data-i18n="billing-receipt-audit-badge">Audit</span></div>
<div class="report-card-body"><table class="report-table"><thead><tr>
<th data-i18n="billing-receipt-event-time">Event time</th>
<th data-i18n="billing-receipt-event">Event</th>
<th data-i18n="billing-receipt-source">Source</th>
<th data-i18n="billing-receipt-actor">Actor</th>
<th data-i18n="billing-receipt-amount">Amount</th>
<th data-i18n="billing-receipt-before-after">Before → after</th>
<th data-i18n="billing-credits-booking-date">Booking date</th>
<th data-i18n="billing-col-date">Payment date</th>
<th data-i18n="billing-issue-date">Invoice date</th>
<th data-i18n="billing-receipt-reason">Reason</th>
<th data-i18n="billing-receipt-erp-projection">ERP projection</th>
</tr></thead><tbody>{rows}</tbody></table></div>"##
    ))
}

// ── Support reports ─────────────────────────────────────────────────────────
pub async fn support_ai_rate(
    State(state): State<Arc<ReportsState>>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = (state.default_bot)(&mut conn);

    let total: i64 = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM support_tickets WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .map(|r: CountRow| r.count)
    .unwrap_or(0);

    let ai: i64 = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM support_tickets WHERE branch_id = $1 AND source = 'ai'",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .map(|r: CountRow| r.count)
    .unwrap_or(0);

    let rate = if total > 0 { (ai as f64 / total as f64) * 100.0 } else { 0.0 };

    Html(format!(
        r##"<div class="report-card-header"><h4>AI Resolution Rate</h4><span class="report-badge">KPI</span></div>
<div class="report-card-body"><div class="kpi-display">
    <div class="kpi-main"><span class="kpi-value">{rate:.0}%</span></div>
    <div class="kpi-details">
        <div class="kpi-detail-item"><span class="detail-label">AI Resolved</span><span class="detail-value">{ai}</span></div>
        <div class="kpi-detail-item"><span class="detail-label">Total</span><span class="detail-value">{total}</span></div>
    </div>
</div></div>"##
    ))
}
pub async fn support_by_category(
    State(state): State<Arc<ReportsState>>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = (state.default_bot)(&mut conn);

    let rows: Vec<CountRow> = count_rows(
        &mut conn,
        &format!(
            "SELECT COALESCE(category, 'Uncategorized') AS label, COUNT(*)::bigint AS count
             FROM support_tickets WHERE branch_id = '{branch}' GROUP BY label ORDER BY count DESC LIMIT 6"
        ),
    );
    let max = rows.iter().map(|r| r.count).max().unwrap_or(1).max(1);

    let mut bars = String::new();
    for r in rows {
        let pct = (r.count as f64 / max as f64) * 100.0;
        bars.push_str(&format!(
            r#"<div class="bar-row"><span class="bar-label">{label}</span><div class="bar-track"><div class="bar-fill" style="width:{pct:.0}%"></div></div><span class="bar-value">{count}</span></div>"#,
            label = html_escape(&r.label),
            count = r.count,
        ));
    }

    Html(format!(
        r##"<div class="report-card-header"><h4>Tickets by Category</h4><span class="report-badge">Chart</span></div>
<div class="report-card-body"><div class="horizontal-bars">{bars}</div></div>"##
    ))
}
pub async fn support_by_priority(
    State(state): State<Arc<ReportsState>>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = (state.default_bot)(&mut conn);

    let rows: Vec<CountRow> = count_rows(
        &mut conn,
        &format!(
            "SELECT COALESCE(priority, 'unknown') AS label, COUNT(*)::bigint AS count
             FROM support_tickets WHERE branch_id = '{branch}' GROUP BY label ORDER BY count DESC LIMIT 5"
        ),
    );

    let mut items = String::new();
    for r in rows {
        let color = match r.label.as_str() {
            "critical" | "urgent" => "#ef4444",
            "high" => "#f59e0b",
            "medium" | "normal" => "#3b82f6",
            _ => "#6b7280",
        };
        items.push_str(&format!(
            r#"<div class="priority-item"><span class="priority-dot" style="background:{color}"></span><span class="priority-label">{label}</span><span class="priority-count">{count}</span></div>"#,
            label = html_escape(&r.label),
            count = r.count,
        ));
    }

    Html(format!(
        r##"<div class="report-card-header"><h4>Tickets by Priority</h4><span class="report-badge">Chart</span></div>
<div class="report-card-body"><div class="priority-list">{items}</div></div>"##
    ))
}
pub async fn support_resolution_time(
    State(state): State<Arc<ReportsState>>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = (state.default_bot)(&mut conn);

    let avg: Option<f64> = diesel::sql_query(
        "SELECT AVG(EXTRACT(EPOCH FROM (resolved_at - created_at)) / 3600.0) AS avg
         FROM support_tickets WHERE branch_id = $1 AND resolved_at IS NOT NULL",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .map(|r: AvgRow| r.avg)
    .ok()
    .flatten();

    let display = match avg {
        Some(h) if h < 24.0 => format!("{h:.1}h"),
        Some(h) => format!("{:.1}d", h / 24.0),
        None => "—".to_string(),
    };

    Html(format!(
        r##"<div class="report-card-header"><h4>Avg Resolution Time</h4><span class="report-badge">KPI</span></div>
<div class="report-card-body"><div class="kpi-display"><div class="kpi-main"><span class="kpi-value">{display}</span></div></div></div>"##
    ))
}
pub(super) fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
pub fn configure_reports_routes() -> axum::Router<Arc<ReportsState>> {
    use axum::routing::get;
    axum::Router::new()
        .route("/api/reports/xrm/pipeline", get(xrm_pipeline))
        .route("/api/reports/xrm/conversion", get(xrm_conversion))
        .route("/api/reports/xrm/won-lost", get(xrm_won_lost))
        .route("/api/reports/xrm/forecast", get(xrm_forecast))
        .route("/api/reports/billing/aging", get(billing_aging))
        .route("/api/reports/billing/monthly", get(billing_monthly))
        .route("/api/reports/billing/payments", get(billing_payments))
        .route("/api/reports/billing/receipts", get(billing_receipts))
        .route("/api/reports/billing/revenue", get(billing_revenue))
        .route("/api/reports/support/ai-rate", get(support_ai_rate))
        .route("/api/reports/support/by-category", get(support_by_category))
        .route("/api/reports/support/by-priority", get(support_by_priority))
        .route("/api/reports/support/resolution-time", get(support_resolution_time))
}
