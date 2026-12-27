//! Authenticated portable preview. This endpoint never reads or writes a deck.
use crate::auth::SlidesUser;
use axum::{
    body::Bytes,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};

pub async fn preview(user: SlidesUser, bytes: Bytes) -> Response {
    if user.owner_id().is_empty() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    // Native requests must be self-contained. Never expose a thread-local
    // caption index from another principal or an earlier HTTP request.
    let request = serde_json::from_slice::<botslides_core::Request>(&bytes);
    if let Ok(request) = &request {
        if request.op == "captions"
            && (request.input.get("timeline_id").is_some()
                || request
                    .input
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .is_none())
        {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error":"self-contained-preview-required","save":"not-saved"
                })),
            )
                .into_response();
        }
    }
    match botslides_core::process(&bytes) {
        Ok(output) => ([("content-type", "application/json")], output).into_response(),
        Err(code) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":code,"save":"not-saved"})),
        )
            .into_response(),
    }
}
