use super::*;

pub(super) fn forbidden() -> ApiError {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({ "error": "Forbidden" })),
    )
}
pub(super) fn not_found(what: &str) -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": what })),
    )
}
pub(super) fn bad_request(what: &str) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": what })),
    )
}

/// #4273 — durable write failures are never reported as success. Conflicts
/// return 409 with the current revision so the planner can keep their draft;
/// storage failures return 500 with a safe message.
pub(super) fn store_error(error: ProjectStoreError) -> ApiError {
    match error {
        ProjectStoreError::NotFound => not_found("Not found"),
        ProjectStoreError::Conflict { project_id, expected, actual } => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "The project changed since this edit was prepared.",
                "code": "revision_conflict",
                "durable": false,
                "project_id": project_id,
                "expected_revision": expected,
                "current_revision": actual,
            })),
        ),
        ProjectStoreError::StaleSnapshot { org_id, attempted, actual } => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "The project changed since this edit was prepared.",
                "code": "revision_conflict",
                "durable": false,
                "organization_id": org_id,
                "expected_revision": attempted,
                "current_revision": actual,
            })),
        ),
        ProjectStoreError::Storage(message) => {
            log::warn!("project durable storage failure: {message}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "The change was not saved. The last saved project is unchanged; retry.",
                    "code": "storage_error",
                    "durable": false,
                })),
            )
        }
        ProjectStoreError::TransientStorage(message) => {
            log::warn!("project transient storage failure: {message}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "error": "Storage is temporarily unavailable. The last saved project is unchanged; retry.",
                    "code": "transient_storage",
                    "durable": false,
                    "transient": true,
                })),
            )
        }
        ProjectStoreError::InvalidDependency(message) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": message,
                "code": "dependency_blocked",
                "durable": false,
            })),
        ),
        ProjectStoreError::TaskXmlRename(refusal) => task_xml_rename_error(refusal),
        ProjectStoreError::InvalidResourceUnits(message) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": message,
                "code": "resource_units_unknown",
                "durable": false,
            })),
        ),
        ProjectStoreError::BaseRevisionRequired => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "base_revision is required for this project mutation",
                "code": "base_revision_required",
                "durable": false,
            })),
        ),
    }
}

/// P03 — map a byte-preserving rename refusal to a stable API error while
/// leaving the task and retained source bytes unchanged.
pub(super) fn task_xml_rename_error(refusal: TaskXmlRenameRefusal) -> ApiError {
    let status = if matches!(&refusal, TaskXmlRenameRefusal::EmptyName) {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::CONFLICT
    };
    let mut body = serde_json::json!({
        "error": refusal.to_string(),
        "code": refusal.code(),
        "reason": refusal.reason(),
        "durable": false,
        "source_bytes_preserved": true,
    });
    if let Some(object) = body.as_object_mut() {
        match refusal {
            TaskXmlRenameRefusal::StaleSource {
                project_revision,
                source_revision,
            } => {
                object.insert(
                    "project_revision".to_string(),
                    serde_json::json!(project_revision),
                );
                object.insert(
                    "source_revision".to_string(),
                    serde_json::json!(source_revision),
                );
            }
            TaskXmlRenameRefusal::Patch(
                crate::project_xml_patch::PatchRefusal::CurrentNameMismatch {
                    expected,
                    found,
                },
            ) => {
                object.insert("expected_name".to_string(), serde_json::json!(expected));
                object.insert("found_name".to_string(), serde_json::json!(found));
            }
            TaskXmlRenameRefusal::Patch(
                crate::project_xml_patch::PatchRefusal::TaskUidNotFound(uid),
            )
            | TaskXmlRenameRefusal::Patch(
                crate::project_xml_patch::PatchRefusal::AmbiguousTaskUid(uid),
            )
            | TaskXmlRenameRefusal::Patch(
                crate::project_xml_patch::PatchRefusal::AmbiguousNameNode(uid),
            ) => {
                object.insert("task_uid".to_string(), serde_json::json!(uid));
            }
            _ => {}
        }
    }
    (status, Json(body))
}
/// Detect the import format from a file extension, defaulting to MS Project
/// XML (the interchange format MS Project writes via File > Save As > XML).
pub(super) fn format_from_filename(filename: &str) -> ImportFormat {
    let lower = filename.to_lowercase();
    if lower.ends_with(".mpp") {
        ImportFormat::MsProjectMpp
    } else if lower.ends_with(".csv") {
        ImportFormat::Csv
    } else if lower.ends_with(".json") {
        ImportFormat::Json
    } else {
        ImportFormat::MsProjectXml
    }
}
/// Effective tenant scope for a user. When the auth middleware has not
/// attached an organization (service accounts, some legacy sessions) we fall
/// back to the user's own id so a user never sees another user's data.
pub(super) fn user_org(user: &AuthenticatedUser) -> Uuid {
    user.organization_id.unwrap_or(user.user_id)
}
/// Projects are tenant-scoped by `organization_id`. Admins can read across
/// tenants; everyone else is confined to their own organization.
pub(super) fn can_access_project(user: &AuthenticatedUser, project: &Project) -> bool {
    user.is_admin() || project.organization_id == user_org(user)
}
/// Load a project and verify the caller may access it, or return 403/404.
pub(super) async fn require_project(
    service: &ProjectService,
    user: &AuthenticatedUser,
    project_id: Uuid,
) -> Result<Project, ApiError> {
    let project = service
        .get_project(project_id)
        .await
        .ok_or_else(|| not_found("Project not found"))?;
    if !can_access_project(user, &project) {
        return Err(forbidden());
    }
    Ok(project)
}
/// Load a task and verify the caller may access its owning project.
pub(super) async fn require_task(
    service: &ProjectService,
    user: &AuthenticatedUser,
    task_id: Uuid,
) -> Result<ProjectTask, ApiError> {
    let task = service
        .get_task(task_id)
        .await
        .ok_or_else(|| not_found("Task not found"))?;
    let project = service
        .get_project(task.project_id)
        .await
        .ok_or_else(|| not_found("Project not found"))?;
    if !can_access_project(user, &project) {
        return Err(forbidden());
    }
    Ok(task)
}
/// Load a resource and verify the caller may access its owning project.
pub(super) async fn require_resource(
    service: &ProjectService,
    user: &AuthenticatedUser,
    resource_id: Uuid,
) -> Result<Resource, ApiError> {
    let resource = service
        .get_resource(resource_id)
        .await
        .ok_or_else(|| not_found("Resource not found"))?;
    let project = service
        .get_project(resource.project_id)
        .await
        .ok_or_else(|| not_found("Project not found"))?;
    if !can_access_project(user, &project) {
        return Err(forbidden());
    }
    Ok(resource)
}
pub async fn create_project(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateProjectRequest>,
) -> Result<Json<Project>, ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }

    let project = Project {
        id: Uuid::new_v4(),
        organization_id: user_org(&user),
        name: req.name,
        description: req.description,
        start_date: req.start_date,
        end_date: req.end_date,
        status: ProjectStatus::Planning,
        owner_id: user.user_id,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings: ProjectSettings::default(),
        status_date: None,
        revision: 0,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    };

    let created = match service.create_project_durable(project).await {
        Ok(project) => project,
        Err(error) => return Err(store_error(error)),
    };
    Ok(Json(created))
}
pub async fn list_projects(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Json<Vec<Project>> {
    if user.is_admin() {
        Json(service.get_all_projects().await)
    } else {
        Json(service.get_projects_for_organization(user_org(&user)).await)
    }
}
pub async fn get_project(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<Project>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    Ok(Json(project))
}
pub async fn delete_project(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<DeleteRevisionQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_project(&service, &user, project_id).await?;
    match service
        .delete_project_durable(project_id, query.base_revision)
        .await
    {
        Ok(true) => Ok(Json(serde_json::json!({ "success": true }))),
        Ok(false) => Err(not_found("Project not found")),
        Err(error) => Err(store_error(error)),
    }
}
/// Applies a partial update to a project (issue #873). Loads the project,
/// overlays the provided fields, refreshes `updated_at`, and persists.
pub async fn update_project(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<UpdateProjectRequest>,
) -> Result<Json<Project>, ApiError> {
    let mut project = require_project(&service, &user, project_id).await?;

    if let Some(name) = req.name {
        if !name.trim().is_empty() {
            project.name = name;
        }
    }
    if let Some(description) = req.description {
        project.description = description;
    }
    if let Some(start_date) = req.start_date {
        project.start_date = start_date;
    }
    if let Some(end_date) = req.end_date {
        project.end_date = end_date;
    }
    if let Some(status) = req.status {
        project.status = status;
    }
    if let Some(direction) = req.schedule_direction {
        project.settings.schedule_direction = direction;
    }
    if let Some(milestone_id) = req.contractual_milestone_id {
        project.settings.contractual_milestone_id = milestone_id;
    }
    project.updated_at = Utc::now();

    match service.update_project_durable(project, req.base_revision).await {
        Ok(Some(updated)) => Ok(Json(updated)),
        Ok(None) => Err(not_found("Project not found")),
        Err(error) => Err(store_error(error)),
    }
}
/// Single-purpose lifecycle transition endpoint (issue #873).
pub async fn update_project_status(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<UpdateProjectStatusRequest>,
) -> Result<Json<Project>, ApiError> {
    let mut project = require_project(&service, &user, project_id).await?;

    project.status = req.status;
    project.updated_at = Utc::now();

    match service.update_project_durable(project, req.base_revision).await {
        Ok(Some(updated)) => Ok(Json(updated)),
        Ok(None) => Err(not_found("Project not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn create_task(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<CreateTaskRequest>,
) -> Result<Json<ProjectTask>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;

    // #4277 — duration days are working days on the project calendar: Friday
    // through Monday is two working days, and a closed Monday moves the finish.
    // Exact local start/finish, split shifts, shutdowns and elapsed duration
    // are computed with the same working-time rules used by update/export.
    let settings = crate::work_time::settings_for_calendar(&project.settings, req.calendar_uid);
    let duration_days = req.duration_days;
    let is_milestone = req.is_milestone.unwrap_or(false);
    let elapsed = req.elapsed_duration.unwrap_or(false);
    let day_minutes = (f64::from(settings.hours_per_day.max(0.1)) * 60.0)
        .round()
        .max(1.0) as u32;
    let start_at = req.start_datetime.unwrap_or_else(|| {
        crate::work_time::working_day_start(&settings, req.start_date).unwrap_or_else(|| {
            crate::work_time::datetime_from_date_and_minute(req.start_date, 9 * 60)
        })
    });
    let requested_minutes = req.duration_working_minutes;
    let (end_at, duration_minutes) = if let Some(minutes) = requested_minutes {
        let finish = crate::work_time::add_working_minutes(&settings, start_at, minutes, elapsed);
        (finish, Some(minutes))
    } else if let Some(explicit_end) = req.end_datetime {
        let minutes = if elapsed {
            (explicit_end - start_at).num_minutes().max(0)
        } else {
            crate::work_time::working_minutes_between(&settings, start_at, explicit_end).max(0)
        }
        .clamp(0, i64::from(u32::MAX)) as u32;
        (explicit_end, Some(minutes))
    } else {
        // #4268 — a zero-duration milestone occupies no working time; a marked
        // milestone with an explicit positive duration keeps that duration.
        let minutes = if is_milestone && duration_days == 0 {
            0
        } else {
            duration_days.max(1).saturating_mul(day_minutes)
        };
        let finish = crate::work_time::add_working_minutes(&settings, start_at, minutes, elapsed);
        (finish, Some(minutes))
    };
    let end_date = end_at.date();
    let task_mode = req.task_mode.unwrap_or_else(|| {
        if req.constraint_type == Some(TaskConstraintType::AsLateAsPossible) {
            TaskMode::Auto
        } else {
            TaskMode::Auto
        }
    });
    let constraint_type = req.constraint_type.unwrap_or_default();

    let task = ProjectTask {
        id: Uuid::new_v4(),
        project_id,
        parent_id: req.parent_id,
        name: req.name,
        description: req.description,
        task_type: req
            .task_type
            .unwrap_or(if is_milestone {
                TaskType::Milestone
            } else {
                TaskType::Task
            }),
        start_date: req.start_date,
        end_date,
        duration_days,
        duration_working_minutes: duration_minutes,
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: req.priority.unwrap_or(TaskPriority::Normal),
        assigned_to: Vec::new(),
        dependencies: Vec::new(),
        estimated_hours: None,
        actual_hours: None,
        cost: None,
        notes: None,
        wbs: req.wbs.unwrap_or_else(|| "1".to_string()),
        outline_level: req.outline_level.unwrap_or(1).max(1),
        is_milestone,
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
        is_manual: Some(task_mode == TaskMode::Manual),
        meta: TaskMeta {
            task_mode: Some(task_mode),
            constraint_type: Some(constraint_type),
            constraint_date: req.constraint_date,
            deadline: req.deadline,
            start_datetime: Some(start_at),
            end_datetime: Some(end_at),
            elapsed_duration: elapsed,
            calendar_uid: req.calendar_uid,
            ..TaskMeta::default()
        },
    };

    match service.create_task_durable(task, req.base_revision).await {
        Ok(created) => Ok(Json(created)),
        Err(error) => Err(store_error(error)),
    }
}
fn redact_timeclock_sources(task: &mut ProjectTask) {
    task.meta.timeclock_links.clear();
    task.meta.timeclock_applied.clear();
    for actual in &mut task.actual_work {
        actual.source_allocation_id = None;
        actual.source_task_id = None;
        actual.source_revision = None;
    }
}

pub async fn get_tasks(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<Vec<ProjectTask>>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    let mut tasks = service.get_tasks_for_project(project_id).await;
    if !super::tracking::can_write_project(&user, &project) {
        for task in &mut tasks {
            redact_timeclock_sources(task);
        }
    }
    Ok(Json(tasks))
}

/// `GET /api/project-tasks/:task_id` — authorized lookup used when an older
/// single-ID link names a task or milestone without its project (#4269).
pub async fn get_project_task(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
) -> Result<Json<ProjectTask>, ApiError> {
    let mut task = require_task(&service, &user, task_id).await?;
    let project = require_project(&service, &user, task.project_id).await?;
    if !super::tracking::can_write_project(&user, &project) {
        redact_timeclock_sources(&mut task);
    }
    Ok(Json(task))
}
pub async fn update_task_progress(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<UpdateProgressRequest>,
) -> Result<Json<ProjectTask>, ApiError> {
    require_task(&service, &user, task_id).await?;
    match service
        .update_task_progress_durable(task_id, req.percent_complete, req.base_revision)
        .await
    {
        Ok(Some(task)) => Ok(Json(task)),
        Ok(None) => Err(not_found("Task not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn add_dependency(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<AddDependencyRequest>,
) -> Result<Json<ProjectTask>, ApiError> {
    require_task(&service, &user, task_id).await?;
    match service
        .add_dependency_durable(
            task_id,
            req.predecessor_id,
            req.dependency_type,
            req.lag_days.unwrap_or(0),
            req.lag_working_ticks,
            req.base_revision,
        )
        .await
    {
        Ok(Some(task)) => Ok(Json(task)),
        Ok(None) => Err(not_found("Task not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn get_gantt_chart(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<GanttChartData>, ApiError> {
    require_project(&service, &user, project_id).await?;
    match service.get_gantt_chart_data(project_id).await {
        Some(data) => Ok(Json(data)),
        None => Err(not_found("Project not found")),
    }
}
