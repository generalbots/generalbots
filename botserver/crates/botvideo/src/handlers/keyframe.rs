use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::sync::Arc;

use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

use crate::engine::{child_rejection, scope_for, VideoEngine};
use crate::requests::*;
use crate::routes::AppState;
use crate::safe_error::SafeErrorResponse;

fn internal_error() -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!(SafeErrorResponse::internal_error())),
    )
}

pub async fn get_keyframes(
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

    match engine.get_keyframes(layer_id).await {
        Ok(keyframes) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "keyframes": keyframes })),
        ),
        Err(e) => {
            log::error!("Failed to get keyframes: {e}");
            internal_error()
        }
    }
}

pub async fn add_keyframe(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(layer_id): Path<Uuid>,
    axum::Json(req): axum::Json<AddKeyframeRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(error) = engine.owned_project_of_layer(&scope, layer_id).await {
        return child_rejection(error, "Layer");
    }

    match engine.add_keyframe(layer_id, req).await {
        Ok(keyframe) => (
            StatusCode::CREATED,
            axum::Json(serde_json::json!({ "keyframe": keyframe })),
        ),
        Err(e) => {
            log::error!("Failed to add keyframe: {e}");
            internal_error()
        }
    }
}

pub async fn delete_keyframe(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(keyframe_id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(error) = engine.owned_project_of_keyframe(&scope, keyframe_id).await {
        return child_rejection(error, "Keyframe");
    }

    match engine.delete_keyframe(keyframe_id).await {
        Ok(()) => (StatusCode::NO_CONTENT, axum::Json(serde_json::json!({}))),
        Err(e) => {
            log::error!("Failed to delete keyframe: {e}");
            internal_error()
        }
    }
}
