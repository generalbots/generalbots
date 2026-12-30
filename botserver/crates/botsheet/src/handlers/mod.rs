pub mod admission;
pub mod advanced;pub mod advanced_ranges;
pub mod ai;
pub mod cascade;
pub mod cash_flow;
pub mod cell_conflict;
pub mod cell_ops;
mod cell_ops_format;
pub mod cell_structure;
pub mod cells_batch;
pub mod comments;
pub mod create;
pub mod create_sheet;
pub mod credentials;
pub mod crud;
pub mod data_ops;
pub mod export_import;
pub mod export_render;
pub mod find_replace;
pub mod fixture;
pub mod grid_ops;
pub mod import_hardening;
pub mod named_ranges_csv;
pub mod paste;
pub mod paste_html;
pub mod pivot;
pub mod policy;
pub mod policy_snapshot;
pub mod policy_watermark;
pub mod print_report;
pub mod report_schedules;
pub mod print_scale;
pub mod range_bounds;
pub mod resize;
pub mod save_copy;
pub mod save_report;
pub mod save_status;
pub mod save_update;
pub mod scenarios;
pub mod validation;
pub mod window;
pub mod worksheets;
pub mod write_validation;

/// #3731 — refuses a write whose read of the existing workbook failed.
///
/// A failed storage read is not the same thing as an absent workbook: the
/// former must abort the write and leave the stored document untouched, while
/// only the latter may be replaced by a fresh draft. The reply is retryable
/// and typed so the editor can keep the previous workbook open and offer
/// "Retry" instead of reporting a save (or silently blanking the file).
pub(crate) fn sheet_storage_unavailable(
    error: &str,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    log::warn!("sheet storage operation refused: the workbook could not be read: {error}");
    (
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        axum::Json(serde_json::json!({
            "error": "The workbook could not be read from storage. Nothing was changed — retry.",
            "code": "sheet_storage_unavailable",
            "retryable": true,
        })),
    )
}

/// A load that failed keeps the historical `404` for a missing or unreadable
/// workbook and answers a retryable `503` for a storage failure (#3731).
pub(crate) fn sheet_load_error(
    error: String,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    if sheet_is_missing(&error) {
        (
            axum::http::StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({
                "error": error,
                "code": "sheet_not_found",
            })),
        )
    } else if error.starts_with("Access denied") {
        (
            axum::http::StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({
                "error": "Access denied",
                "code": "sheet_permission_denied",
            })),
        )
    } else {
        sheet_storage_unavailable(&error)
    }
}

/// True when a load error means the workbook does not exist, so a fresh draft
/// may take its place (#3052 keeps working for a brand-new document).
pub(crate) fn sheet_is_missing(error: &str) -> bool {
    error == botsheet_core::state::SHEET_NOT_FOUND
}

#[cfg(test)]
#[path = "isolation_tests.rs"]
mod isolation_tests;

#[cfg(test)]
#[path = "storage_failure_tests.rs"]
mod storage_failure_tests;

#[cfg(test)]
#[path = "save_preview_refusal_tests.rs"]
mod save_preview_refusal_tests;

#[cfg(test)]
#[path = "save_revision_conflict_tests.rs"]
mod save_revision_conflict_tests;

#[cfg(test)]
#[path = "validation_test_support.rs"]
mod validation_test_support;
#[cfg(test)]
#[path = "validation_enforcement_tests.rs"]
mod validation_enforcement_tests;
#[cfg(test)]
#[path = "paste_special_tests.rs"]
mod paste_special_tests;
