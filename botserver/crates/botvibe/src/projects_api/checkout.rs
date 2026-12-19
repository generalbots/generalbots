//! #4522 — checkout failure state and retry for github/import projects.
//!
//! A failed clone or import push must not delete the project row or its
//! workspace: the row is marked `checkout_failed` with a retryable payload and
//! the user can retry from the API/UI.

use super::*;
use serde_json::{json, Value};

pub(crate) const CHECKOUT_STATUS_PENDING: &str = "pending";
pub(crate) const CHECKOUT_STATUS_FAILED: &str = "checkout_failed";
pub(crate) const CHECKOUT_STATUS_READY: &str = "active";

fn checkout_patch(state: &str) -> Value {
    json!({ "checkout_state": state })
}

fn failure_patch(error: &str) -> Value {
    json!({
        "checkout_state": "checkout_failed",
        "checkout_failure": {
            "message": error,
            "retryable": true,
            "failed_at": chrono::Utc::now().to_rfc3339(),
        }
    })
}

fn with_failure_state(mut project: Project, error: &str) -> Project {
    project.status = CHECKOUT_STATUS_FAILED.to_string();
    if !project.payload.is_object() {
        project.payload = json!({});
    }
    if let Some(object) = project.payload.as_object_mut() {
        object.insert("checkout_state".to_string(), json!("checkout_failed"));
        object.insert(
            "checkout_failure".to_string(),
            json!({
                "message": error,
                "retryable": true,
                "failed_at": chrono::Utc::now().to_rfc3339(),
            }),
        );
    }
    project
}

fn checkout_failed_response(project: Project, error: &str) -> ApiResult {
    (
        StatusCode::OK,
        Json(ProjectResponse {
            success: false,
            project: Some(project),
            projects: None,
            error: Some(format!("source checkout failed: {error}")),
            code: Some("checkout_failed".to_string()),
            phase: None,
            pending: None,
        }),
    )
}

/// Run the external checkout for a `github`/`import` project and persist the
/// pending/ready/failed state. On error the row and workspace are kept for a
/// later retry.
pub(crate) async fn run_source_checkout(
    registry: &ProjectRegistryRef,
    project: &Project,
) -> Result<Project, String> {
    if let Err(e) = registry.update_checkout_state(
        project.id,
        CHECKOUT_STATUS_PENDING,
        &checkout_patch("pending"),
    ) {
        log::warn!(
            "Vibe checkout: mark pending for project {} failed: {e}",
            project.id
        );
    }
    match crate::git_mode::ensure_github_clone(project).await {
        Ok(()) => {
            if let Err(e) = registry.update_checkout_state(
                project.id,
                CHECKOUT_STATUS_READY,
                &checkout_patch("ready"),
            ) {
                log::warn!(
                    "Vibe checkout: mark ready for project {} failed: {e}",
                    project.id
                );
            }
            match registry.get(project.id) {
                Ok(Some(updated)) => Ok(updated),
                Ok(None) => Ok(project.clone()),
                Err(e) => {
                    log::warn!("Vibe checkout: reload project {} failed: {e}", project.id);
                    Ok(project.clone())
                }
            }
        }
        Err(error) => {
            log::error!(
                "Vibe source checkout for project {} failed: {error}",
                project.id
            );
            let patch = failure_patch(&error);
            if let Err(e) =
                registry.update_checkout_state(project.id, CHECKOUT_STATUS_FAILED, &patch)
            {
                log::error!(
                    "Vibe checkout: persist failure for project {} failed: {e}",
                    project.id
                );
            }
            Err(error)
        }
    }
}

/// Build the API response for a failed checkout while retaining the project
/// row so the UI can offer Retry instead of forcing a recreate.
pub(crate) fn retained_checkout_failure(
    registry: &ProjectRegistryRef,
    project: &Project,
    error: &str,
) -> ApiResult {
    let kept = match registry.get(project.id) {
        Ok(Some(updated)) => updated,
        _ => with_failure_state(project.clone(), error),
    };
    checkout_failed_response(kept, error)
}

pub(crate) async fn retry_project_checkout(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> ApiResult {
    if let Err(e) = rbac.require_role(user.user_id, id, ProjectRole::Developer) {
        return forbidden(e);
    }
    let project = match registry.get(id) {
        Ok(Some(p)) => p,
        Ok(None) => return err_response(format!("project {id} not found")),
        Err(e) => return err_response(e),
    };
    if project.source_control != "github" && project.source_control != "import" {
        return err_response(format!(
            "project {} is not a github/import checkout",
            project.id
        ));
    }
    match run_source_checkout(&registry, &project).await {
        Ok(updated) => ok_project(updated),
        Err(error) => {
            let kept = match registry.get(project.id) {
                Ok(Some(updated)) => updated,
                _ => with_failure_state(project, &error),
            };
            checkout_failed_response(kept, &error)
        }
    }
}
