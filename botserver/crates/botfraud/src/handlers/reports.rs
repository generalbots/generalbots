//! Report endpoints for the Fraud suite app (#2958).
//!
//! The app's Reports tab polls this path on every authenticated open, but the
//! route was never declared, so the poll returned 404. There is no persisted
//! report store yet; both endpoints answer with a valid, tenant-scoped empty
//! payload rather than inventing rows. The branch comes only from verified JWT
//! claims (`super::state::resolve_branch`), never from client query parameters.

use axum::{http::{HeaderMap, StatusCode}, Json};
use serde_json::{json, Value};

use super::state::resolve_branch;

/// Canonical path the Fraud suite app polls. Shared by the router and the
/// route/caller parity guard so a rename cannot silently reintroduce #2958.
pub const FRAUD_REPORTS_PATH: &'static str = "/api/fraud/reports";

/// `GET /api/fraud/reports` — the caller's report catalogue.
///
/// Report storage/generation is not available in this build. The response
/// marks the catalogue unavailable instead of pretending a measured empty
/// report history exists; `items` stays empty so callers do not render rows.
pub async fn list_reports(headers: HeaderMap) -> Json<Value> {
    let branch = resolve_branch(&headers);
    Json(json!({
        "items": [],
        "available": false,
        "reason": "report_storage_unavailable",
        "branch_id": branch,
    }))
}

/// `POST /api/fraud/reports` — the app's "Generate Report" button.
///
/// There is no supported report generator or persisted artifact, so this
/// returns a typed unavailable result without acknowledging a fabricated
/// report (#4418).
pub async fn generate_report(
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let branch = resolve_branch(&headers);
    Err((
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({
            "success": false,
            "available": false,
            "error": "report_generation_unavailable",
            "items": [],
            "branch_id": branch,
        })),
    ))
}
