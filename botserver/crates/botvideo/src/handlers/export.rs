use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::sync::Arc;

use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

use crate::engine::{child_rejection, require_project, scope_for, VideoEngine};
use crate::requests::*;
use crate::responses::*;
use crate::routes::AppState;
use crate::safe_error::SafeErrorResponse;

fn internal_error() -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!(SafeErrorResponse::internal_error())),
    )
}

pub async fn start_export(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    axum::Json(req): axum::Json<ExportRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    // No export may be queued for a foreign project: the render worker would
    // read that project's clips and write into its Drive folder.
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    match engine
        .start_export(project_id, req, state.cache.as_ref())
        .await
    {
        Ok(export) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "export": export })),
        ),
        Err(e) => {
            log::error!("Start export failed: {e}");
            internal_error()
        }
    }
}

pub async fn get_export_status(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(export_id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(error) = engine.owned_project_of_export(&scope, export_id).await {
        return child_rejection(error, "Export");
    }

    match engine.get_export_status(export_id).await {
        Ok(export) => (
            StatusCode::OK,
            axum::Json(serde_json::json!(ExportStatusResponse {
                id: export.id,
                status: export.status,
                progress: export.progress,
                output_url: export.output_url,
                gbdrive_path: export.gbdrive_path,
                error_message: export.error_message,
            })),
        ),
        Err(diesel::result::Error::NotFound) => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "Export not found" })),
        ),
        Err(e) => {
            log::error!("Get export status failed: {e}");
            internal_error()
        }
    }
}

pub async fn add_transition_handler(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((from_id, to_id)): Path<(Uuid, Uuid)>,
    axum::Json(req): axum::Json<TransitionRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    // Both clips must belong to projects the caller owns; the transition is a
    // write to a clip pair, not to a single id.
    if let Err(error) = engine.owned_project_of_clip(&scope, from_id).await {
        return child_rejection(error, "Clip");
    }
    if let Err(error) = engine.owned_project_of_clip(&scope, to_id).await {
        return child_rejection(error, "Clip");
    }

    match engine
        .add_transition(
            from_id,
            to_id,
            &req.transition_type,
            req.duration_ms.unwrap_or(500),
        )
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "success": true })),
        ),
        Err(e) => {
            log::error!("Add transition failed: {e}");
            internal_error()
        }
    }
}
