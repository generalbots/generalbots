use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::sync::Arc;

use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

use crate::engine::{child_rejection, require_project, scope_for, VideoEngine};
use crate::requests::*;
use crate::routes::AppState;
use crate::safe_error::SafeErrorResponse;

fn internal_error() -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!(SafeErrorResponse::internal_error())),
    )
}

pub async fn get_layers(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    match engine.get_layers(project_id).await {
        Ok(layers) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "layers": layers })),
        ),
        Err(e) => {
            log::error!("Failed to get layers: {e}");
            internal_error()
        }
    }
}

pub async fn add_layer(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    axum::Json(req): axum::Json<AddLayerRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    match engine.add_layer(project_id, req).await {
        Ok(layer) => (
            StatusCode::CREATED,
            axum::Json(serde_json::json!({ "layer": layer })),
        ),
        Err(e) => {
            log::error!("Failed to add layer: {e}");
            internal_error()
        }
    }
}

pub async fn update_layer(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(layer_id): Path<Uuid>,
    axum::Json(req): axum::Json<UpdateLayerRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(error) = engine.owned_project_of_layer(&scope, layer_id).await {
        return child_rejection(error, "Layer");
    }

    match engine.update_layer(layer_id, req).await {
        Ok(layer) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "layer": layer })),
        ),
        Err(diesel::result::Error::NotFound) => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "Layer not found" })),
        ),
        Err(e) => {
            log::error!("Failed to update layer: {e}");
            internal_error()
        }
    }
}

pub async fn delete_layer(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(layer_id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(error) = engine.owned_project_of_layer(&scope, layer_id).await {
        return child_rejection(error, "Layer");
    }

    match engine.delete_layer(layer_id).await {
        Ok(()) => (StatusCode::NO_CONTENT, axum::Json(serde_json::json!({}))),
        Err(e) => {
            log::error!("Failed to delete layer: {e}");
            internal_error()
        }
    }
}
