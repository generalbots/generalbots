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

/// The machine-readable refusal of the period registry (#3250).
///
/// A field-level refusal names the field and a code, never server prose; an
/// overlap/immutability/not-found refusal carries the key it is about.
pub(crate) fn period_refusal(
    error: &GoalsError,
) -> Option<(axum::http::StatusCode, serde_json::Value)> {
    use axum::http::StatusCode;
    let (status, code, extra) = match error {
        GoalsError::InvalidPeriod { code, field } => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_period",
            serde_json::json!({ "reason": code, "field": field }),
        ),
        GoalsError::PeriodOverlap { key } => (
            StatusCode::CONFLICT,
            "period_overlap",
            serde_json::json!({ "key": key }),
        ),
        GoalsError::PeriodKeyImmutable { key } => (
            StatusCode::CONFLICT,
            "period_key_immutable",
            serde_json::json!({ "key": key }),
        ),
        GoalsError::PeriodNotFound { key } => (
            StatusCode::NOT_FOUND,
            "period_not_found",
            serde_json::json!({ "key": key }),
        ),
        GoalsError::PeriodExists { key } => (
            StatusCode::CONFLICT,
            "period_exists",
            serde_json::json!({ "key": key }),
        ),
        GoalsError::RollRefused { code } => (
            StatusCode::CONFLICT,
            "period_roll_refused",
            serde_json::json!({ "reason": code }),
        ),
        _ => return None,
    };
    let mut body = serde_json::json!({ "error": code, "code": code });
    if let (Some(target), Some(source)) = (body.as_object_mut(), extra.as_object()) {
        for (name, value) in source {
            target.insert(name.clone(), value.clone());
        }
    }
    Some((status, body))
}

/// The machine-readable refusals of approved commitment revisions (#4280).
///
/// A locked definition names the key result that needs a revision; a conflict
/// carries both revision numbers; a non-pending decision names the current
/// status; a permission refusal names the rule that refused.
pub(crate) fn commitment_refusal(
    error: &GoalsError,
) -> Option<(axum::http::StatusCode, serde_json::Value)> {
    use axum::http::StatusCode;
    let (status, code, extra) = match error {
        GoalsError::CommitmentLocked { key_result_id } => (
            StatusCode::CONFLICT,
            "commitment_change_requires_revision",
            serde_json::json!({ "key_result_id": key_result_id }),
        ),
        GoalsError::CommitmentConflict {
            key_result_id,
            expected_revision,
            current_revision,
        } => (
            StatusCode::CONFLICT,
            "commitment_revision_conflict",
            serde_json::json!({
                "key_result_id": key_result_id,
                "expected_revision": expected_revision,
                "current_revision": current_revision,
            }),
        ),
        GoalsError::CommitmentForbidden { reason } => (
            StatusCode::FORBIDDEN,
            "commitment_forbidden",
            serde_json::json!({ "reason": reason }),
        ),
        GoalsError::CommitmentNotPending {
            key_result_id,
            revision,
            status: current_status,
        } => (
            StatusCode::CONFLICT,
            "commitment_revision_not_pending",
            serde_json::json!({
                "key_result_id": key_result_id,
                "revision": revision,
                "status": current_status,
            }),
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

/// The machine-readable refusals of the organization-unit registry (#3251).
///
/// A field-level refusal names the field and a reason; a conflict names the
/// blocking unit ids; a permission refusal names the rule that refused.
pub(crate) fn org_unit_refusal(
    error: &GoalsError,
) -> Option<(axum::http::StatusCode, serde_json::Value)> {
    use axum::http::StatusCode;
    let (status, code, extra) = match error {
        GoalsError::OrgUnitInvalid { reason, field } => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "org_unit_invalid",
            serde_json::json!({ "reason": reason, "field": field }),
        ),
        GoalsError::OrgUnitConflict { reason, blockers } => (
            StatusCode::CONFLICT,
            "org_unit_conflict",
            serde_json::json!({ "reason": reason, "blockers": blockers }),
        ),
        GoalsError::OrgUnitForbidden { reason } => (
            StatusCode::FORBIDDEN,
            "org_unit_forbidden",
            serde_json::json!({ "reason": reason }),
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
        // #3250 — period refusals are machine codes with the offending field or
        // key, so the period editor can point at the exact input.
        if let Some((status, body)) = period_refusal(&self) {
            return (status, axum::Json(body)).into_response();
        }
        // #3251 — organization-unit refusals carry a reason, the field or the
        // blocking ids, and answer 422/409/403 respectively.
        if let Some((status, body)) = org_unit_refusal(&self) {
            return (status, axum::Json(body)).into_response();
        }
        // #4280 — commitment lock/conflict/state/permission refusals are typed
        // so the revision panel can explain them without server prose.
        if let Some((status, body)) = commitment_refusal(&self) {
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
            // Handled by `period_refusal` above; kept exhaustive.
            Self::InvalidPeriod { .. } => (
                axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_period".to_string(),
            ),
            Self::PeriodOverlap { .. } => (
                axum::http::StatusCode::CONFLICT,
                "period_overlap".to_string(),
            ),
            Self::PeriodKeyImmutable { .. } => (
                axum::http::StatusCode::CONFLICT,
                "period_key_immutable".to_string(),
            ),
            Self::PeriodNotFound { .. } => (
                axum::http::StatusCode::NOT_FOUND,
                "period_not_found".to_string(),
            ),
            Self::PeriodExists { .. } => (
                axum::http::StatusCode::CONFLICT,
                "period_exists".to_string(),
            ),
            Self::RollRefused { .. } => (
                axum::http::StatusCode::CONFLICT,
                "period_roll_refused".to_string(),
            ),
            // Handled by `org_unit_refusal` above; kept exhaustive.
            Self::OrgUnitInvalid { .. } => (
                axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                "org_unit_invalid".to_string(),
            ),
            Self::OrgUnitConflict { .. } => (
                axum::http::StatusCode::CONFLICT,
                "org_unit_conflict".to_string(),
            ),
            Self::OrgUnitForbidden { .. } => (
                axum::http::StatusCode::FORBIDDEN,
                "org_unit_forbidden".to_string(),
            ),
            // Handled by `commitment_refusal` above; kept exhaustive.
            Self::CommitmentLocked { .. } => (
                axum::http::StatusCode::CONFLICT,
                "commitment_change_requires_revision".to_string(),
            ),
            Self::CommitmentConflict { .. } => (
                axum::http::StatusCode::CONFLICT,
                "commitment_revision_conflict".to_string(),
            ),
            Self::CommitmentForbidden { .. } => (
                axum::http::StatusCode::FORBIDDEN,
                "commitment_forbidden".to_string(),
            ),
            Self::CommitmentNotPending { .. } => (
                axum::http::StatusCode::CONFLICT,
                "commitment_revision_not_pending".to_string(),
            ),
        };
        (status, axum::Json(serde_json::json!({ "error": message }))).into_response()
    }
}
