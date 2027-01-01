//! Workday task-allocation fragment for the Timeclock app (#4532).
//!
//! Lives beside `timeclock_workday.rs` so the dashboard keeps one reconciled
//! workday view: assigned/unassigned minutes, running task, task rows and the
//! explicit start/switch/stop controls.

use axum::extract::{Form, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Html;
use botcore::shared::tenant::user_id_from_request;
use serde::Deserialize;
use uuid::Uuid;

use bottimeclock::workday_service::{
    list_available_tasks, reconcile_workday_for_user, set_task_allocation,
    workday_view_for_user,
};
use bottimeclock::workday_view::{
    AllocationError, TaskAllocationRequest, TaskOption, WorkdayView,
};

use bottimeclock::handlers::resolve_branch;
use super::{htmx_escape, timeclock_workday::PunchQuery};


fn parse_employee(q: &PunchQuery) -> Option<Uuid> {
    q.employee_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|raw| Uuid::parse_str(raw).ok())
}

fn format_minutes(minutes: i64) -> String {
    let minutes = minutes.max(0);
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}

fn short_ref(id: Uuid) -> String {
    id.to_string().chars().take(8).collect()
}

fn status_key(status: &str) -> (&'static str, &'static str) {
    match status {
        "open_shift" => ("timeclock-allocation-open", "Open shift (provisional)"),
        "break" => ("timeclock-allocation-break", "Break (not counted as work)"),
        "confirmed" => ("timeclock-allocation-confirmed", "Confirmed"),
        _ => ("timeclock-allocation-unassigned", "Unallocated"),
    }
}

fn task_link(task_id: Uuid, title: Option<&str>, project_id: Option<Uuid>) -> String {
    let mut label = title
        .map(str::to_string)
        .unwrap_or_else(|| short_ref(task_id));
    label.push_str(&format!(" · {}", short_ref(task_id)));
    if let Some(project_id) = project_id {
        label.push_str(&format!(" / {}", short_ref(project_id)));
    }
    format!(
        r##"<a class="tc-alloc-task-link" href="/tasks?task_id={id}" aria-label="Open task" data-i18n-aria-label="timeclock-allocation-open-task">{label}</a>"##,
        id = task_id,
        label = htmx_escape(&label),
    )
}

fn hidden_field(name: &str, value: &str) -> String {
    format!(
        r#"<input type="hidden" name="{name}" value="{value}" />"#,
        name = name,
        value = htmx_escape(value),
    )
}

fn task_options(tasks: &[TaskOption]) -> String {
    let mut options = String::from(
        r#"<option value="" data-i18n="timeclock-allocation-choose-task">Choose a task…</option>"#,
    );
    for task in tasks {
        let mut label = format!("{} · {}", task.title, short_ref(task.task_id));
        if let Some(project_id) = task.project_id {
            label.push_str(&format!(" / {}", short_ref(project_id)));
        }
        options.push_str(&format!(
            r#"<option value="{id}">{label}</option>"#,
            id = task.task_id,
            label = htmx_escape(&label),
        ));
    }
    options
}

fn allocations_table(view: &WorkdayView) -> String {
    if view.allocations.is_empty() {
        return r#"<p class="tc-alloc-empty" data-i18n="timeclock-allocation-none">No task selected; time stays unallocated until you pick a task.</p>"#.to_string();
    }
    let rows = view
        .allocations
        .iter()
        .map(|row| {
            let (key, fallback) = status_key(row.status.as_str());
            format!(
                r#"<tr data-task-id="{id}"><td>{task}</td><td class="tc-alloc-minutes">{minutes}</td><td><span class="tc-alloc-badge" data-status="{status}"><span data-i18n="{key}">{fallback}</span></span></td></tr>"#,
                id = row.task_id,
                task = task_link(row.task_id, row.title.as_deref(), row.project_id),
                minutes = format_minutes(i64::from(row.minutes)),
                status = row.status.as_str(),
                key = key,
                fallback = fallback,
            )
        })
        .collect::<String>();
    format!(
        r#"<table class="tc-alloc-table"><thead><tr><th data-i18n="timeclock-allocation-task">Task</th><th data-i18n="timeclock-allocation-minutes">Minutes</th><th data-i18n="timeclock-allocation-state">Status</th></tr></thead><tbody>{rows}</tbody></table>"#,
        rows = rows,
    )
}

fn running_block(view: &WorkdayView, hidden_common: &str) -> String {
    let Some(running) = view.running_task.as_ref() else {
        return String::new();
    };
    let mut html = format!(
        r#"<div class="tc-alloc-running" role="group" aria-label="Running task" data-i18n-aria-label="timeclock-allocation-running"><span class="tc-alloc-label" data-i18n="timeclock-allocation-running">Running task</span><strong class="tc-alloc-running-name">{task}</strong>"#,
        task = task_link(running.task_id, running.title.as_deref(), running.project_id),
    );
    if !running.available {
        html.push_str(r#"<p class="tc-alloc-warning" role="status" data-i18n="timeclock-allocation-task-unavailable">This task is no longer available. Choose another task; you can still stop the current task.</p>"#);
    }
    if view.can_allocate {
        html.push_str(&format!(
            r##"<form class="tc-alloc-form" hx-post="/api/timeclock/forms/task-stop" hx-target="#tc-workday-allocation" hx-swap="outerHTML" hx-disabled-elt="button">{hidden_common}<button type="submit" class="tc-btn tc-btn-danger" data-i18n="timeclock-allocation-stop">Stop task</button></form>"##
        ));
    }
    html.push_str("</div>");
    html
}

fn action_block(
    headers: &HeaderMap,
    branch: Uuid,
    view: &WorkdayView,
    hidden_common: &str,
) -> String {
    if view.employee_id.is_none() {
        return String::new();
    }
    if !view.can_allocate {
        let key = view
            .allocation_message_key
            .as_deref()
            .unwrap_or("timeclock-allocation-unlinked");
        let fallback = view
            .allocation_message
            .as_deref()
            .unwrap_or("Your account is not verified for this employee. Attendance is still available, but task hours cannot be credited.");
        return format!(
            r#"<p class="tc-alloc-notice" role="status" aria-live="polite" data-i18n="{key}">{fallback}</p>"#,
            key = key,
            fallback = htmx_escape(fallback),
        );
    }
    if view.on_break {
        return r#"<p class="tc-alloc-notice" role="status" aria-live="polite" data-i18n="timeclock-allocation-on-break">You are on a break. After the break, choose a task to resume.</p>"#.to_string();
    }
    if !view.clocked_in {
        return r#"<p class="tc-alloc-notice" role="status" aria-live="polite" data-i18n="timeclock-allocation-not-clocked-in">Clock in to start tracking task hours.</p>"#.to_string();
    }
    let employee = view.employee_id.unwrap_or_else(Uuid::nil);
    let tasks = list_available_tasks(
        branch,
        user_id_from_request(headers).as_deref(),
        Some(employee),
    )
    .unwrap_or_default();
    format!(
        r##"<form class="tc-alloc-select-form" hx-post="/api/timeclock/forms/task-allocation" hx-target="#tc-workday-allocation" hx-swap="outerHTML" hx-disabled-elt="button">{hidden_common}<label class="tc-field" for="tc-allocation-task"><span data-i18n="timeclock-allocation-task">Task</span><select id="tc-allocation-task" name="task_id">{options}</select></label>
<button type="submit" class="tc-btn tc-btn-primary" data-i18n="timeclock-allocation-start">Start task</button></form>"##,
        hidden_common = hidden_common,
        options = task_options(&tasks),
    )
}

struct FragmentInput<'a> {
    headers: &'a HeaderMap,
    branch: Uuid,
    q: &'a PunchQuery,
    notice: Option<(&'static str, String)>,
}

fn render_fragment(input: FragmentInput<'_>) -> String {
    let Some(employee_id) = parse_employee(input.q) else {
        return String::new();
    };
    let user = user_id_from_request(input.headers);
    let view = match workday_view_for_user(input.branch, user.as_deref(), Some(employee_id), None) {
        Ok(view) => view,
        Err(error) => return render_error(error),
    };
    let notice = match input.notice {
        Some((key, message)) => format!(
            r#"<p class="tc-alloc-notice tc-alloc-notice-error" role="status" aria-live="polite" data-i18n="{key}">{message}</p>"#,
            key = key,
            message = htmx_escape(&message),
        ),
        None => String::new(),
    };
    let pending = if view.pending {
        format!(
            r##"<div class="tc-alloc-pending" role="status" aria-live="polite"><p data-i18n="timeclock-allocation-pending">Downstream update pending; retry reconciliation.</p><form class="tc-alloc-form" hx-post="/api/timeclock/forms/reconcile" hx-target="#tc-workday-allocation" hx-swap="outerHTML" hx-disabled-elt="button">{employee}<button type="submit" class="tc-btn" data-i18n="timeclock-allocation-retry">Retry reconciliation</button></form></div>"##,
            employee = hidden_field("employee_id", &employee_id.to_string()),
        )
    } else {
        String::new()
    };
    let hidden_stop = format!(
        "{}{}{}",
        hidden_field("employee_id", &employee_id.to_string()),
        hidden_field("expected_revision", &view.revision.to_string()),
        hidden_field("source_event_id", &Uuid::new_v4().to_string()),
    );
    let hidden_start = format!(
        "{}{}{}",
        hidden_field("employee_id", &employee_id.to_string()),
        hidden_field("expected_revision", &view.revision.to_string()),
        hidden_field("source_event_id", &Uuid::new_v4().to_string()),
    );
    let running = running_block(&view, &hidden_stop);
    let action = action_block(input.headers, input.branch, &view, &hidden_start);
    let (status_key, status_fallback) = status_key(&view.status);
    format!(
        r##"<section id="tc-workday-allocation" class="tc-workday-allocation" aria-labelledby="tc-workday-allocation-title" hx-get="/suite/timeclock/fragments/workday" hx-trigger="every 30s, tc-workday-changed from:body" hx-swap="outerHTML" hx-include="#tc-punch-employee, #tc-punch-employee-manual">
<header class="tc-alloc-head"><h3 id="tc-workday-allocation-title" data-i18n="timeclock-allocation-title">Task allocations</h3><span class="tc-alloc-status" data-status="{status}"><span data-i18n="{status_key}">{status_fallback}</span></span></header>
{notice}
<div class="tc-alloc-kpis">
<article class="tc-alloc-kpi"><span class="tc-alloc-label" data-i18n="timeclock-allocation-worked">Worked today</span><strong data-worked-minutes="{worked_minutes}">{worked}</strong></article>
<article class="tc-alloc-kpi"><span class="tc-alloc-label" data-i18n="timeclock-allocation-assigned">Assigned today</span><strong>{assigned}</strong></article>
<article class="tc-alloc-kpi"><span class="tc-alloc-label" data-i18n="timeclock-allocation-unassigned">Unallocated</span><strong>{unassigned}</strong></article>
</div>
{running}
{allocations}
{pending}
{action}
</section>"##,
        status = view.status,
        status_key = status_key,
        status_fallback = status_fallback,
        notice = notice,
        worked = format_minutes(view.worked_minutes),
        worked_minutes = view.worked_minutes,
        assigned = format_minutes(i64::from(view.assigned_minutes)),
        unassigned = format_minutes(i64::from(view.unassigned_minutes)),
        running = running,
        allocations = allocations_table(&view),
        pending = pending,
        action = action,
    )
}

fn render_error(error: AllocationError) -> String {
    format!(
        r##"<section id="tc-workday-allocation" class="tc-workday-allocation" aria-labelledby="tc-workday-allocation-title" role="status" aria-live="polite">
<header class="tc-alloc-head"><h3 id="tc-workday-allocation-title" data-i18n="timeclock-allocation-title">Task allocations</h3></header>
<p class="tc-alloc-notice tc-alloc-notice-error" data-i18n="{key}">{message}</p>
</section>"##,
        key = error.message_key,
        message = htmx_escape(&error.message),
    )
}

/// Section appended to the Timeclock dashboard.
pub(super) fn workday_markup(headers: &HeaderMap, branch: Uuid, q: &PunchQuery) -> String {
    render_fragment(FragmentInput {
        headers,
        branch,
        q,
        notice: None,
    })
}

/// `GET /suite/timeclock/fragments/workday` — auto-refreshing allocation region.
pub(super) async fn workday_fragment(
    headers: HeaderMap,
    Query(q): Query<PunchQuery>,
) -> Result<Html<String>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    Ok(Html(render_fragment(FragmentInput {
        headers: &headers,
        branch,
        q: &q,
        notice: None,
    })))
}

#[derive(Debug, Deserialize)]
pub struct TaskAllocationForm {
    pub employee_id: Uuid,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub expected_revision: Option<u64>,
    #[serde(default)]
    pub source_event_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TaskStopForm {
    pub employee_id: Uuid,
    #[serde(default)]
    pub expected_revision: Option<u64>,
    #[serde(default)]
    pub source_event_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReconcileForm {
    #[serde(default)]
    pub employee_id: Option<String>,
}

fn form_request(
    employee_id: Uuid,
    task_id: Option<Uuid>,
    expected_revision: Option<u64>,
    source_event_id: Option<&str>,
) -> TaskAllocationRequest {
    TaskAllocationRequest {
        employee_id: Some(employee_id),
        task_id,
        workday: None,
        source_event_id: source_event_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .and_then(|value| Uuid::parse_str(value).ok()),
        expected_revision,
    }
}

fn form_query(employee_id: Uuid) -> PunchQuery {
    PunchQuery {
        employee_id: Some(employee_id.to_string()),
    }
}

/// `POST /api/timeclock/forms/task-allocation` — start or switch a task.
pub(super) async fn task_allocation_form(
    headers: HeaderMap,
    Form(form): Form<TaskAllocationForm>,
) -> Result<Html<String>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    let task_id = form
        .task_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| Uuid::parse_str(value).ok());
    let query = form_query(form.employee_id);
    let notice = if task_id.is_none() {
        Some((
            "timeclock-allocation-choose-task",
            "Choose a task to start tracking.".to_string(),
        ))
    } else {
        let request = form_request(
            form.employee_id,
            task_id,
            form.expected_revision,
            form.source_event_id.as_deref(),
        );
        match set_task_allocation(branch, user_id_from_request(&headers).as_deref(), &request) {
            Ok(_) => None,
            Err(error) => Some((error.message_key, error.message)),
        }
    };
    Ok(Html(render_fragment(FragmentInput {
        headers: &headers,
        branch,
        q: &query,
        notice,
    })))
}

/// `POST /api/timeclock/forms/task-stop` — stop the active task only.
pub(super) async fn task_stop_form(
    headers: HeaderMap,
    Form(form): Form<TaskStopForm>,
) -> Result<Html<String>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    let request = form_request(
        form.employee_id,
        None,
        form.expected_revision,
        form.source_event_id.as_deref(),
    );
    let notice = match set_task_allocation(
        branch,
        user_id_from_request(&headers).as_deref(),
        &request,
    ) {
        Ok(_) => None,
        Err(error) => Some((error.message_key, error.message)),
    };
    let query = form_query(form.employee_id);
    Ok(Html(render_fragment(FragmentInput {
        headers: &headers,
        branch,
        q: &query,
        notice,
    })))
}

/// `POST /api/timeclock/forms/reconcile` — retry a pending downstream sync.
pub(super) async fn reconcile_form(
    headers: HeaderMap,
    Form(form): Form<ReconcileForm>,
) -> Result<Html<String>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    let employee_id = form
        .employee_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| Uuid::parse_str(value).ok());
    let query = PunchQuery {
        employee_id: employee_id.map(|id| id.to_string()),
    };
    let notice = match reconcile_workday_for_user(
        branch,
        user_id_from_request(&headers).as_deref(),
        employee_id,
        None,
    ) {
        Ok(_) => None,
        Err(error) => Some((error.message_key, error.message)),
    };
    Ok(Html(render_fragment(FragmentInput {
        headers: &headers,
        branch,
        q: &query,
        notice,
    })))
}
