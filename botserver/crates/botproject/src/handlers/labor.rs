use super::*;
use super::get_timeline::labor_rate_currency;
use axum::http::header;

pub async fn get_labor_forecast(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_project(&service, &user, project_id).await?;
    service
        .labor_forecast(project_id)
        .await
        .map(|forecast| ([(header::CACHE_CONTROL, "private, no-store")], Json(forecast)))
        .ok_or_else(|| not_found("Project not found"))
}

pub async fn update_assignment_labor(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((task_id, assignment_id)): Path<(Uuid, Uuid)>,
    Json(labor): Json<AssignmentLabor>,
) -> Result<Json<ResourceAssignment>, ApiError> {
    let task = require_task(&service, &user, task_id).await?;
    let project = require_project(&service, &user, task.project_id).await?;
    if !user.is_admin() && user.user_id != project.owner_id {
        return Err(forbidden());
    }
    if !validate_assignment_labor(&labor) {
        return Err(bad_request("Invalid approved labor entries"));
    }
    service
        .update_assignment_labor(task_id, assignment_id, labor)
        .await
        .map(Json)
        .ok_or_else(|| not_found("Assignment not found"))
}

pub async fn update_labor_rates(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(resource_id): Path<Uuid>,
    Json(req): Json<UpdateLaborRatesRequest>,
) -> Result<Json<Resource>, ApiError> {
    let resource = require_resource(&service, &user, resource_id).await?;
    let project = require_project(&service, &user, resource.project_id).await?;
    if !user.is_admin() && user.user_id != project.owner_id {
        return Err(forbidden());
    }
    let currency = labor_rate_currency(req.rate_currency.as_deref(), &project, req.standard_rate, req.overtime_rate)?;
    service
        .update_labor_rates(resource_id, req.standard_rate, req.overtime_rate, currency)
        .await
        .map(Json)
        .ok_or_else(|| not_found("Resource not found"))
}
