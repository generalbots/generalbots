use super::*;
use crate::acceleration::{
    approved_candidate, simulate_acceleration, AccelerationError, AccelerationRequest,
    LinkedGoalMilestone,
};
use botsecurity_auth::auth_api::types::Role;
use serde_json::json;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AccelerationQuery {
    pub months: Option<u32>,
    pub base_revision: Option<u64>,
    pub reporting_date: Option<chrono::NaiveDate>,
    pub baseline_slot: Option<u8>,
}

impl AccelerationQuery {
    fn request(&self) -> AccelerationRequest {
        AccelerationRequest {
            months: self.months,
            base_revision: self.base_revision,
            reporting_date: self.reporting_date,
            baseline_slot: self.baseline_slot,
            ..AccelerationRequest::default()
        }
    }
}

#[derive(Deserialize)]
pub struct ApproveAccelerationRequest {
    pub candidate_id: String,
    #[serde(default)]
    pub approved: bool,
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub base_revision: Option<u64>,
    #[serde(default)]
    pub months: Option<u32>,
    #[serde(default)]
    pub reporting_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub baseline_slot: Option<u8>,
    #[serde(default)]
    pub pinned_task_ids: Vec<Uuid>,
    #[serde(default)]
    pub rejected_candidate_ids: Vec<String>,
    #[serde(default)]
    pub linked_goals: Vec<LinkedGoalMilestone>,
}

fn can_write_project(user: &AuthenticatedUser, project: &Project) -> bool {
    user.is_admin()
        || project.owner_id == user.user_id
        || user.has_any_role(&[
            Role::Moderator,
            Role::Admin,
            Role::SuperAdmin,
            Role::Service,
        ])
}

fn acceleration_error(error: AccelerationError) -> ApiError {
    match error {
        AccelerationError::StaleRevision { expected, actual } => (
            StatusCode::CONFLICT,
            Json(json!({
                "error": error.to_string(),
                "code": "revision_conflict",
                "expected_revision": expected,
                "current_revision": actual,
            })),
        ),
        AccelerationError::InvalidInput(message) => bad_request(&message),
    }
}

async fn run_simulation(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    request: &AccelerationRequest,
) -> Result<Json<crate::acceleration::AccelerationSimulation>, ApiError> {
    let project = require_project(service.as_ref(), user, project_id).await?;
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let simulation = simulate_acceleration(&project, &tasks, &resources, &assignments, request)
        .map_err(acceleration_error)?;
    Ok(Json(simulation))
}

pub async fn simulate_acceleration_handler(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<AccelerationQuery>,
) -> Result<Json<crate::acceleration::AccelerationSimulation>, ApiError> {
    let request = query.request();
    run_simulation(&service, &user, project_id, &request).await
}

pub async fn post_simulate_acceleration(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(request): Json<AccelerationRequest>,
) -> Result<Json<crate::acceleration::AccelerationSimulation>, ApiError> {
    run_simulation(&service, &user, project_id, &request).await
}

pub async fn approve_acceleration(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(req): Json<ApproveAccelerationRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_write_project(&user, &project) {
        return Err(forbidden());
    }
    if !req.approved {
        return Err(bad_request(
            "An acceleration alternative becomes a change only through explicit approval.",
        ));
    }
    let approved_by = req
        .approved_by
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| user.username.clone());
    let request = AccelerationRequest {
        months: req.months,
        base_revision: req.base_revision.or(Some(project.revision)),
        reporting_date: req.reporting_date,
        baseline_slot: req.baseline_slot,
        pinned_task_ids: req.pinned_task_ids,
        rejected_candidate_ids: req.rejected_candidate_ids,
        linked_goals: req.linked_goals,
    };
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let simulation = simulate_acceleration(&project, &tasks, &resources, &assignments, &request)
        .map_err(acceleration_error)?;
    let candidate = approved_candidate(&simulation, &req.candidate_id)
        .map_err(acceleration_error)?
        .clone();
    if candidate.task_updates.is_empty() && candidate.assignment_updates.is_empty() {
        return Err(bad_request("The selected alternative makes no changes."));
    }
    let expected = request.base_revision.unwrap_or(project.revision);
    let updated = service
        .apply_acceleration_durable(
            project_id,
            expected,
            candidate.task_updates.clone(),
            candidate.assignment_updates.clone(),
        )
        .await
        .map_err(store_error)?;
    let Some(project) = updated else {
        return Err(not_found("Project not found"));
    };
    Ok(Json(json!({
        "approved": true,
        "approval_required": false,
        "proposed_change": true,
        "candidate_id": candidate.id,
        "approved_by": approved_by,
        "candidate": candidate,
        "project": project,
    })))
}
