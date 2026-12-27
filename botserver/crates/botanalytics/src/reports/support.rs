use super::*;
use super::billing_payments::html_escape;

// ── Support reports ─────────────────────────────────────────────────────────
pub async fn support_ai_rate(
    State(state): State<Arc<ReportsState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = resolve_report_branch(&state, &headers, &user, &mut conn);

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
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = resolve_report_branch(&state, &headers, &user, &mut conn);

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
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = resolve_report_branch(&state, &headers, &user, &mut conn);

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
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(String::new());
    };
    let branch = resolve_report_branch(&state, &headers, &user, &mut conn);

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
