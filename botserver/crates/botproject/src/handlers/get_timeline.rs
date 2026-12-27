use super::*;
use botsecurity_core::upload_policy::{self, UploadClass};

pub async fn get_timeline(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<TimelineView>, ApiError> {
    require_project(&service, &user, project_id).await?;
    match service.get_timeline_view(project_id).await {
        Some(view) => Ok(Json(view)),
        None => Err(not_found("Project not found")),
    }
}
pub async fn get_critical_path(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<CriticalPathAnalysis>, ApiError> {
    require_project(&service, &user, project_id).await?;
    match service.calculate_critical_path_analysis(project_id).await {
        Some(analysis) => Ok(Json(analysis)),
        None => Err(not_found("Project not found or has no tasks")),
    }
}
pub async fn delete_task(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Query(query): Query<DeleteRevisionQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_task(&service, &user, task_id).await?;
    match service
        .delete_task_durable(task_id, query.base_revision)
        .await
    {
        Ok(true) => Ok(Json(serde_json::json!({ "success": true }))),
        Ok(false) => Err(not_found("Task not found")),
        Err(error) => Err(store_error(error)),
    }
}
/// Applies a partial update to a task (issue #872). Recomputes `end_date` when
/// `start_date`/`duration_days` change and refreshes `updated_at`.
pub async fn update_task(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<UpdateTaskRequest>,
) -> Result<Json<ProjectTask>, ApiError> {
    update_task_inner(&service, &user, task_id, req).await
}

/// Project-scoped task update used by the editable task sheet. Keeps the
/// canonical `/api/tasks/:id` routes free of the bottasks collision (#3035).
pub async fn update_project_task(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateTaskRequest>,
) -> Result<Json<ProjectTask>, ApiError> {
    require_project(&service, &user, project_id).await?;
    let task = require_task(&service, &user, task_id).await?;
    if task.project_id != project_id {
        return Err(not_found("Task not found"));
    }
    update_task_inner(&service, &user, task_id, req).await
}

pub async fn delete_project_task(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Query(query): Query<DeleteRevisionQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_project(&service, &user, project_id).await?;
    let task = require_task(&service, &user, task_id).await?;
    if task.project_id != project_id {
        return Err(not_found("Task not found"));
    }
    match service
        .delete_task_durable(task_id, query.base_revision)
        .await
    {
        Ok(true) => Ok(Json(serde_json::json!({ "success": true }))),
        Ok(false) => Err(not_found("Task not found")),
        Err(error) => Err(store_error(error)),
    }
}

pub(super) async fn update_task_inner(
    service: &ProjectService,
    user: &AuthenticatedUser,
    task_id: Uuid,
    req: UpdateTaskRequest,
) -> Result<Json<ProjectTask>, ApiError> {
    let mut task = require_task(service, user, task_id).await?;
    let project = service
        .get_project(task.project_id)
        .await
        .ok_or_else(|| not_found("Project not found"))?;

    if let Some(name) = req.name {
        if !name.trim().is_empty() {
            task.name = name;
        }
    }
    if let Some(description) = req.description {
        task.description = description;
    }
    if let Some(task_type) = req.task_type {
        task.task_type = task_type;
    }
    if let Some(calendar_uid) = req.calendar_uid {
        task.meta.calendar_uid = calendar_uid;
    }
    let settings = crate::work_time::settings_for_calendar(&project.settings, task.meta.calendar_uid);
    let day_minutes_for = |settings: &ProjectSettings| {
        (f64::from(settings.hours_per_day.max(0.1)) * 60.0)
            .round()
            .max(1.0) as u32
    };

    let mut recompute_finish = false;
    let previous_start_date = task.start_date;
    let previous_start_datetime = task.meta.start_datetime;
    let previous_end_date = task.end_date;
    let previous_end_datetime = task.meta.end_datetime;
    let previous_duration_days = task.duration_days;
    let previous_calendar = task.meta.calendar_uid;
    let mut explicit_end_date = None;
    let mut explicit_end_datetime = None;
    // #4268 — apply the milestone flag before recomputing the finish so a
    // zero-duration milestone collapses to a gate instant instead of one day.
    if let Some(is_milestone) = req.is_milestone {
        if task.is_milestone != is_milestone {
            task.is_milestone = is_milestone;
            if is_milestone && task.duration_days == 0 {
                task.duration_working_minutes = Some(0);
                recompute_finish = true;
            }
        }
    }

    if let Some(start_date) = req.start_date {
        if start_date != previous_start_date {
            task.start_date = start_date;
            if let Some(start_at) = task.meta.start_datetime {
                task.meta.start_datetime = Some(start_date.and_time(start_at.time()));
            }
            recompute_finish = true;
        }
    }
    if let Some(start_datetime) = req.start_datetime {
        if start_datetime != previous_start_datetime {
            task.meta.start_datetime = start_datetime;
            if let Some(start_at) = start_datetime {
                if task.start_date != start_at.date() {
                    task.start_date = start_at.date();
                }
            }
            recompute_finish = true;
        }
    }
    if let Some(duration_working_minutes) = req.duration_working_minutes {
        if task.duration_working_minutes != duration_working_minutes {
            task.duration_working_minutes = duration_working_minutes;
            if let Some(minutes) = duration_working_minutes {
                let day_minutes = day_minutes_for(&settings);
                task.duration_days = if minutes == 0 {
                    0
                } else {
                    minutes
                        .saturating_add(day_minutes.saturating_sub(1))
                        .checked_div(day_minutes)
                        .unwrap_or(1)
                        .max(1)
                };
            }
            recompute_finish = true;
        }
    }
    if let Some(duration_days) = req.duration_days {
        if duration_days != previous_duration_days {
            task.duration_days = duration_days;
            if req.duration_working_minutes.is_none() {
                task.duration_working_minutes = None;
            }
            recompute_finish = true;
        }
    }
    if let Some(end_date) = req.end_date {
        if end_date != previous_end_date {
            task.end_date = end_date;
            if let Some(end_at) = task.meta.end_datetime {
                task.meta.end_datetime = Some(end_date.and_time(end_at.time()));
            }
            explicit_end_date = Some(end_date);
        }
    }
    if let Some(end_datetime) = req.end_datetime {
        if end_datetime != previous_end_datetime {
            task.meta.end_datetime = end_datetime;
            if let Some(end_at) = end_datetime {
                task.end_date = end_at.date();
            }
            explicit_end_datetime = Some(end_datetime);
        }
    }
    if let Some(elapsed) = req.elapsed_duration {
        if task.meta.elapsed_duration != elapsed {
            task.meta.elapsed_duration = elapsed;
            recompute_finish = true;
        }
    }
    if let Some(mode) = req.task_mode {
        task.meta.task_mode = Some(mode);
        task.is_manual = Some(mode == TaskMode::Manual);
    }
    if let Some(constraint_type) = req.constraint_type {
        task.meta.constraint_type = Some(constraint_type);
    }
    if let Some(constraint_date) = req.constraint_date {
        task.meta.constraint_date = constraint_date;
    }
    if let Some(deadline) = req.deadline {
        task.meta.deadline = deadline;
    }
    if previous_calendar != task.meta.calendar_uid && task.meta.start_datetime.is_some() {
        recompute_finish = true;
    }
    if recompute_finish {
        if task.meta.start_datetime.is_none() {
            task.meta.start_datetime =
                crate::work_time::working_day_start(&settings, task.start_date);
        }
        if let Some(start_at) = task.meta.start_datetime {
            let day_minutes = day_minutes_for(&settings);
            let minutes = if let Some(minutes) = task.duration_working_minutes {
                minutes
            } else if task.is_milestone && task.duration_days == 0 {
                task.duration_working_minutes = Some(0);
                0
            } else {
                task.duration_days
                    .max(1)
                    .saturating_mul(day_minutes)
            };
            let finish = crate::work_time::add_working_minutes(
                &settings,
                start_at,
                minutes,
                task.meta.elapsed_duration,
            );
            task.meta.start_datetime = Some(start_at);
            task.meta.end_datetime = Some(finish);
            task.end_date = finish.date();
        } else {
            // #3745 — duration is inclusive; keep the stored end date inside it,
            // #4277 — using the project working calendar, not civil days.
            task.end_date = crate::work_time::working_end_date(
                &settings,
                task.start_date,
                task.duration_days.max(1).saturating_sub(1),
            );
            task.meta.end_datetime =
                crate::work_time::working_day_end(&settings, task.end_date);
        }
    } else if explicit_end_datetime.is_some() || explicit_end_date.is_some() {
        if let (Some(end_at), Some(start_at)) =
            (task.meta.end_datetime, task.meta.start_datetime)
        {
            let minutes = if task.meta.elapsed_duration {
                (end_at - start_at).num_minutes().max(0)
            } else {
                crate::work_time::working_minutes_between(&settings, start_at, end_at).max(0)
            }
            .clamp(0, i64::from(u32::MAX)) as u32;
            task.duration_working_minutes = Some(minutes);
            let day_minutes = day_minutes_for(&settings);
            task.duration_days = if minutes == 0 {
                0
            } else {
                minutes
                    .saturating_add(day_minutes.saturating_sub(1))
                    .checked_div(day_minutes)
                    .unwrap_or(1)
                    .max(1)
            };
            task.end_date = end_at.date();
        } else if let Some(end_date) = explicit_end_date {
            let days = crate::work_time::working_duration_days(
                &settings,
                task.start_date,
                end_date,
            );
            if days > 0 {
                task.duration_days = days;
            }
            task.duration_working_minutes = None;
        }
    }
    if let Some(status) = req.status {
        task.status = status;
    }
    if let Some(priority) = req.priority {
        task.priority = priority;
    }
    if let Some(assigned_to) = req.assigned_to {
        task.assigned_to = assigned_to;
    }
    if let Some(estimated_hours) = req.estimated_hours {
        task.estimated_hours = estimated_hours;
    }
    if let Some(actual_hours) = req.actual_hours {
        task.actual_hours = actual_hours;
    }
    if let Some(cost) = req.cost {
        task.cost = cost;
    }
    if let Some(notes) = req.notes {
        task.notes = notes;
    }
    if let Some(parent_id) = req.parent_id {
        task.parent_id = parent_id;
    }
    if let Some(wbs) = req.wbs {
        task.wbs = wbs;
    }
    if let Some(outline_level) = req.outline_level {
        task.outline_level = outline_level.max(1);
    }
    if let Some(is_summary) = req.is_summary {
        task.is_summary = is_summary;
    }
    if let Some(percent_complete) = req.percent_complete {
        task.percent_complete = percent_complete.min(100);
        task.status = if task.percent_complete == 0 {
            TaskStatus::NotStarted
        } else if task.percent_complete >= 100 {
            TaskStatus::Completed
        } else {
            TaskStatus::InProgress
        };
    }
    task.updated_at = Utc::now();

    match service.update_task_durable(task, req.base_revision).await {
        Ok(Some(updated)) => Ok(Json(updated)),
        Ok(None) => Err(not_found("Task not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn remove_dependency(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<RemoveDependencyRequest>,
) -> Result<Json<ProjectTask>, ApiError> {
    require_task(&service, &user, task_id).await?;
    match service
        .remove_dependency_durable(task_id, req.predecessor_id, req.base_revision)
        .await
    {
        Ok(Some(task)) => Ok(Json(task)),
        Ok(None) => Err(not_found("Task not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn create_resource(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<CreateResourceRequest>,
) -> Result<Json<Resource>, ApiError> {
    require_project(&service, &user, project_id).await?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(bad_request("Resource name is required"));
    }
    if let Some(max_units) = req.max_units {
        if !max_units.is_finite() || max_units <= 0.0 {
            return Err(bad_request("Max units must be a positive number"));
        }
    }
    let resource_type = req.resource_type.unwrap_or(ResourceType::Work);
    // #4274 — the resource API uses internal percentage points (100 = one
    // full-time work resource); MS Project XML ratios are converted only at
    // import/export. Material and cost rows keep raw quantities.
    let meta = ResourceMeta {
        units_version: Some(crate::resource_units::units_version_for_type(resource_type)),
        ..ResourceMeta::default()
    };
    let resource = Resource {
        id: Uuid::new_v4(),
        project_id,
        user_id: req.user_id,
        name,
        resource_type,
        email: req.email,
        max_units: req.max_units.unwrap_or(100.0),
        standard_rate: req.standard_rate,
        overtime_rate: req.overtime_rate,
        cost_per_use: req.cost_per_use,
        calendar_id: None,
        created_at: Utc::now(),
        meta,
    };
    match service
        .create_resource_durable(resource, req.base_revision)
        .await
    {
        Ok(resource) => Ok(Json(resource)),
        Err(error) => Err(store_error(error)),
    }
}

pub async fn update_resource(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(resource_id): Path<Uuid>,
    Json(req): Json<UpdateResourceRequest>,
) -> Result<Json<Resource>, ApiError> {
    let mut resource = require_resource(&service, &user, resource_id).await?;
    if let Some(name) = req.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(bad_request("Resource name is required"));
        }
        resource.name = trimmed.to_string();
    }
    if let Some(resource_type) = req.resource_type {
        resource.resource_type = resource_type;
        resource.meta.units_version = Some(crate::resource_units::units_version_for_type(resource_type));
    }
    if let Some(email) = req.email {
        resource.email = email;
    }
    if let Some(max_units) = req.max_units {
        if !max_units.is_finite() || max_units <= 0.0 {
            return Err(bad_request("Max units must be a positive number"));
        }
        resource.max_units = max_units;
    }
    if let Some(standard_rate) = req.standard_rate {
        resource.standard_rate = standard_rate;
    }
    if let Some(overtime_rate) = req.overtime_rate {
        resource.overtime_rate = overtime_rate;
    }
    if let Some(cost_per_use) = req.cost_per_use {
        resource.cost_per_use = cost_per_use;
    }
    match service
        .update_resource_durable(resource, req.base_revision)
        .await
    {
        Ok(Some(updated)) => Ok(Json(updated)),
        Ok(None) => Err(not_found("Resource not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn list_resources(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<Vec<Resource>>, ApiError> {
    require_project(&service, &user, project_id).await?;
    Ok(Json(service.get_resources_for_project(project_id).await))
}
pub async fn delete_resource(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(resource_id): Path<Uuid>,
    Query(query): Query<DeleteRevisionQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_resource(&service, &user, resource_id).await?;
    match service
        .delete_resource_durable(resource_id, query.base_revision)
        .await
    {
        Ok(true) => Ok(Json(serde_json::json!({ "success": true }))),
        Ok(false) => Err(not_found("Resource not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn assign_resource(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<AssignResourceRequest>,
) -> Result<Json<ResourceAssignment>, ApiError> {
    require_task(&service, &user, task_id).await?;
    if !req.units.is_finite() || req.units <= 0.0 {
        return Err(bad_request("Units must be a positive number"));
    }
    if !req.work_hours.is_finite() || req.work_hours < 0.0 {
        return Err(bad_request("Work hours must be a non-negative number"));
    }
    match service
        .assign_resource_durable(
            task_id,
            req.resource_id,
            req.units,
            req.work_hours,
            req.base_revision,
        )
        .await
    {
        Ok(Some(assignment)) => Ok(Json(assignment)),
        Ok(None) => Err(not_found("Task or resource not found")),
        Err(error) => Err(store_error(error)),
    }
}
pub async fn list_assignments(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
) -> Result<Json<Vec<ResourceAssignment>>, ApiError> {
    require_task(&service, &user, task_id).await?;
    Ok(Json(service.get_assignments_for_task(task_id).await))
}

pub async fn remove_assignment(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<RemoveAssignmentRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_task(&service, &user, task_id).await?;
    match service
        .remove_assignment_durable(task_id, req.assignment_id, req.base_revision)
        .await
    {
        Ok(Some(removed)) => Ok(Json(serde_json::json!({
            "success": true,
            "assignment_id": removed.id,
        }))),
        Ok(None) => Err(not_found("Assignment not found")),
        Err(error) => Err(store_error(error)),
    }
}

/// #4272 — viewer-scoped bulk assignment read for the resource load view.
/// Returns every assignment row belonging to the project (not one request per
/// task, and independent of the task's assignee display field), with a
/// revision and coverage marker plus stable id-cursor pagination.
pub async fn list_project_assignments(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<AssignmentPageQuery>,
) -> Result<Json<ProjectAssignmentsResponse>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    let tasks = service.get_tasks_for_project(project_id).await;
    let mut assignments = service.get_assignments_for_project(project_id).await;
    assignments.sort_by_key(|item| item.id.to_string());
    let limit = query.limit.unwrap_or(1000).clamp(1, 5000);
    let start = match query.cursor.as_deref() {
        Some(cursor) if !cursor.is_empty() => assignments
            .iter()
            .position(|item| item.id.to_string().as_str() > cursor)
            .unwrap_or(assignments.len()),
        _ => 0,
    };
    let end = start.saturating_add(limit).min(assignments.len());
    let next_cursor = if end < assignments.len() {
        assignments.get(end.saturating_sub(1)).map(|item| item.id.to_string())
    } else {
        None
    };
    let page = assignments.get(start..end).map(|slice| slice.to_vec()).unwrap_or_default();
    let revision = project.revision.to_string();
    let coverage = AssignmentCoverage {
        complete: true,
        project_id,
        task_count: tasks.len(),
        assignment_count: assignments.len(),
        source: "project_assignments".to_string(),
    };
    Ok(Json(ProjectAssignmentsResponse {
        project_id,
        revision,
        complete: true,
        coverage,
        assignments: page,
        next_cursor,
    }))
}
#[cfg(test)]
#[path = "get_timeline_mpp_tests.rs"]
mod mpp_upload_tests;

/// Import a project from an uploaded file (MS Project XML/MPP, CSV, JSON).
/// Multipart fields: `file` (required) and optional `format` override.
pub async fn import_project(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: axum::http::HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<serde_json::Value>, ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }

    // #2132 — refuse an oversized body before it is buffered.
    if let Err(error) = upload_policy::check_declared_length(UploadClass::ProjectImport, &headers) {
        return Err(upload_policy::rejection_json(&error, &headers));
    }

    let mut file_bytes: Option<Vec<u8>> = None;
    let mut filename = "import.xml".to_string();
    let mut content_type = String::new();
    let mut explicit_format: Option<String> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        match field.name() {
            Some("file") => {
                if let Some(name) = field.file_name() {
                    filename = name.to_string();
                }
                content_type = field
                    .content_type()
                    .map(str::to_string)
                    .unwrap_or_else(String::new);
                match field.bytes().await {
                    Ok(bytes) => file_bytes = Some(bytes.to_vec()),
                    Err(e) => return Err(bad_request(&format!("Failed to read file: {e}"))),
                }
            }
            Some("format") => {
                if let Ok(text) = field.text().await {
                    explicit_format = Some(text);
                }
            }
            _ => {}
        }
    }

    let bytes = file_bytes.ok_or_else(|| bad_request("No file uploaded"))?;

    let idempotency_key = headers
        .get("Idempotency-Key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let result = import_project_upload_durable(
        &service,
        &user,
        &headers,
        &filename,
        &content_type,
        &bytes,
        explicit_format.as_deref(),
        idempotency_key,
    )
    .await?;
    let revision = result.project.revision;
    let mut body = serde_json::to_value(&result).map_err(|error| {
        log::warn!("project import response serialization failed: {error}");
        bad_request("Import stored, but the response could not be encoded; reload the project list.")
    })?;
    if let Some(object) = body.as_object_mut() {
        object.insert("durable".to_string(), serde_json::json!(true));
        object.insert("revision".to_string(), serde_json::json!(revision));
    }
    Ok(Json(body))
}

/// #4267 — the single real upload pipeline shared by the HTTP handler and the
/// compiled MPP fixture tests: upload-policy validation (extension, declared
/// type, magic bytes and byte cap), format dispatch, decoder normalization,
/// import limits and only then durable storage.
pub(crate) async fn import_project_upload_durable(
    service: &ProjectService,
    user: &AuthenticatedUser,
    headers: &axum::http::HeaderMap,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
    explicit_format: Option<&str>,
    idempotency_key: Option<String>,
) -> Result<crate::import::ImportResult, ApiError> {
    // #2132 — the extension, the declared type and the magic bytes must agree.
    let upload = match upload_policy::validate_upload(
        UploadClass::ProjectImport,
        filename,
        content_type,
        bytes,
    ) {
        Ok(upload) => upload,
        Err(error) => return Err(upload_policy::rejection_json(&error, headers)),
    };
    let filename = upload.filename;

    let format = match explicit_format.map(str::to_lowercase).as_deref() {
        Some("xml") | Some("ms_project_xml") => ImportFormat::MsProjectXml,
        Some("mpp") | Some("ms_project_mpp") => ImportFormat::MsProjectMpp,
        Some("csv") => ImportFormat::Csv,
        Some("json") => ImportFormat::Json,
        _ => format_from_filename(&filename),
    };

    let source_kind = format.as_str();

    let options = ImportOptions {
        format,
        organization_id: user_org(user),
        owner_id: user.user_id,
        idempotency_key,
        ..ImportOptions::default()
    };

    let importer = ProjectImportService::new();
    let result = importer
        .import(&bytes[..], options)
        .map_err(|e| bad_request(&e))?;

    // #3576 — the byte cap is enforced by `validate_upload`; this bounds the
    // parsed shape and runs before anything is stored. A refusal leaves the
    // service untouched, so a retry cannot duplicate a partial import.
    crate::import::enforce_import_limits(&result).map_err(|error| {
        log::warn!(
            "project import refused before storage: code={} found={} limit={}",
            error.code(),
            error.found,
            error.limit
        );
        bad_request(&error.message())
    })?;

    // P01 — retain exact uploaded bytes bound to the new project revision so
    // an authorized original download returns the source file unchanged.
    let retained_filename = if filename.trim().is_empty() {
        format!(
            "{}.{}",
            crate::export::sanitize_filename(&result.project.name),
            extension_for_source_kind(source_kind)
        )
    } else {
        filename.clone()
    };
    let retained_source = RetainedSourceInput {
        source_kind: source_kind.to_string(),
        filename: retained_filename,
        content_type: canonical_content_type(source_kind).to_string(),
        bytes: bytes.to_vec(),
    };
    service
        .import_data_durable_with_source(result, Some(retained_source))
        .await
        .map_err(store_error)
}
