use crate::auth::SlidesUser;
use crate::storage::{load_presentation_by_id, DriveOps};
use crate::types::ExportRequest;
use crate::ui::{
    export_slide_index_to_png, export_to_html, export_to_json, export_to_markdown, export_to_odp,
    export_to_pdf, export_to_svg,
};
use crate::SlidesState;
use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use std::sync::Arc;

pub async fn handle_export_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<ExportRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.owner_id().to_string();

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    let presentation = load_presentation_by_id(drive, &user_id, &req.id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    if req.format == "svg" && presentation.slides.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "No slides to export" })),
        ));
    }

    // #2041/#3270 — tells the client whether the PPTX was written back into
    // the preserved original package or regenerated for a structural edit, and
    // why when it was regenerated.
    let mut fidelity: Option<&'static str> = None;
    let mut fidelity_reason: Option<&'static str> = None;
    let mut patch: Option<crate::types::PptxPatchReport> = None;
    let (content_type, body): (&'static str, axum::body::Body) = match req.format.as_str() {
        "html" => (
            "text/html",
            axum::body::Body::from(export_to_html(&presentation)),
        ),
        "json" => (
            "application/json",
            axum::body::Body::from(export_to_json(&presentation)),
        ),
        "svg" => {
            // A poster exports on its own print page, not on a 16:9 box (#3095).
            let Some(first) = presentation.slides.first() else {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "No slides to export" })),
                ));
            };
            let page = crate::layouts::page_for_slide(first);
            (
                "image/svg+xml",
                axum::body::Body::from(export_to_svg(first, page.width as u32, page.height as u32)),
            )
        }
        "md" | "markdown" => (
            "text/markdown",
            axum::body::Body::from(export_to_markdown(&presentation)),
        ),
        "odp" => {
            let bytes = export_to_odp(&presentation).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::export", None)})),
                )
            })?;
            (
                "application/vnd.oasis.opendocument.presentation",
                axum::body::Body::from(bytes),
            )
        }
        "pptx" => {
            // #2041 — write back into the preserved original package when only
            // text changed; regenerate only for structural edits.
            let exported =
                crate::pptx::export_presentation_pptx(drive, &user_id, &presentation)
                    .await
                    .map_err(|e| {
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::export", None)})),
                        )
                    })?;
            fidelity = Some(exported.fidelity);
            fidelity_reason = exported.reason;
            // #3268 — the export headers mirror the patch counters, so a client
            // that only sees the downloaded file still knows what happened.
            patch = Some(exported.patch);
            (
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                axum::body::Body::from(exported.bytes),
            )
        }
        "pdf" => {
            let pdf = export_to_pdf(&presentation).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::export", None)})),
                )
            })?;
            ("application/pdf", axum::body::Body::from(pdf))
        }
        // #3095 — a real raster PNG of one slide (a poster exports as a single
        // image), produced offline by the crate's own rasteriser.
        "png" => {
            if presentation.slides.is_empty() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "No slides to export" })),
                ));
            }
            let index = req.slide_index.unwrap_or(0);
            if index >= presentation.slides.len() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "Invalid slide index" })),
                ));
            }
            let width = req.width.unwrap_or(1920).clamp(64, 8192) as u32;
            let png = export_slide_index_to_png(&presentation, index, width).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::export", None)})),
                )
            })?;
            ("image/png", axum::body::Body::from(png))
        }
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Unsupported format" })),
            ))
        }
    };

    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static(content_type),
    );
    if let Some(fidelity) = fidelity {
        headers.insert(
            "x-gb-pptx-fidelity",
            axum::http::HeaderValue::from_static(fidelity),
        );
        // The same vocabulary the sheet export uses: a machine reason, `none`
        // when the package was preserved (#3270).
        headers.insert(
            "x-gb-pptx-fidelity-reason",
            axum::http::HeaderValue::from_static(fidelity_reason.unwrap_or("none")),
        );
    }
    if let Some(patch) = patch {
        headers.insert("x-gb-pptx-preserved", header_number(patch.preserved));
        headers.insert("x-gb-pptx-re-emitted", header_number(patch.re_emitted));
        headers.insert("x-gb-pptx-warnings", header_number(patch.warnings.len()));
        let codes = patch.warning_codes();
        headers.insert(
            "x-gb-pptx-warning-codes",
            header_value(if codes.is_empty() {
                "none"
            } else {
                codes.as_str()
            }),
        );
    }
    Ok((headers, body))
}

/// A header value from a machine code/count; an invalid one degrades to `none`
/// instead of failing the download.
fn header_value(value: &str) -> axum::http::HeaderValue {
    axum::http::HeaderValue::from_str(value)
        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("none"))
}

fn header_number(count: usize) -> axum::http::HeaderValue {
    header_value(&count.to_string())
}
