use super::*;

/// The machine-readable refusal of the archive lifecycle (#3249).
///
/// Kept separate from [`axum::response::IntoResponse`] so the codes can be
/// asserted without a body extractor: the archive/restore endpoints and every
/// read-only gate answer exactly these payloads.
pub(crate) fn lifecycle_refusal(
    error: &GoalsError,
) -> Option<(axum::http::StatusCode, serde_json::Value)> {
    let (status, code, extra) = match error {
        GoalsError::ArchivedReadOnly { objective_id } => (
            axum::http::StatusCode::CONFLICT,
            "archived_read_only",
            serde_json::json!({ "objective_id": objective_id }),
        ),
        GoalsError::ActiveChildren {
            objective_id,
            children,
        } => (
            axum::http::StatusCode::CONFLICT,
            "archive_blocked_by_active_children",
            serde_json::json!({ "objective_id": objective_id, "children": children }),
        ),
        GoalsError::ArchivedParent {
            objective_id,
            parent_id,
        } => (
            axum::http::StatusCode::CONFLICT,
            "restore_blocked_by_archived_parent",
            serde_json::json!({ "objective_id": objective_id, "parent_id": parent_id }),
        ),
        GoalsError::NotOwner { objective_id } => (
            axum::http::StatusCode::FORBIDDEN,
            "not_objective_owner",
            serde_json::json!({ "objective_id": objective_id }),
        ),
        // #3255 — exporting the whole organization is admin-only.
        GoalsError::ExportForbidden { scope } => (
            axum::http::StatusCode::FORBIDDEN,
            "export_forbidden",
            serde_json::json!({ "scope": scope }),
        ),
        _ => return None,
    };
    let mut body = serde_json::json!({ "error": code, "code": code });
    if let (Some(target), Some(source)) = (body.as_object_mut(), extra.as_object()) {
        for (key, value) in source {
            target.insert(key.clone(), value.clone());
        }
    }
    Some((status, body))
}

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
        // #3249 — the archive lifecycle answers with codes and the ids that
        // explain the refusal, so the UI can localize without the server
        // shipping prose. All are sanitized: no driver/DB text escapes.
        if let Some((status, body)) = lifecycle_refusal(&self) {
            return (status, axum::Json(body)).into_response();
        }
        // #3251 — a refused level or alignment edge is a machine code plus the
        // reason and both ids. 422: the request is understood and invalid.
        if let Self::IllegalHierarchy {
            reason,
            objective_id,
            parent_id,
        } = &self
        {
            return (
                axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                axum::Json(serde_json::json!({
                    "error": "illegal_hierarchy",
                    "code": "illegal_hierarchy",
                    "reason": reason,
                    "objective_id": objective_id,
                    "parent_id": parent_id,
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
            Self::ArchivedReadOnly { .. }
            | Self::ActiveChildren { .. }
            | Self::ArchivedParent { .. }
            | Self::NotOwner { .. } => (
                axum::http::StatusCode::CONFLICT,
                "archive_lifecycle_refused".to_string(),
            ),
            // Handled by `lifecycle_refusal` above; kept exhaustive.
            Self::ExportForbidden { .. } => (
                axum::http::StatusCode::FORBIDDEN,
                "export_forbidden".to_string(),
            ),
            // Handled above; kept for an exhaustive match without a panic.
            Self::IllegalHierarchy { .. } => (
                axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                "illegal_hierarchy".to_string(),
            ),
        };
        (status, axum::Json(serde_json::json!({ "error": message }))).into_response()
    }
}
