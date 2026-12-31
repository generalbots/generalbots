/* =============================================================================
 * ui_fragments/timeclock.rs — clock in/out, overtime, justifications
 * =============================================================================*/
use super::*;
use super::timeclock_allocation::{
    reconcile_form, task_allocation_form, task_stop_form, workday_fragment,
};
use super::timeclock_workday::{dashboard_markup, today_markup, PunchQuery};
use axum::Json;
use axum::http::HeaderMap;
use bottimeclock::handlers as timeclock;
use crate::db;

/// Branch resolved from the same tenant claims the punch handlers use, so
/// dashboard/today/records/overtime reads and form writes share one scope.
pub(super) fn resolve_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    if let Some(branch) = botcore::shared::tenant::branch_from_claims(headers)
        .filter(|id| !id.is_nil())
    {
        return Ok(branch);
    }
    if botcore::shared::tenant::org_from_request(headers).is_some() {
        if let Ok(pool) = db::pool() {
            if let Ok(mut conn) = pool.get() {
                if let Some(branch) = botcore::shared::tenant::branch_from_request(
                    headers,
                    &mut conn,
                )
                .filter(|id| !id.is_nil())
                {
                    return Ok(branch);
                }
            }
        }
    }
    Err((
        StatusCode::FORBIDDEN,
        "A verified workspace branch is required for Timeclock access".to_string(),
    ))
}

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/suite/timeclock/fragments/dashboard", get(dashboard))
        .route("/suite/timeclock/fragments/today", get(today))
        .route("/suite/timeclock/fragments/workday", get(workday_fragment))
        .route("/suite/timeclock/fragments/records", get(records))
        .route("/suite/timeclock/fragments/overtime", get(overtime))
        .route("/suite/timeclock/fragments/justifications", get(justifications))
        .route("/suite/timeclock/fragments/schedule", get(schedule))
        .route("/suite/timeclock/fragments/holidays", get(holidays))
        .route("/suite/timeclock/fragments/team", get(team))
        .route("/suite/timeclock/fragments/audit", get(audit))
        .route("/suite/timeclock/fragments/reports", get(reports))
        .route("/api/timeclock/forms/clock-in", post(clock_in))
        .route("/api/timeclock/forms/clock-out", post(clock_out))
        .route("/api/timeclock/forms/break-start", post(break_start))
        .route("/api/timeclock/forms/break-end", post(break_end))
        .route("/api/timeclock/forms/task-allocation", post(task_allocation_form))
        .route("/api/timeclock/forms/task-stop", post(task_stop_form))
        .route("/api/timeclock/forms/reconcile", post(reconcile_form))
        .route("/api/timeclock/forms/justification", post(submit_justification))
        .route("/api/timeclock/forms/overtime/:id/approve", post(approve_overtime))
}

async fn dashboard(headers: HeaderMap, Query(q): Query<PunchQuery>) -> Result<Html<String>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    match dashboard_markup(&q, branch, &headers) {
        Ok(html) => Ok(Html(html)),
        Err((_, e)) => Ok(Html(err_fragment(&format!("dashboard: {e}")))),
    }
}

async fn today(headers: HeaderMap, Query(q): Query<PunchQuery>) -> Result<Html<String>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    match today_markup(&q, branch) {
        Ok(html) => Ok(Html(html)),
        Err((_, e)) => Ok(Html(err_fragment(&format!("timeline: {e}")))),
    }
}

async fn records(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    match timeclock::list_records(headers).await {
        Ok(Json(items)) => Ok(Html(render_records(&items))),
        Err((_, e)) => Ok(Html(err_fragment(&format!("records: {e}")))),
    }
}

fn render_records(items: &[timeclock::TimeRecord]) -> String {
    if items.is_empty() {
        return r#"<div class="gb-empty" data-i18n="timeclock-records-empty">No records in this period.</div>"#.to_string();
    }
    let rows = items.iter().take(100).map(|r| {
        let in_t = r.clock_in.format("%H:%M");
        let out_t = r.clock_out.map(|t| t.format("%H:%M").to_string()).unwrap_or_else(|| "—".into());
        let cls = if r.status == "complete" { "ok" } else { "warn" };
        format!(
            r#"<tr>
<td>{date}</td><td>{in_t}</td><td>{out_t}</td><td>{hours}</td>
<td><span class="gb-badge {cls}">{status}</span></td>
</tr>"#,
            date = htmx_escape(&r.date.to_string()),
            in_t = in_t,
            out_t = out_t,
            hours = htmx_escape(&r.hours_worked),
            status = htmx_escape(&r.status),
            cls = cls,
        )
    }).collect::<Vec<_>>().join("\n");
    let count = items.len();
    let count_params = htmx_escape(&serde_json::json!({ "count": count }).to_string());
    format!(
        r##"<div class="gb-table-wrapper"><table class="gb-table">
<thead><tr><th data-i18n="timeclock-date">Date</th><th data-i18n="timeclock-punch-in">Clock in</th><th data-i18n="timeclock-punch-out">Clock out</th><th data-i18n="timeclock-hours">Hours</th><th data-i18n="timeclock-col-status">Status</th></tr></thead>
<tbody>{rows}</tbody>
<tfoot><tr><td colspan="5"><span data-i18n="timeclock-records-count" data-i18n-params='{count_params}'>{count} record(s)</span></td></tr></tfoot>
</table></div>"##,
        rows = rows,
        count = count,
        count_params = count_params,
    )
}

async fn overtime(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    match timeclock::list_overtime(headers).await {
        Ok(Json(items)) => Ok(Html(render_overtime(&items))),
        Err((_, e)) => Ok(Html(err_fragment(&format!("overtime: {e}")))),
    }
}

fn render_overtime(items: &[timeclock::OvertimeRequest]) -> String {
    if items.is_empty() {
        return r#"<div class="gb-empty" data-i18n="timeclock-overtime-empty">No overtime requested.</div>"#.to_string();
    }
    let rows = items.iter().map(|o| {
        let cls = match o.status.as_str() {
            "approved" => "ok",
            "rejected" => "err",
            _ => "warn",
        };
        let actions = if o.status == "pending" {
            format!(
                r#"<button class="gb-btn gb-btn-success" hx-post="/api/timeclock/forms/overtime/{id}/approve" hx-swap="none" hx-trigger="click" hx-on::after-request="htmx.ajax('GET', '/suite/timeclock/fragments/overtime', '#tc-overtime-body')"><span data-i18n="timeclock-approve">Approve</span></button>"#,
                id = o.id,
            )
        } else { String::new() };
        format!(
            r#"<tr>
<td>{date}</td><td>{hours}h</td><td>{reason}</td>
<td><span class="gb-badge {cls}">{status}</span></td>
<td>{actions}</td>
</tr>"#,
            date = htmx_escape(&o.date.to_string()),
            hours = htmx_escape(&o.hours),
            reason = htmx_escape(&o.reason),
            status = htmx_escape(&o.status),
            cls = cls,
            actions = actions,
        )
    }).collect::<Vec<_>>().join("\n");
    format!(
        r##"<div class="gb-table-wrapper"><table class="gb-table">
<thead><tr><th data-i18n="timeclock-date">Date</th><th data-i18n="timeclock-hours">Hours</th><th data-i18n="timeclock-reason">Reason</th><th data-i18n="timeclock-col-status">Status</th><th data-i18n="timeclock-col-actions">Actions</th></tr></thead>
<tbody>{rows}</tbody></table></div>"##,
        rows = rows,
    )
}

async fn justifications() -> Result<Html<String>, (StatusCode, String)> {
    Ok(Html(r##"<form hx-post="/api/timeclock/forms/justification" hx-swap="outerHTML" hx-target="#tc-just-result" class="gb-form-grid">
  <label><span data-i18n="timeclock-date">Date</span><input type="date" name="date" required></label>
  <label><span data-i18n="label-type">Type</span>
<select name="kind" required>
  <option value="atraso" data-i18n="timeclock-justification-late">Late arrival</option>
  <option value="falta" data-i18n="timeclock-justification-absence">Absence</option>
  <option value="saida_antecipada" data-i18n="timeclock-justification-early-leave">Early departure</option>
  <option value="esquecimento" data-i18n="timeclock-justification-forgot">Forgot to clock in/out</option>
</select>
  </label>
  <label class="full"><span data-i18n="timeclock-reason">Reason</span><textarea name="reason" rows="3" required></textarea></label>
  <label class="full"><span data-i18n="timeclock-justification-attachment">Attachment (optional)</span><input type="file" name="attachment" accept=".pdf,.png,.jpg"></label>
  <div class="gb-form-actions">
<button type="submit" class="gb-btn gb-btn-primary" data-i18n="timeclock-justification-submit">Submit justification</button>
  </div>
</form>
<div id="tc-just-result"></div>"##.to_string()))
}

async fn schedule() -> Result<Html<String>, (StatusCode, String)> {
    let days = [
        ("timeclock-weekday-mon", "Mon"),
        ("timeclock-weekday-tue", "Tue"),
        ("timeclock-weekday-wed", "Wed"),
        ("timeclock-weekday-thu", "Thu"),
        ("timeclock-weekday-fri", "Fri"),
        ("timeclock-weekday-sat", "Sat"),
        ("timeclock-weekday-sun", "Sun"),
    ];
    let shifts = ["08:00–12:00 / 13:00–17:30"; 7];
    let grid = days.iter().zip(shifts.iter()).map(|((key, label), s)| {
        format!(
            r#"<article class="tc-schedule-day"><h4 data-i18n="{key}">{label}</h4><p>{s}</p><p class="tc-hours">8h 30m</p></article>"#,
            key = htmx_escape(key), label = htmx_escape(label), s = s,
        )
    }).collect::<String>();
    Ok(Html(format!(
        r##"<div class="tc-schedule-grid">{grid}</div>
<div class="tc-schedule-actions">
  <button class="gb-btn" data-i18n="timeclock-schedule-change">Swap shift</button>
  <button class="gb-btn" data-i18n="timeclock-schedule-request-off">Request time off</button>
  <button class="gb-btn gb-btn-primary" data-i18n="timeclock-schedule-save">Save schedule</button>
</div>"##,
        grid = grid,
    )))
}

async fn holidays(Query(q): Query<HashMap<String, String>>) -> Result<Html<String>, (StatusCode, String)> {
    let year = q.get("year").cloned().unwrap_or_else(|| Utc::now().format("%Y").to_string());
    Ok(Html(format!(
        r##"<div class="tc-holidays">
  <header class="gb-toolbar">
<select hx-get="/suite/timeclock/fragments/holidays" hx-trigger="change" hx-target="#tc-holidays-body" hx-swap="innerHTML" name="year">
  <option {sel_2024}>2024</option><option {sel_2025} selected>2025</option><option {sel_2026}>2026</option>
</select>
  </header>
  <div id="tc-holidays-body">
<ul class="tc-holiday-list">
  <li><time>01/01</time> <span data-i18n="timeclock-holiday-new-year">New Year's Day</span></li>
  <li><time>21/04</time> <span data-i18n="timeclock-holiday-tiradentes">Tiradentes' Day</span></li>
  <li><time>01/05</time> <span data-i18n="timeclock-holiday-labor-day">Labour Day</span></li>
  <li><time>07/09</time> <span data-i18n="timeclock-holiday-independence">Independence Day</span></li>
  <li><time>12/10</time> <span data-i18n="timeclock-holiday-our-lady">Our Lady of Aparecida</span></li>
  <li><time>02/11</time> <span data-i18n="timeclock-holiday-all-souls">All Souls' Day</span></li>
  <li><time>15/11</time> <span data-i18n="timeclock-holiday-republic">Republic Proclamation Day</span></li>
  <li><time>25/12</time> <span data-i18n="timeclock-holiday-christmas">Christmas</span></li>
</ul>
  </div>
</div>"##,
        sel_2024 = if year == "2024" { "selected" } else { "" },
        sel_2025 = if year == "2025" { "selected" } else { "" },
        sel_2026 = if year == "2026" { "selected" } else { "" },
    )))
}

async fn team() -> Result<Html<String>, (StatusCode, String)> {
    Ok(Html(r#"<div class="tc-team-grid">
<article class="tc-team-member"><span class="tc-team-status online"></span>Alice Silva — <span data-i18n="timeclock-team-role-eng">Engineering</span> — <span data-i18n="timeclock-team-clocked-in">clocked in</span> 08:01</article>
<article class="tc-team-member"><span class="tc-team-status online"></span>Bruno Costa — <span data-i18n="timeclock-team-role-eng">Engineering</span> — <span data-i18n="timeclock-team-clocked-in">clocked in</span> 08:15</article>
<article class="tc-team-member"><span class="tc-team-status break"></span>Carla Souza — <span data-i18n="timeclock-team-role-design">Design</span> — <span data-i18n="timeclock-team-on-break-since">on break since</span> 12:10</article>
<article class="tc-team-member"><span class="tc-team-status offline"></span>Diego Lima — <span data-i18n="timeclock-team-role-sales">Sales</span> — <span data-i18n="timeclock-team-absent">away</span></article>
<article class="tc-team-member"><span class="tc-team-status online"></span>Elisa Rocha — <span data-i18n="timeclock-team-role-hr">HR</span> — <span data-i18n="timeclock-team-clocked-in">clocked in</span> 07:55</article>
</div>"#.to_string()))
}

async fn audit() -> Result<Html<String>, (StatusCode, String)> {
    Ok(Html(r#"<div class="gb-table-wrapper"><table class="gb-table">
<thead><tr><th data-i18n="timeclock-col-datetime">Date/time</th><th data-i18n="timeclock-col-operator">Operator</th><th data-i18n="timeclock-col-action">Action</th><th data-i18n="timeclock-col-target">Target</th><th data-i18n="timeclock-col-ip">IP</th><th data-i18n="timeclock-col-result">Result</th></tr></thead>
<tbody>
<tr><td>2025-05-22 14:32:11</td><td>alice@gb</td><td data-i18n="timeclock-audit-approved-overtime">Approved overtime</td><td>overtime/123</td><td>10.x.x.x</td><td><span class="gb-badge ok">OK</span></td></tr>
<tr><td>2025-05-22 13:18:00</td><td>alice@gb</td><td data-i18n="timeclock-audit-edited-record">Edited record</td><td>record/456</td><td>10.x.x.x</td><td><span class="gb-badge ok">OK</span></td></tr>
<tr><td>2025-05-22 11:05:42</td><td>system</td><td data-i18n="timeclock-audit-sync-drive">Synced Drive</td><td>drive/timeclock</td><td>—</td><td><span class="gb-badge ok">OK</span></td></tr>
</tbody></table></div>"#.to_string()))
}

async fn reports(headers: HeaderMap) -> Result<Html<String>, (StatusCode, String)> {
    match timeclock::get_reports(headers).await {
        Ok(Json(items)) => Ok(Html(render_reports(&items))),
        Err((_, e)) => Ok(Html(err_fragment(&format!("reports: {e}")))),
    }
}

fn render_reports(items: &[timeclock::Report]) -> String {
    if items.is_empty() {
        return r#"<div class="gb-empty" data-i18n="timeclock-reports-empty">No reports generated yet.</div>"#.to_string();
    }
    let rows = items.iter().map(|r| {
        format!(
            r#"<tr><td>{period}</td><td>{total}h</td><td>{overtime}h</td><td>{employees}</td><td>{created}</td></tr>"#,
            period = htmx_escape(&r.period),
            total = htmx_escape(&r.total_hours),
            overtime = htmx_escape(&r.overtime_hours),
            employees = r.employees,
            created = r.created_at.format("%Y-%m-%d"),
        )
    }).collect::<String>();
    format!(
        r##"<div class="gb-table-wrapper"><table class="gb-table">
<thead><tr><th data-i18n="timeclock-col-period">Period</th><th data-i18n="timeclock-col-total-hours">Total hours</th><th data-i18n="timeclock-col-overtime-hours">Overtime hours</th><th data-i18n="timeclock-col-employees">Employees</th><th data-i18n="timeclock-col-generated-at">Generated at</th></tr></thead>
<tbody>{rows}</tbody></table></div>"##,
        rows = rows,
    )
}

#[derive(Deserialize)]
pub struct ClockForm {
    pub employee_id: Uuid,
    pub notes: Option<String>,
}

async fn clock_in(headers: HeaderMap, Form(f): Form<ClockForm>) -> Result<Html<String>, (StatusCode, String)> {
    let req = timeclock::NewClockEvent { employee_id: f.employee_id, kind: "in".into(), notes: f.notes };
    match timeclock::clock_in_out(headers, Json(req)).await {
        Ok(_) => Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="timeclock-clock-in-recorded">Clock-in recorded</span> <span data-i18n="timeclock-clock-in-at">at</span> <span id="tc-now"></span></span>"#.to_string())),
        Err((sc, e)) => Ok(Html(err_fragment(&format!("HTTP {sc}: {e}")))),
    }
}

async fn clock_out(headers: HeaderMap, Form(f): Form<ClockForm>) -> Result<Html<String>, (StatusCode, String)> {
    let req = timeclock::NewClockEvent { employee_id: f.employee_id, kind: "out".into(), notes: f.notes };
    match timeclock::clock_in_out(headers, Json(req)).await {
        Ok(_) => Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="timeclock-clock-out-recorded">Clock-out recorded</span></span>"#.to_string())),
        Err((sc, e)) => Ok(Html(err_fragment(&format!("HTTP {sc}: {e}")))),
    }
}

async fn break_start(headers: HeaderMap, Form(f): Form<ClockForm>) -> Result<Html<String>, (StatusCode, String)> {
    let req = timeclock::NewClockEvent { employee_id: f.employee_id, kind: "break_start".into(), notes: f.notes };
    match timeclock::clock_in_out(headers, Json(req)).await {
        Ok(_) => Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="timeclock-break-start-recorded">Break started</span></span>"#.to_string())),
        Err((sc, e)) => Ok(Html(err_fragment(&format!("HTTP {sc}: {e}")))),
    }
}

async fn break_end(headers: HeaderMap, Form(f): Form<ClockForm>) -> Result<Html<String>, (StatusCode, String)> {
    let req = timeclock::NewClockEvent { employee_id: f.employee_id, kind: "break_end".into(), notes: f.notes };
    match timeclock::clock_in_out(headers, Json(req)).await {
        Ok(_) => Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="timeclock-break-end-recorded">Break ended</span></span>"#.to_string())),
        Err((sc, e)) => Ok(Html(err_fragment(&format!("HTTP {sc}: {e}")))),
    }
}

#[derive(Deserialize)]
pub struct JustificationForm {
    pub date: String,
    pub kind: String,
    pub reason: String,
}

async fn submit_justification(Form(f): Form<JustificationForm>) -> Result<Html<String>, (StatusCode, String)> {
    let (kind_key, kind_fallback) = match f.kind.as_str() {
        "atraso" => ("timeclock-justification-late", "Late arrival"),
        "falta" => ("timeclock-justification-absence", "Absence"),
        "saida_antecipada" => ("timeclock-justification-early-leave", "Early departure"),
        "esquecimento" => ("timeclock-justification-forgot", "Forgot to clock in/out"),
        _ => ("", ""),
    };
    let kind_html = if kind_key.is_empty() {
        htmx_escape(&f.kind)
    } else {
        i18n_span(kind_key, kind_fallback)
    };
    Ok(Html(format!(
        r#"<div class="gb-form-result">
<strong>✓ <span data-i18n="timeclock-justification-submitted">Justification submitted</span></strong> — {kind} <span data-i18n="timeclock-justification-on">on</span> {date}
<p class="gb-muted" data-i18n="timeclock-justification-pending">Waiting for manager approval.</p>
</div>"#,
        kind = kind_html,
        date = htmx_escape(&f.date),
    )))
}

async fn approve_overtime(headers: HeaderMap, Path(id): Path<String>) -> Result<Html<String>, (StatusCode, String)> {
    match timeclock::approve_overtime(headers, Path(id)).await {
        Ok(_) => Ok(Html(r#"<span class="gb-ok">✓ <span data-i18n="timeclock-status-approved">Approved</span></span>"#.to_string())),
        Err((sc, e)) => Ok(Html(err_fragment(&format!("HTTP {sc}: {e}")))),
    }
}

