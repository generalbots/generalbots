use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::sync::Arc;

use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

use crate::engine::{project_not_found, scope_for, VideoEngine};
use crate::requests::*;
use crate::routes::AppState;
use crate::safe_error::SafeErrorResponse;

/// Response shared by every handler that could not reach the database.
fn internal_error() -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!(SafeErrorResponse::internal_error())),
    )
}

pub async fn list_projects(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(filters): Query<ProjectFilters>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    match engine.list_projects(&scope, filters).await {
        Ok(projects) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "projects": projects })),
        ),
        Err(e) => {
            log::error!("Failed to list video projects: {e}");
            internal_error()
        }
    }
}

pub async fn create_project(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    axum::Json(req): axum::Json<CreateProjectRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    match engine.create_project(&scope, req).await {
        Ok(project) => (
            StatusCode::CREATED,
            axum::Json(serde_json::json!({ "project": project })),
        ),
        Err(e) => {
            log::error!("Failed to create video project: {e}");
            internal_error()
        }
    }
}

pub async fn get_project(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    match engine.get_project_detail_owned(&scope, id).await {
        Ok(detail) => (StatusCode::OK, axum::Json(serde_json::json!(detail))),
        Err(diesel::result::Error::NotFound) => project_not_found(),
        Err(e) => {
            log::error!("Failed to get video project: {e}");
            internal_error()
        }
    }
}

pub async fn update_project(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
    axum::Json(req): axum::Json<UpdateProjectRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    match engine.update_project(&scope, id, req).await {
        Ok(project) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "project": project })),
        ),
        Err(diesel::result::Error::NotFound) => project_not_found(),
        Err(e) => {
            log::error!("Failed to update video project: {e}");
            internal_error()
        }
    }
}

pub async fn delete_project(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    match engine.delete_project(&scope, id).await {
        Ok(()) => (StatusCode::NO_CONTENT, axum::Json(serde_json::json!({}))),
        Err(diesel::result::Error::NotFound) => project_not_found(),
        Err(e) => {
            log::error!("Failed to delete video project: {e}");
            internal_error()
        }
    }
}
