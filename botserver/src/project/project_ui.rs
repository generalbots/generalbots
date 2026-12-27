use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    response::Html,
    routing::get,
    Router,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use super::{Project, ProjectService};
use crate::security::auth_api::types::AuthenticatedUser;

#[derive(Deserialize)]
pub struct TaskFilterParams {
    status: Option<String>,
    project_id: Option<Uuid>,
}

#[derive(Deserialize, Default)]
pub struct ProjectUiParams {
    project_id: Option<Uuid>,
}

fn user_org(user: &AuthenticatedUser) -> Uuid {
    user.organization_id.unwrap_or(user.user_id)
}

/// Escapes a task field before it is interpolated into the fragment. Task
/// names/dates come from user-submitted project data (#3625).
fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// One task row. The selection id lives in `data-task-id`; the inline handler
/// reads it from the element instead of embedding data in a JS string, so a
/// quote in any field cannot break out of the attribute or the handler.
fn render_task_row(
    name: &str,
    start_date: &str,
    end_date: &str,
    percent_complete: u8,
    assignees: &str,
    id: Uuid,
) -> String {
    format!(
        "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}%</td><td>{}</td><td><button class='card-btn' data-task-id='{}' onclick='selectTask(this.dataset.taskId)' title='Details' data-i18n-title='project-action-details' aria-label='Details' data-i18n-aria-label='project-action-details'><svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2'><circle cx='12' cy='12' r='10'/><line x1='12' y1='16' x2='12' y2='12'/><line x1='12' y1='8' x2='12.01' y2='8'/></svg></button></td></tr>",
        escape_html(name),
        escape_html(start_date),
        escape_html(end_date),
        percent_complete,
        escape_html(assignees),
        escape_html(&id.to_string())
    )
}

pub fn configure_project_ui_routes() -> Router<Arc<ProjectService>> {
    Router::new()
        .route("/api/ui/project/new", get(project_new_form))
        .route("/api/ui/project/task/new", get(task_new_form))
        .route("/api/ui/project/tasks", get(project_tasks_fragment))
        .route("/api/ui/project/gantt", get(project_gantt_fragment))
        .route("/api/ui/project/timeline", get(project_timeline_fragment))
        .route(
            "/api/ui/project/tasks/list",
            get(project_tasks_list_fragment),
        )
}

/// One Gantt bar. `name` is user data inside a `title` attribute.
fn render_gantt_bar(percent_complete: u8, name: &str) -> String {
    format!(
        "<div class='gantt-bar' style='width:{}%;background:var(--accent,#3b82f6);height:24px;border-radius:4px;margin:2px 0' title='{}: {}%'></div>",
        percent_complete,
        escape_html(name),
        percent_complete
    )
}

/// One timeline entry. The date is a formatted `NaiveDate`, but it is escaped
/// with the rest so no field in the fragment is trusted implicitly.
fn render_timeline_item(start_date: &str, name: &str, percent_complete: u8) -> String {
    format!(
        "<div class='timeline-item'><span class='timeline-date'>{}</span><span class='timeline-title'>{}</span><span class='timeline-status'>{}</span></div>",
        escape_html(start_date),
        escape_html(name),
        percent_complete
    )
}

async fn project_new_form() -> Html<&'static str> {
    // The create_project handler expects a JSON body (name, description,
    // start_date, end_date), so this form submits via fetch instead of a
    // plain HTML form (which would send form-encoded data to the wrong URL).
    Html(
        r##"<div class="project-form"><h3 data-i18n="project-form-title">New Project</h3><div class="form-group"><label data-i18n="project-form-name">Project Name</label><input type="text" id="new-project-name" class="form-input" required placeholder="Enter project name" data-i18n-placeholder="project-form-name-placeholder"></div><div class="form-group"><label data-i18n="project-form-description">Description</label><textarea id="new-project-description" class="form-textarea" rows="3" placeholder="Project description..." data-i18n-placeholder="project-form-description-placeholder"></textarea></div><div class="form-group"><label data-i18n="project-form-start">Start Date</label><input type="date" id="new-project-start" class="form-input"></div><div class="form-group"><label data-i18n="project-form-end">End Date</label><input type="date" id="new-project-end" class="form-input"></div><div class="form-actions"><button type="button" class="form-btn secondary" onclick="closeProjectModal()" data-i18n="action-cancel">Cancel</button><button type="button" class="form-btn primary" onclick="createProjectFromForm()" data-i18n="project-form-create">Create Project</button></div></div>"##,
    )
}

async fn task_new_form() -> Html<&'static str> {
    Html(
        r##"<div class="task-form"><h3 data-i18n="project-task-form-title">New Task</h3><div class="form-group"><label data-i18n="project-col-task-name">Task Name</label><input type="text" id="new-task-name" class="form-input" required placeholder="Enter task name" data-i18n-placeholder="project-task-form-name-placeholder"></div><div class="form-group"><label data-i18n="project-task-type">Task type</label><select id="new-task-type" class="form-input"><option value="task" data-i18n="project-task-type-task">Task</option><option value="milestone" data-i18n="project-task-type-milestone">Milestone</option></select></div><div class="form-row"><div class="form-group"><label data-i18n="project-col-start">Start Date</label><input type="date" id="new-task-start" class="form-input"></div><div class="form-group"><label data-i18n="project-col-finish">End Date</label><input type="date" id="new-task-end" class="form-input"></div></div><div class="form-group"><label data-i18n="project-task-form-progress">Progress (%)</label><input type="number" id="new-task-progress" class="form-input" value="0" min="0" max="100"></div><div class="form-actions"><button type="button" class="form-btn secondary" onclick="closeProjectModal()" data-i18n="action-cancel">Cancel</button><button type="button" class="form-btn primary" onclick="createTask()" data-i18n="project-task-form-create">Create Task</button></div></div>"##,
    )
}

async fn selected_project(
    service: &ProjectService,
    user: &AuthenticatedUser,
    requested: Option<Uuid>,
) -> Option<Project> {
    let projects = service.get_projects_for_organization(user_org(user)).await;
    if let Some(project_id) = requested {
        if let Some(found) = projects.iter().find(|project| project.id == project_id) {
            return Some(found.clone());
        }
    }
    projects.into_iter().next()
}

fn normalized_status_filter(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .replace('_', "-")
        .replace(' ', "-")
}

async fn project_tasks_fragment(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<TaskFilterParams>,
) -> Result<Html<String>, (StatusCode, String)> {
    let Some(project) = selected_project(&service, &user, params.project_id).await else {
        return Ok(Html(
            "<tr><td colspan='6' data-i18n='project-list-empty' role='status'>No projects found</td></tr>".to_string(),
        ));
    };
    let project_id = project.id;
    let tasks = service.get_tasks_for_project(project_id).await;
    let status_filter = normalized_status_filter(params.status.as_deref().unwrap_or(""));
    let rows: String = tasks
        .iter()
        .map(|t| {
            let status_key = match t.percent_complete {
                0..=10 => "not-started",
                11..=90 => "in-progress",
                _ => "completed",
            };
            if !status_filter.is_empty() && status_filter != status_key {
                return String::new();
            }
            let assignees = t
                .assigned_to
                .iter()
                .map(|u| u.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            render_task_row(
                &t.name,
                &t.start_date.to_string(),
                &t.end_date.to_string(),
                t.percent_complete,
                &assignees,
                t.id,
            )
        })
        .collect();
    Ok(Html(rows))
}

async fn project_gantt_fragment(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ProjectUiParams>,
) -> Result<Html<String>, (StatusCode, String)> {
    let Some(project) = selected_project(&service, &user, params.project_id).await else {
        return Ok(Html(
            "<div class='gantt-empty' role='status' data-i18n='project-gantt-empty'>Select a project to view Gantt chart</div>".to_string(),
        ));
    };
    let project_id = project.id;
    match service.get_gantt_chart_data(project_id).await {
        Some(data) => {
            let bars: String = data
                .tasks
                .iter()
                .map(|t| render_gantt_bar(t.percent_complete, &t.name))
                .collect();
            Ok(Html(format!(
                "<div class='gantt-chart-data'>{}</div>",
                bars
            )))
        }
        None => Ok(Html(
            "<div class='gantt-empty' role='status' data-i18n='project-gantt-no-data'>No Gantt data available</div>".to_string(),
        )),
    }
}

async fn project_timeline_fragment(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ProjectUiParams>,
) -> Result<Html<String>, (StatusCode, String)> {
    let Some(project) = selected_project(&service, &user, params.project_id).await else {
        return Ok(Html(
            "<div class='timeline-empty' role='status' data-i18n='project-timeline-empty'>Select a project to view timeline</div>".to_string(),
        ));
    };
    let project_id = project.id;
    match service.get_timeline_view(project_id).await {
        Some(view) => {
            let items: String = view
                .items
                .iter()
                .map(|t| {
                    render_timeline_item(&t.start_date.to_string(), &t.name, t.percent_complete)
                })
                .collect();
            Ok(Html(format!("<div class='timeline-view'>{}</div>", items)))
        }
        None => Ok(Html(
            "<div class='timeline-empty' role='status' data-i18n='project-timeline-no-data'>No timeline data available</div>".to_string(),
        )),
    }
}

async fn project_tasks_list_fragment(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ProjectUiParams>,
) -> Result<Html<String>, (StatusCode, String)> {
    let Some(project) = selected_project(&service, &user, params.project_id).await else {
        return Ok(Html(
            "<div class='list-empty' role='status' data-i18n='project-empty-tasks-found'>No tasks found</div>".to_string(),
        ));
    };
    let project_id = project.id;
    let tasks = service.get_tasks_for_project(project_id).await;
    let items: String = tasks.iter().map(|t| {
        let assignees = t
            .assigned_to
            .iter()
            .map(|u| u.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "<div class='list-item'><span class='list-title'>{}</span><span class='list-progress'>{}%</span><span class='list-assignee'>{}</span></div>",
            escape_html(&t.name), t.percent_complete, escape_html(&assignees)
        )
    }).collect();
    Ok(Html(format!("<div class='tasks-list'>{}</div>", items)))
}

#[cfg(test)]
mod escaping_tests {
    use super::*;

    #[test]
    fn task_name_and_assignee_cannot_inject_markup() {
        let html = render_task_row(
            "<img src=x onerror=alert(1)>",
            "2026-01-01",
            "2026-01-02",
            50,
            "<svg onload=alert(2)>",
            Uuid::nil(),
        );
        assert!(
            !html.contains("<img"),
            "raw task name reached the fragment: {html}"
        );
        assert!(
            !html.contains("<svg onload"),
            "raw assignee reached the fragment: {html}"
        );
        assert!(
            html.contains("&lt;img src=x onerror=alert(1)&gt;"),
            "escaped task name missing: {html}"
        );
    }

    #[test]
    fn task_name_cannot_break_out_of_the_selection_attribute() {
        // The old renderer interpolated the values into `onclick='selectTask("...")'`;
        // a quote in the name could add a second handler.
        let html = render_task_row(
            "x') onmouseover='alert(1)",
            "2026-01-01",
            "2026-01-02",
            0,
            "",
            Uuid::nil(),
        );
        assert!(
            !html.contains(" onmouseover='alert"),
            "quote escaped into an attribute: {html}"
        );
        assert!(
            html.contains("x&#39;) onmouseover=&#39;alert(1)"),
            "name was not attribute-escaped: {html}"
        );
        assert!(
            html.contains("onclick='selectTask(this.dataset.taskId)'"),
            "selection handler must not carry data: {html}"
        );
        assert!(html.contains("data-task-id='00000000-0000-0000-0000-000000000000'"));
    }

    #[test]
    fn gantt_and_timeline_escape_their_titles() {
        let bar = render_gantt_bar(40, "x' onclick='alert(1)");
        assert!(
            !bar.contains(" onclick='alert"),
            "raw gantt title reached the fragment: {bar}"
        );
        assert!(bar.contains("x&#39; onclick=&#39;alert(1)"), "{bar}");

        let item = render_timeline_item("2026-01-01", "<script>alert(1)</script>", 40);
        assert!(
            !item.contains("<script"),
            "raw timeline title reached the fragment: {item}"
        );
        assert!(item.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    }

    #[test]
    fn status_filter_accepts_labels_and_canonical_keys() {
        assert_eq!(normalized_status_filter("In Progress"), "in-progress");
        assert_eq!(normalized_status_filter("not_started"), "not-started");
        assert_eq!(normalized_status_filter("  Completed "), "completed");
    }
}
