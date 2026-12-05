//! Handlers for standalone meet group conversations. All persistence is
//! delegated to the DB-backed store modules (conversation_store,
//! conversation_messages, conversation_calls).

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::Json,
};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

pub use crate::conversation_types::*;

use crate::conversation_access::{require_member, scope_for};
use crate::conversation_calls;
use crate::conversation_store;

fn db_err(e: impl std::fmt::Display) -> (StatusCode, Json<serde_json::Value>) {
    log::error!("Conversation store error: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(
            serde_json::json!({ "error": botsecurity::error_sanitizer::log_and_sanitize_json(&e.to_string(), "botmeet::conversations", None) }),
        ),
    )
}

pub async fn create_conversation(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateConversationRequest>,
) -> Result<Json<ConversationResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    let bot_id = Uuid::nil();
    let mut req = req;
    if user.user_id != Uuid::nil() && !req.participants.contains(&user.user_id) {
        req.participants.push(user.user_id);
    }
    // #2782 — refuse oversized participant lists with 400 before any insert.
    if !conversation_store::participants_within_limit(req.participants.len()) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "too many participants" })),
        ));
    }
    match conversation_store::create_conversation(
        &pool,
        bot_id,
        &req,
        user.user_id,
        user.organization_id.filter(|id| !id.is_nil()),
    )
    .await
    {
        Ok(c) => Ok(Json(c)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn join_conversation(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<JoinConversationRequest>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    let scope = scope_for(&pool, &user).await;
    // #3149 — a private room is invite-only: joining by guessing an id must
    // fail exactly like reading it, and the answer is "not found".
    match require_member(&pool, conversation_id, scope).await {
        Ok(_) => {}
        Err(crate::conversation_errors::ConversationError::NotMember) => {
            let private = conversation_store::room_privacy(&pool, conversation_id)
                .await
                .map_err(db_err)?;
            if private.unwrap_or(true) {
                return Err(crate::conversation_errors::error_response(
                    &crate::conversation_errors::ConversationError::NotMember,
                ));
            }
        }
        Err(error) => return Err(crate::conversation_errors::error_response(&error)),
    }
    let mut req = req;
    req.user_id = user.user_id;
    match conversation_store::join_conversation(&pool, conversation_id, &req).await {
        Ok(r) => Ok(Json(r)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn leave_conversation(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<LeaveConversationRequest>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    let mut req = req;
    req.user_id = user.user_id;
    match conversation_store::leave_conversation(&pool, conversation_id, &req).await {
        Ok(r) => Ok(Json(r)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn get_conversation_members(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<Vec<ParticipantResponse>>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    let scope = scope_for(&pool, &user).await;
    if let Err(error) = require_member(&pool, conversation_id, scope).await {
        return Err(crate::conversation_errors::error_response(&error));
    }
    match conversation_store::get_conversation_members(&pool, conversation_id).await {
        Ok(members) => Ok(Json(members)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn start_call(
    State(state): State<Arc<AppState>>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<StartCallRequest>,
) -> Result<Json<CallResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    match conversation_calls::start_call(&pool, conversation_id, &req).await {
        Ok(c) => Ok(Json(c)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn join_call(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    let user_id = if user.user_id == Uuid::nil() {
        None
    } else {
        Some(user.user_id)
    };
    match conversation_calls::join_call(&pool, conversation_id, user_id).await {
        Ok(r) => Ok(Json(r)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn leave_call(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    let user_id = if user.user_id == Uuid::nil() {
        None
    } else {
        Some(user.user_id)
    };
    match conversation_calls::leave_call(&pool, conversation_id, user_id).await {
        Ok(r) => Ok(Json(r)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn mute_call(
    State(_state): State<Arc<AppState>>,
    Path(_conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    // Mute state is client-side WebRTC state, not persisted server-side.
    Ok(Json(SuccessResponse {
        success: true,
        message: Some("Audio muted".to_string()),
    }))
}

pub async fn unmute_call(
    State(_state): State<Arc<AppState>>,
    Path(_conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    // Mute state is client-side WebRTC state, not persisted server-side.
    Ok(Json(SuccessResponse {
        success: true,
        message: Some("Audio unmuted".to_string()),
    }))
}

pub async fn start_screen_share(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<ScreenShareRequest>,
) -> Result<Json<ScreenShareResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    match conversation_calls::start_screen_share(&pool, conversation_id, &req, user.user_id).await {
        Ok(s) => Ok(Json(s)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn stop_screen_share(
    State(state): State<Arc<AppState>>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    match conversation_calls::stop_screen_share(&pool, conversation_id).await {
        Ok(r) => Ok(Json(r)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn start_recording(
    State(state): State<Arc<AppState>>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    match conversation_calls::toggle_recording(&pool, conversation_id, true).await {
        Ok(r) => Ok(Json(r)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn stop_recording(
    State(state): State<Arc<AppState>>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    match conversation_calls::toggle_recording(&pool, conversation_id, false).await {
        Ok(r) => Ok(Json(r)),
        Err(e) => Err(db_err(e)),
    }
}

pub async fn create_whiteboard(
    State(_state): State<Arc<AppState>>,
    Path(_conversation_id): Path<Uuid>,
) -> Result<Json<WhiteboardResponse>, (StatusCode, Json<serde_json::Value>)> {
    // Whiteboards are served by the dedicated WebSocket whiteboard service
    // (/whiteboard/create/:conversation_id); this REST alias has no backing
    // store of its own and returns an honest 501.
    Err((
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({
            "error": "Whiteboard REST endpoint not implemented",
            "details": "Use the WebSocket whiteboard service at /whiteboard/create/:conversation_id"
        })),
    ))
}

pub async fn collaborate_whiteboard(
    State(_state): State<Arc<AppState>>,
    Path(_conversation_id): Path<Uuid>,
    Json(_data): Json<serde_json::Value>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    // Collaboration happens over the WebSocket whiteboard service.
    Err((
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({
            "error": "Whiteboard collaboration REST endpoint not implemented",
            "details": "Use the WebSocket whiteboard service at /whiteboard/create/:conversation_id"
        })),
    ))
}
