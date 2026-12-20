//! Wire types and the typed refusal of the template library (#3253).
//!
//! Every failure the library can produce is a machine code plus the fields
//! that explain it — the client localizes, the server never ships prose:
//!
//! | code | status | meaning |
//! |------|--------|---------|
//! | `template_invalid` | 422 | a field failed validation (`field`, `reason`) |
//! | `template_invalid_skeleton` | 422 | the stored/authored JSON is not a skeleton |
//! | `template_not_found` | 404 | outside the caller's org/branch (or deleted) |
//! | `template_system_read_only` | 409 | seeded rows cannot be edited/deleted |
//! | `template_not_owner` | 403 | neither creator nor admin |
//! | `template_already_applied` | 409 | duplicate apply without `copy` |
//! | `template_database_error` | 500 | a sanitized storage failure |
//!
//! Both skeleton halves are kept in the two existing JSONB columns, so the
//! table needs no migration: `objective_template` holds the objective skeleton
//! plus `period_kind`/`tags`, `key_result_templates` holds the array.

use super::*;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// Machine code of a validation failure.
pub(crate) const CODE_INVALID: &str = "template_invalid";
/// Machine code of an unreadable skeleton.
pub(crate) const CODE_INVALID_SKELETON: &str = "template_invalid_skeleton";
/// Machine code of a template outside the caller's scope.
pub(crate) const CODE_NOT_FOUND: &str = "template_not_found";
/// Machine code of a write against a seeded row.
pub(crate) const CODE_SYSTEM_READ_ONLY: &str = "template_system_read_only";
/// Machine code of an edit/delete by a non-creator.
pub(crate) const CODE_NOT_OWNER: &str = "template_not_owner";
/// Machine code of a duplicate apply into a period.
pub(crate) const CODE_ALREADY_APPLIED: &str = "template_already_applied";
/// Machine code of a storage failure (never carries driver text).
pub(crate) const CODE_DATABASE: &str = "template_database_error";

/// A refusal the template endpoints publish.
#[derive(Debug)]
pub struct TemplateError {
    status: StatusCode,
    code: &'static str,
    details: serde_json::Value,
}

impl TemplateError {
    fn new(status: StatusCode, code: &'static str, details: serde_json::Value) -> Self {
        Self {
            status,
            code,
            details,
        }
    }

    /// `422` — one field of the request does not satisfy the contract.
    pub(crate) fn invalid(field: &str, reason: &str) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            CODE_INVALID,
            serde_json::json!({ "field": field, "reason": reason }),
        )
    }

    /// `422` — the skeleton (stored or authored) cannot be read as one.
    pub(crate) fn invalid_skeleton(reason: &str) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            CODE_INVALID_SKELETON,
            serde_json::json!({ "reason": reason }),
        )
    }

    /// `404` — absent, deleted, or in another organization/branch.
    pub(crate) fn not_found(template_id: Uuid) -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            CODE_NOT_FOUND,
            serde_json::json!({ "template_id": template_id }),
        )
    }

    /// `409` — a seeded row is read-only.
    pub(crate) fn system_read_only(template_id: Uuid) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            CODE_SYSTEM_READ_ONLY,
            serde_json::json!({ "template_id": template_id }),
        )
    }

    /// `403` — only the creator or an admin may edit/delete an org template.
    pub(crate) fn not_owner(template_id: Uuid) -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            CODE_NOT_OWNER,
            serde_json::json!({ "template_id": template_id }),
        )
    }

    /// `409` — the template was already applied to this period.
    pub(crate) fn already_applied(template_id: Uuid, objective_id: Uuid, period: &str) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            CODE_ALREADY_APPLIED,
            serde_json::json!({
                "template_id": template_id,
                "objective_id": objective_id,
                "period": period,
            }),
        )
    }

    /// `500` — logged in full, published sanitized.
    pub(crate) fn database(error: impl std::fmt::Display) -> Self {
        log::error!("goals template storage failure: {error}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            CODE_DATABASE,
            serde_json::json!({ "reason": "storage_failed" }),
        )
    }

    /// HTTP status, exposed so tests assert the contract without a body.
    pub(crate) fn status(&self) -> StatusCode {
        self.status
    }

    /// Published body (code + fields), exposed for the same reason.
    pub(crate) fn body(&self) -> serde_json::Value {
        let mut body = serde_json::json!({ "error": self.code, "code": self.code });
        if let (Some(target), Some(source)) = (body.as_object_mut(), self.details.as_object()) {
            for (key, value) in source {
                target.insert(key.clone(), value.clone());
            }
        }
        body
    }
}

impl From<diesel::result::Error> for TemplateError {
    fn from(error: diesel::result::Error) -> Self {
        Self::database(error)
    }
}

impl From<r2d2::Error> for TemplateError {
    fn from(error: r2d2::Error) -> Self {
        Self::database(error)
    }
}

impl IntoResponse for TemplateError {
    fn into_response(self) -> Response {
        let body = self.body();
        (self.status(), axum::Json(body)).into_response()
    }
}

/// Body of `POST /api/goals/templates` and `PUT /api/goals/templates/:id`.
///
/// `is_system` is deliberately absent: the flag is reserved for seeded rows and
/// a client cannot set it. The two skeleton fields also accept the storage
/// names (`objective_template`, `key_result_templates`) so a tenant migration
/// can post a row it exported.
#[derive(Debug, Clone, Deserialize)]
pub struct SaveTemplateRequest {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub period_kind: Option<PeriodKind>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, alias = "objective_template")]
    pub objective: Option<ObjectiveTemplate>,
    #[serde(default, alias = "key_result_templates")]
    pub key_results: Vec<KeyResultTemplate>,
}

/// Body of the edit endpoint: every field optional, absent keeps the stored
/// value (the handler merges before re-validating the whole skeleton).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateTemplateRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub period_kind: Option<PeriodKind>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default, alias = "objective_template")]
    pub objective: Option<ObjectiveTemplate>,
    #[serde(default, alias = "key_result_templates")]
    pub key_results: Option<Vec<KeyResultTemplate>>,
}

/// Body of `POST /api/goals/templates/:id/apply`. An empty body applies to the
/// skeleton's own period kind.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ApplyTemplateRequest {
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub owner_id: Option<Uuid>,
    #[serde(default)]
    pub period_start: Option<NaiveDate>,
    #[serde(default)]
    pub period_end: Option<NaiveDate>,
    /// `true` forces a second, independent objective in the same period.
    #[serde(default)]
    pub copy: bool,
}

/// What a delete answers. A repeat is a success with `deleted: false`, so the
/// endpoint is idempotent.
#[derive(Debug, Clone, Serialize)]
pub struct DeleteOutcome {
    pub template_id: Uuid,
    pub code: &'static str,
    pub deleted: bool,
}

/// One created row of an apply, in creation order.
#[derive(Debug, Clone, Serialize)]
pub struct ApplyRow {
    /// `objective` or `key_result`.
    pub kind: &'static str,
    /// Zero for the objective; 0-based key-result index otherwise.
    pub index: usize,
    pub id: Uuid,
    pub code: &'static str,
}

/// The apply answer: the created tree plus the per-row result.
#[derive(Debug, Clone, Serialize)]
pub struct ApplyOutcome {
    pub code: &'static str,
    pub template_id: Uuid,
    pub objective_id: Uuid,
    pub period: String,
    pub objective: Objective,
    pub key_results: Vec<KeyResult>,
    pub usage_count: i32,
    pub rows: Vec<ApplyRow>,
}
