//! Shared fixtures and request/error helpers for #4828 Gantt schedule tests.
use super::*;

use crate::types::{
    Project, ProjectSettings, ProjectStatus, ProjectTask, SourceIdentity, TaskMeta, TaskPriority,
    TaskStatus, TaskType,
};
use chrono::NaiveDate;
use serde_json::Value;

pub(super) fn date(value: &str) -> NaiveDate {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").expect("valid fixture date")
}

pub(super) fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "gantt-schedule".into()).with_organization(org)
}

pub(super) fn fixture_project(org: Uuid, owner: Uuid, settings: ProjectSettings) -> Project {
    Project {
        id: Uuid::new_v4(),
        organization_id: org,
        name: "Gantt Schedule".to_string(),
        description: None,
        start_date: date("2026-09-07"),
        end_date: Some(date("2026-09-18")),
        status: ProjectStatus::Planning,
        owner_id: owner,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings,
        status_date: None,
        revision: 0,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    }
}

pub(super) fn fixture_task(project_id: Uuid) -> ProjectTask {
    ProjectTask {
        id: Uuid::new_v4(),
        project_id,
        parent_id: None,
        name: "Build".to_string(),
        description: None,
        task_type: TaskType::Task,
        start_date: date("2026-09-07"),
        end_date: date("2026-09-08"),
        duration_days: 2,
        duration_working_minutes: None,
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: TaskPriority::Normal,
        assigned_to: Vec::new(),
        dependencies: Vec::new(),
        estimated_hours: None,
        actual_hours: None,
        cost: None,
        notes: None,
        wbs: "1".to_string(),
        outline_level: 1,
        is_milestone: false,
        is_summary: false,
        is_critical: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        actual_start: None,
        actual_finish: None,
        remaining_duration_days: None,
        remaining_work_hours: None,
        physical_percent_complete: None,
        percent_work_complete: None,
        actual_work: Vec::new(),
        fixed_cost: None,
        is_manual: None,
        meta: TaskMeta {
            source: SourceIdentity {
                source_plan_id: Some("plan-4828".to_string()),
                source_uid: Some(7),
                sibling_order: Some(1),
            },
            ..TaskMeta::default()
        },
    }
}

pub(super) async fn stored_fixture(
    service: &ProjectService,
    org: Uuid,
    owner: Uuid,
    settings: ProjectSettings,
) -> (Project, ProjectTask) {
    let project = service
        .create_project_durable(fixture_project(org, owner, settings))
        .await
        .expect("project stored");
    let task = fixture_task(project.id);
    let task = service
        .create_task_durable(task, Some(project.revision))
        .await
        .expect("task stored");
    let project = service
        .get_project(project.id)
        .await
        .expect("project reloaded");
    assert_eq!(project.revision, 2);
    (project, task)
}

pub(super) async fn change(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    task_id: Uuid,
    request: GanttScheduleChangeRequest,
) -> Result<Json<GanttScheduleChangeResponse>, ApiError> {
    schedule_task_change(
        State(service.clone()),
        Extension(user.clone()),
        Path((project_id, task_id)),
        Json(request),
    )
    .await
}

pub(super) fn error_body(error: ApiError) -> (StatusCode, Value) {
    let (status, Json(body)) = error;
    (status, body)
}

pub(super) async fn assert_unchanged(
    service: &ProjectService,
    project_id: Uuid,
    task_id: Uuid,
    revision: u64,
    start: &str,
    end: &str,
) {
    let project = service.get_project(project_id).await.expect("project");
    let task = service.get_task(task_id).await.expect("task");
    assert_eq!(project.revision, revision);
    assert_eq!(task.start_date, date(start));
    assert_eq!(task.end_date, date(end));
}
