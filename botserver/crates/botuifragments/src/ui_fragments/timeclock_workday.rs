//! Workday rendering for the time-clock fragments (#3534).
//!
//! Kept separate from the route module so the timeline has one implementation
//! shared by the dashboard and the standalone `today` endpoint.

use super::*;
use axum::http::HeaderMap;
use botclock::punch::PunchKind;
use botclock::workday::WorkdayTimeline;

/// Query parameters shared by the dashboard and today fragments.
#[derive(Debug, Default, Deserialize)]
pub struct PunchQuery {
    pub employee_id: Option<String>,
}

fn parse_employee(q: &PunchQuery) -> Option<Uuid> {
    q.employee_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|raw| Uuid::parse_str(raw).ok())
}

fn timeline_for(branch: Uuid, employee_id: Uuid) -> Result<WorkdayTimeline, (StatusCode, String)> {
    let now = Utc::now();
    let day = bottimeclock::workday_date_for(branch, employee_id, now)?;
    bottimeclock::timeline_for_day(branch, employee_id, day)
}

fn format_minutes(minutes: i64) -> String {
    let minutes = minutes.max(0);
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}

fn punch_label(kind: PunchKind) -> (&'static str, &'static str) {
    match kind {
        PunchKind::In => ("timeclock-punch-in", "Clock in"),
        PunchKind::Out => ("timeclock-punch-out", "Clock out"),
        PunchKind::BreakStart => ("timeclock-break-start", "Start break"),
        PunchKind::BreakEnd => ("timeclock-break-end", "End break"),
    }
}

fn punch_route(kind: PunchKind) -> &'static str {
    match kind {
        PunchKind::In => "/api/timeclock/forms/clock-in",
        PunchKind::Out => "/api/timeclock/forms/clock-out",
        PunchKind::BreakStart => "/api/timeclock/forms/break-start",
        PunchKind::BreakEnd => "/api/timeclock/forms/break-end",
    }
}

fn punch_class(kind: PunchKind) -> &'static str {
    match kind {
        PunchKind::In => "tc-btn tc-btn-success",
        PunchKind::Out => "tc-btn tc-btn-danger",
        PunchKind::BreakStart => "tc-btn tc-btn-warn",
        PunchKind::BreakEnd => "tc-btn tc-btn-secondary",
    }
}

fn action_button(employee_id: Uuid, kind: PunchKind, primary: bool) -> String {
    let (key, fallback) = punch_label(kind);
    let class = if primary {
        punch_class(kind)
    } else {
        "tc-btn"
    };
    format!(
        r##"<button type="button" class="{class}" hx-post="{route}" hx-vals='{{"employee_id":"{employee}"}}' hx-target="#tc-punch-status" hx-swap="innerHTML" hx-on::after-request="document.body.dispatchEvent(new CustomEvent('tc-punch-changed'))" data-i18n="{key}">{fallback}</button>"##,
        class = class,
        route = punch_route(kind),
        employee = employee_id,
        key = key,
        fallback = fallback,
    )
}

fn render_actions(employee_id: Uuid, timeline: &WorkdayTimeline) -> String {
    let mut buttons = vec![action_button(employee_id, timeline.next_kind, true)];
    buttons.extend(
        timeline
            .alternatives
            .iter()
            .map(|kind| action_button(employee_id, *kind, false)),
    );
    format!(
        r#"<div class="tc-quick-actions"><h4 data-i18n="timeclock-next-punch">Next punch</h4>{buttons}</div>"#,
        buttons = buttons.join(""),
    )
}

fn render_kpis(timeline: &WorkdayTimeline) -> String {
    let (next_key, next_fallback) = punch_label(timeline.next_kind);
    let (state_key, state_fallback) = if timeline.open_since.is_some() {
        ("timeclock-day-open", "On the clock")
    } else {
        ("timeclock-day-closed", "Day complete")
    };
    format!(
        r#"<div class="tc-kpi-grid">
<article class="tc-kpi"><span class="tc-kpi-label" data-i18n="timeclock-worked-today">Worked today</span><span class="tc-kpi-value blue">{worked}</span></article>
<article class="tc-kpi"><span class="tc-kpi-label" data-i18n="timeclock-break-today">Break today</span><span class="tc-kpi-value orange">{break_time}</span></article>
<article class="tc-kpi"><span class="tc-kpi-label" data-i18n="timeclock-day-state">Day status</span><span class="tc-kpi-value green" data-i18n="{state_key}">{state_fallback}</span></article>
<article class="tc-kpi"><span class="tc-kpi-label" data-i18n="timeclock-next-punch">Next punch</span><span class="tc-kpi-value" data-i18n="{next_key}">{next_fallback}</span></article>
</div>"#,
        worked = format_minutes(timeline.worked_min),
        break_time = format_minutes(timeline.break_min),
        state_key = state_key,
        state_fallback = state_fallback,
        next_key = next_key,
        next_fallback = next_fallback,
    )
}

fn render_timeline(timeline: &WorkdayTimeline) -> String {
    if timeline.entries.is_empty() {
        return r#"<ol class="tc-timeline"><li class="tc-tl-pending" data-i18n="timeclock-timeline-empty">No punches yet today.</li></ol>"#.to_string();
    }
    let items = timeline
        .entries
        .iter()
        .map(|entry| {
            let (key, fallback) = punch_label(entry.kind);
            let class = match entry.kind {
                PunchKind::In => "tc-tl-in",
                PunchKind::Out => "tc-tl-out",
                PunchKind::BreakStart => "tc-tl-break",
                PunchKind::BreakEnd => "tc-tl-break-end",
            };
            let detail = if entry.since_previous_min > 0 {
                format!(" <span class=\"tc-tl-since\">+{}</span>", entry.since_previous_min)
            } else {
                String::new()
            };
            format!(
                r#"<li class="{class}"><time>{clock}</time><span data-i18n="{key}">{fallback}</span>{detail}</li>"#,
                class = class,
                clock = entry.at.format("%H:%M"),
                key = key,
                fallback = fallback,
                detail = detail,
            )
        })
        .collect::<String>();
    format!(
        r#"<ol class="tc-timeline">{items}<li class="tc-tl-pending"><span data-i18n="timeclock-next-punch">Next punch</span>: <span data-i18n="{key}">{fallback}</span></li></ol>"#,
        items = items,
        key = punch_label(timeline.next_kind).0,
        fallback = punch_label(timeline.next_kind).1,
    )
}

fn no_employee() -> String {
    r#"<div class="gb-empty" data-i18n="timeclock-select-employee">Select an employee to see the next punch.</div>"#.to_string()
}

/// Full dashboard body: totals, the next valid punch and the day timeline.
pub(super) fn dashboard_markup(
    q: &PunchQuery,
    branch: Uuid,
    headers: &HeaderMap,
) -> Result<String, (StatusCode, String)> {
    let Some(employee_id) = parse_employee(q) else {
        return Ok(no_employee());
    };
    let timeline = timeline_for(branch, employee_id)?;
    let allocation_html = super::timeclock_allocation::workday_markup(headers, branch, q);
    Ok(format!(
        r##"<section class="tc-dashboard" hx-get="/suite/timeclock/fragments/dashboard" hx-trigger="every 30s, tc-punch-changed from:body" hx-swap="outerHTML" hx-include="#tc-punch-employee, #tc-punch-employee-manual">
{kpis}
{actions}
{allocation_html}
<section class="tc-today-events" hx-get="/suite/timeclock/fragments/today" hx-trigger="load, every 30s" hx-swap="innerHTML" hx-include="#tc-punch-employee, #tc-punch-employee-manual">
<h3 data-i18n="timeclock-timeline-title">Workday timeline</h3>
{timeline_html}
</section>
</section>"##,
        kpis = render_kpis(&timeline),
        actions = render_actions(employee_id, &timeline),
        allocation_html = allocation_html,
        timeline_html = render_timeline(&timeline),
    ))
}

/// The reconciled timeline on its own, for the auto-refreshing region.
pub(super) fn today_markup(q: &PunchQuery, branch: Uuid) -> Result<String, (StatusCode, String)> {
    let Some(employee_id) = parse_employee(q) else {
        return Ok(no_employee());
    };
    let timeline = timeline_for(branch, employee_id)?;
    Ok(format!(
        r#"<h3 data-i18n="timeclock-timeline-title">Workday timeline</h3>{timeline_html}"#,
        timeline_html = render_timeline(&timeline),
    ))
}
