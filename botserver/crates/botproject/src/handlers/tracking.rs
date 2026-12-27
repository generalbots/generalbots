use super::*;
use crate::export;
use crate::reporting::{
    build_reporting_snapshot, parse_measure_selection, publish_performance_measures,
    PublishedPerformanceMeasure, ReportingSnapshot,
};
use crate::service::TrackingServiceError;
use crate::tracking::{
    baseline_slots_summary, calculate_earned_value, calculate_variance, capture_baseline_revision,
    BaselineCapture,
};
use botsecurity_auth::auth_api::types::Role;
use serde_json::json;

#[derive(Deserialize)]
pub struct BaselineQuery {
    #[serde(default)]
    pub slot: Option<u8>,
    #[serde(default)]
    pub baseline: Option<u8>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub status_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub measures: Option<String>,
}

#[derive(Deserialize)]
pub struct PublishMeasuresRequest {
    #[serde(default)]
    pub slot: Option<u8>,
    #[serde(default)]
    pub baseline: Option<u8>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub status_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub measures: Vec<String>,
    #[serde(default)]
    pub goal_key_result_id: Option<Uuid>,
    #[serde(default)]
    pub base_revision: Option<u64>,
}

impl PublishMeasuresRequest {
    fn slot(&self) -> u8 {
        self.slot.or(self.baseline).unwrap_or(0).min(10)
    }
}

impl BaselineQuery {
    fn slot(&self) -> u8 {
        self.slot.or(self.baseline).unwrap_or(0).min(10)
    }
}

#[derive(Deserialize)]
pub struct HandoverQuery {
    #[serde(default)]
    pub slot: Option<u8>,
    #[serde(default)]
    pub baseline: Option<u8>,
    #[serde(default)]
    pub format: Option<String>,
}

impl HandoverQuery {
    fn slot(&self) -> u8 {
        self.slot.or(self.baseline).unwrap_or(0).min(10)
    }
}

pub(super) fn can_write_project(user: &AuthenticatedUser, project: &Project) -> bool {
    user.is_admin()
        || project.owner_id == user.user_id
        || user.has_any_role(&[
            Role::Moderator,
            Role::Admin,
            Role::SuperAdmin,
            Role::Service,
        ])
}

fn can_view_cost(user: &AuthenticatedUser, project: &Project) -> bool {
    can_write_project(user, project)
}

fn tracking_issues(issues: Vec<crate::tracking::TrackingIssue>) -> ApiError {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "error": "Inconsistent tracking input", "issues": issues })),
    )
}

pub async fn list_baselines(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_view_cost(&user, &project) {
        return Err(forbidden());
    }
    Ok(Json(json!({
        "project_id": project.id,
        "status_date": project.status_date,
        "currency": project.settings.currency,
        "slots": baseline_slots_summary(&project),
    })))
}

pub async fn create_baseline(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<CreateBaselineRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_write_project(&user, &project) {
        return Err(forbidden());
    }
    if !req.approved {
        return Err(bad_request(
            "A baseline slot can only be created or replaced by an explicit approval.",
        ));
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let author = req
        .author
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| user.username.clone());
    let approved_by = req
        .approved_by
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| bad_request("approved_by is required to approve a baseline revision"))?;
    let (slot_value, revision) = capture_baseline_revision(BaselineCapture {
        project: &project,
        tasks: &tasks,
        resources: &resources,
        assignments: &assignments,
        slot: req.slot,
        name: req.name,
        author,
        reason: req.reason,
        approved_by,
        approver_id: Some(user.user_id),
        effective_at: req.effective_at,
    })
    .map_err(tracking_issues)?;

    let mut updated = project;
    if let Some(existing) = updated
        .baselines
        .iter_mut()
        .find(|value| value.slot == slot_value.slot)
    {
        *existing = slot_value.clone();
    } else {
        updated.baselines.push(slot_value.clone());
    }
    updated.updated_at = Utc::now();
    let updated = service
        .update_project_durable(updated, req.base_revision)
        .await
        .map_err(store_error)?
        .ok_or_else(|| not_found("Project not found"))?;
    Ok(Json(json!({
        "baseline": slot_value,
        "revision": revision,
        "project": updated,
    })))
}

pub async fn update_status_date(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<SetStatusDateRequest>,
) -> Result<Json<Project>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_write_project(&user, &project) {
        return Err(forbidden());
    }
    match service
        .set_project_status_date_durable(project_id, req.status_date, req.base_revision)
        .await
    {
        Ok(Some(project)) => Ok(Json(project)),
        Ok(None) => Err(not_found("Project not found")),
        Err(error) => Err(store_error(error)),
    }
}

pub async fn update_task_tracking(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<UpdateTaskTrackingRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let task = require_task(&service, &user, task_id).await?;
    let project = service
        .get_project(task.project_id)
        .await
        .ok_or_else(|| not_found("Project not found"))?;
    if !can_write_project(&user, &project) {
        return Err(forbidden());
    }
    match service
        .update_task_tracking_durable(task.project_id, task_id, &req, req.base_revision)
        .await
    {
        Ok((updated, notes)) => Ok(Json(json!({
            "task": updated,
            "notes": notes,
            "status_date": req.status_date.or(project.status_date),
        }))),
        Err(error) => match error {
            TrackingServiceError::NotFound => Err(not_found("Task not found")),
            TrackingServiceError::Issues(issues) => Err(tracking_issues(issues)),
            TrackingServiceError::Storage(error) => Err(store_error(error)),
        },
    }
}

pub async fn reschedule_remaining(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<RescheduleRemainingRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_write_project(&user, &project) {
        return Err(forbidden());
    }
    let status_date = req
        .status_date
        .or(project.status_date)
        .ok_or_else(|| bad_request("Set a project status date before moving remaining work."))?;
    match service
        .reschedule_remaining_work_durable(
            project_id,
            status_date,
            req.move_remaining_to,
            req.base_revision,
        )
        .await
    {
        Ok((project, changed_task_ids)) => Ok(Json(json!({
            "project": project,
            "changed_task_ids": changed_task_ids,
            "status_date": status_date,
        }))),
        Err(error) => match error {
            TrackingServiceError::NotFound => Err(not_found("Project not found")),
            TrackingServiceError::Issues(issues) => Err(tracking_issues(issues)),
            TrackingServiceError::Storage(error) => Err(store_error(error)),
        },
    }
}

pub async fn get_variance(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<BaselineQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_view_cost(&user, &project) {
        return Err(forbidden());
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let slot = query.slot();
    let report = calculate_variance(&project, &tasks, &resources, &assignments, slot)
        .map_err(|message| bad_request(&message))?;
    let slot_value = project.baselines.iter().find(|value| value.slot == slot);
    let previous = slot_value.and_then(|value| value.previous().cloned());
    let latest = slot_value.and_then(|value| value.latest().cloned());
    Ok(Json(json!({
        "variance": report,
        "latest": latest,
        "previous": previous,
    })))
}

pub async fn get_earned_value(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<BaselineQuery>,
) -> Result<Json<crate::tracking::EarnedValueReport>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_view_cost(&user, &project) {
        return Err(forbidden());
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let method = query.method.as_deref().unwrap_or("constant_cpi");
    let report = calculate_earned_value(
        &project,
        &tasks,
        &resources,
        &assignments,
        query.slot(),
        method,
        query.status_date,
    );
    Ok(Json(report))
}

pub async fn get_earned_value_snapshot(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<BaselineQuery>,
) -> Result<Json<ReportingSnapshot>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_view_cost(&user, &project) {
        return Err(forbidden());
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let method = query.method.as_deref().unwrap_or("constant_cpi");
    let report = calculate_earned_value(
        &project,
        &tasks,
        &resources,
        &assignments,
        query.slot(),
        method,
        query.status_date,
    );
    let selected = parse_measure_selection(query.measures.as_deref())
        .map_err(|message| bad_request(&message))?;
    let snapshot = build_reporting_snapshot(&project, &report, &selected)
        .map_err(|message| bad_request(&message))?;
    Ok(Json(snapshot))
}

pub async fn publish_earned_value_measures(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<PublishMeasuresRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_write_project(&user, &project) || !can_view_cost(&user, &project) {
        return Err(forbidden());
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let method = req.method.as_deref().unwrap_or("constant_cpi");
    let report = calculate_earned_value(
        &project,
        &tasks,
        &resources,
        &assignments,
        req.slot(),
        method,
        req.status_date,
    );
    let mut updated = project.clone();
    let published = publish_performance_measures(
        &mut updated,
        &report,
        &req.measures,
        req.goal_key_result_id,
        Some(user.user_id),
        Utc::now(),
    )
    .map_err(|message| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": message })),
        )
    })?;
    updated.updated_at = Utc::now();
    let updated = service
        .update_project_durable(updated, req.base_revision)
        .await
        .map_err(store_error)?
        .ok_or_else(|| not_found("Project not found"))?;
    let snapshot_id = published
        .first()
        .map(|entry| entry.snapshot_id.clone());
    Ok(Json(json!({
        "project": updated,
        "published": published,
        "snapshot_id": snapshot_id,
    })))
}

pub async fn list_reporting_publications(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<Vec<PublishedPerformanceMeasure>>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_view_cost(&user, &project) {
        return Err(forbidden());
    }
    Ok(Json(project.reporting_publications))
}

pub async fn get_handover_report(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<HandoverQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_view_cost(&user, &project) {
        return Err(forbidden());
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let slot = query.slot();
    let variance = calculate_variance(&project, &tasks, &resources, &assignments, slot)
        .map_err(|message| bad_request(&message))?;
    let earned_value = calculate_earned_value(
        &project,
        &tasks,
        &resources,
        &assignments,
        slot,
        "constant_cpi",
        None,
    );
    let format = query.format.as_deref().unwrap_or("markdown").to_lowercase();
    let content = export::export_handover_report(&project, &tasks, &assignments, &variance);
    Ok(Json(json!({
        "format": format,
        "slot": slot,
        "baseline_slot_name": variance.baseline_slot_name,
        "baseline_revision": variance.baseline_revision,
        "original_task_count": variance.original_task_count,
        "variance": variance,
        "earned_value": earned_value,
        "content": content,
    })))
}
