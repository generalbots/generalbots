use super::*;

impl axum::response::IntoResponse for GoalsError {
    fn into_response(self) -> axum::response::Response {
        // #3248 — an illegal status transition is a machine-readable refusal:
        // the client gets the code and both ends, not a translated sentence.
        if let Self::InvalidTransition { from, to } = &self {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({
                    "error": "illegal_status_transition",
                    "code": "illegal_status_transition",
                    "from": from,
                    "to": to,
                })),
            )
                .into_response();
        }
        let (status, message) = match self {
            Self::NotFound(msg) => (axum::http::StatusCode::NOT_FOUND, msg),
            Self::Unauthorized(msg) => (axum::http::StatusCode::UNAUTHORIZED, msg),
            Self::Forbidden(msg) => (axum::http::StatusCode::FORBIDDEN, msg),
            Self::Validation(msg) => (axum::http::StatusCode::BAD_REQUEST, msg),
            Self::Database(msg) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, msg),
            // Handled above; kept for an exhaustive match without a panic.
            Self::InvalidTransition { .. } => (
                axum::http::StatusCode::BAD_REQUEST,
                "illegal_status_transition".to_string(),
            ),
        };
        (status, axum::Json(serde_json::json!({ "error": message }))).into_response()
    }
}
