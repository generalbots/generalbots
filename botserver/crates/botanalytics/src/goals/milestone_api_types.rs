//! #4270 — request, query and response types of the milestone gate API.

use super::*;
pub use super::milestone_types::MilestoneLinkBody;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MilestoneQuery {
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub key_result_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MilestoneGateEventBody {
    #[serde(default, alias = "action", alias = "decision")]
    pub event_type: Option<String>,
    #[serde(default)]
    pub event: Option<String>,
    #[serde(
        default,
        alias = "expected_project_revision",
        alias = "base_revision",
        alias = "revision"
    )]
    pub project_revision: Option<u64>,
    #[serde(default, alias = "evidence_reference")]
    pub evidence_ref: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub event_id: Option<Uuid>,
}

/// The typed refusal of the milestone gates. Codes are machine labels so the
/// UI localizes without server prose.
#[derive(Debug)]
pub enum MilestoneError {
    Goals(GoalsError),
    Refusal {
        status: axum::http::StatusCode,
        code: &'static str,
        extra: serde_json::Value,
    },
}

impl MilestoneError {
    pub fn refusal(code: &'static str, status: axum::http::StatusCode, extra: serde_json::Value) -> Self {
        Self::Refusal { status, code, extra }
    }

    pub fn conflict(code: &'static str, extra: serde_json::Value) -> Self {
        Self::refusal(code, axum::http::StatusCode::CONFLICT, extra)
    }

    pub fn validation(code: &'static str) -> Self {
        Self::refusal(code, axum::http::StatusCode::BAD_REQUEST, serde_json::json!({}))
    }

    pub fn forbidden(code: &'static str) -> Self {
        Self::refusal(code, axum::http::StatusCode::FORBIDDEN, serde_json::json!({}))
    }

    pub fn not_found(code: &'static str) -> Self {
        Self::refusal(code, axum::http::StatusCode::NOT_FOUND, serde_json::json!({}))
    }
}

impl From<GoalsError> for MilestoneError {
    fn from(error: GoalsError) -> Self {
        Self::Goals(error)
    }
}

impl From<diesel::result::Error> for MilestoneError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Goals(GoalsError::from(error))
    }
}

impl axum::response::IntoResponse for MilestoneError {
    fn into_response(self) -> axum::response::Response {
        use axum::response::IntoResponse;
        match self {
            Self::Goals(error) => error.into_response(),
            Self::Refusal { status, code, extra } => {
                let mut body = serde_json::json!({ "error": code, "code": code });
                if let (Some(target), Some(source)) =
                    (body.as_object_mut(), extra.as_object())
                {
                    for (key, value) in source {
                        if key != "error" && key != "code" {
                            target.insert(key.clone(), value.clone());
                        }
                    }
                }
                (status, axum::Json(body)).into_response()
            }
        }
    }
}
