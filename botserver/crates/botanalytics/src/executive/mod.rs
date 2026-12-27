//! Executive dashboard for Analytics (#4722).
//!
//! The dashboard and its widgets live in the shared `dashboards` /
//! `dashboard_widgets` tables, scoped to the caller's workspace branch. Opening
//! the Executive view idempotently seeds a deterministic `Executive Overview`
//! dashboard (and default widgets) for the branch, then computes each widget's
//! value for the selected period from tenant-scoped analytics tables.

mod fixture;
mod handlers;
mod metrics;
mod scope;
mod store;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use uuid::Uuid;

pub use fixture::{DefaultWidget, DEFAULT_WIDGETS};
pub use handlers::handle_executive_dashboard;
pub use metrics::{normalize_metric, normalize_period, period_minutes, MetricSpec, PERIODS};

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);

/// Deterministic fixture UUID in the same namespace as the botsampledata packs.
pub fn sample_row_id(branch: Uuid, module: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:{module}:{key}").as_bytes(),
    )
}

#[derive(Debug)]
pub enum ExecError {
    Unauthorized(String),
    BadRequest(String),
    NotFound(String),
    Database(String),
}

impl IntoResponse for ExecError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Unauthorized(message) => (StatusCode::UNAUTHORIZED, message),
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            Self::NotFound(message) => (StatusCode::NOT_FOUND, message),
            Self::Database(internal) => {
                log::error!("analytics executive dashboard failed: {internal}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Analytics dashboard is temporarily unavailable".to_string(),
                )
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}

pub(super) fn db_error(error: diesel::result::Error) -> ExecError {
    match error {
        diesel::result::Error::NotFound => {
            ExecError::NotFound("Analytics dashboard was not found".to_string())
        }
        other => ExecError::Database(other.to_string()),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
