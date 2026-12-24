use super::*;

#[derive(Debug, Deserialize)]
pub struct RenameTaskXmlRequest {
    pub name: String,
    #[serde(default)]
    pub base_revision: Option<u64>,
}

/// P03 — authorized byte-preserving rename of one task in retained Project XML.
/// Refusals leave both the task and retained source bytes unchanged.
pub async fn rename_project_task_preserving_xml(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<RenameTaskXmlRequest>,
) -> Result<Json<TaskXmlRenameResult>, ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }
    let project = require_project(&service, &user, project_id).await?;
    let task = require_task(&service, &user, task_id).await?;
    if task.project_id != project.id {
        return Err(not_found("Task not found"));
    }
    let result = service
        .rename_task_preserving_xml_durable(
            project_id,
            task_id,
            req.name,
            req.base_revision,
        )
        .await
        .map_err(store_error)?;
    Ok(Json(result))
}
