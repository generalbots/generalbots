use crate::auth::SlidesUser;
use crate::storage::{
    load_presentation_by_id, storage_failure_kind, DriveOps, StorageFailureKind,
    PRESENTATION_NOT_FOUND,
};
use botsecurity_core::artifact_classification::{
    evaluate, read_ooxml_classification, stamp_ooxml_classification, ArtifactDecision,
    ArtifactGrant, ArtifactKind, ArtifactMetadata, Classification, ClassificationError,
};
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

    // #4197 — a client-minted/blank deck has no server object yet. Answer a
    // typed refusal instead of a raw 404 so the client can offer Save and
    // continue (or Cancel) without creating a Drive file silently.
    let requested_id = req.id.trim();
    if requested_id.is_empty() || requested_id == "current" || requested_id == "new" {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Save the presentation before exporting it.",
                "code": "slides_export_unsaved",
                "retryable": false
            })),
        ));
    }

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "Presentation storage is unavailable. Your deck is still here — try again.",
                "code": "slides_export_unavailable",
                "retryable": true
            })),
        )
    })?;

    let presentation = match load_presentation_by_id(drive, &user_id, requested_id).await {
        Ok(presentation) => presentation,
        Err(error) if error == PRESENTATION_NOT_FOUND => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "error": "This presentation was deleted or is no longer available.",
                    "code": "slides_export_not_found",
                    "retryable": false
                })),
            ))
        }
        Err(error) => {
            return Err(match storage_failure_kind(&error) {
                StorageFailureKind::Inaccessible => (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "error": "The presentation storage is inaccessible. Your deck is unchanged.",
                        "code": "slides_export_inaccessible",
                        "retryable": false
                    })),
                ),
                StorageFailureKind::Missing => (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({
                        "error": "This presentation was deleted or is no longer available.",
                        "code": "slides_export_not_found",
                        "retryable": false
                    })),
                ),
                StorageFailureKind::Temporary => {
                    log::warn!(
                        "slides export: refusing missing read failure as not found: {error}"
                    );
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        Json(serde_json::json!({
                            "error": "Could not read the presentation. Your deck is unchanged — try again.",
                            "code": "slides_export_read_failed",
                            "retryable": true
                        })),
                    )
                }
            });
        }
    };

    check_export_revision(&req, &presentation)?;
    let req_format = req.format.trim().to_ascii_lowercase();
    if req_format == "svg" && presentation.slides.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "No slides to export" })),
        ));
    }

    // #3718 — a deck export is a durable artifact. The model carries the label
    // read from the source package; a legacy deck without one is refused
    // instead of being exported with an implicit public classification.
    let classification = match resolve_classification(drive, &presentation).await {
        Ok(classification) => classification,
        Err((status, code)) => {
            return Err((
                status,
                Json(serde_json::json!({
                    "error": "The deck has no usable classification; the export was not produced.",
                    "code": code,
                })),
            ))
        }
    };
    let grant = ArtifactGrant {
        view: true,
        edit: true,
        download: true,
        print: true,
        export: true,
        reshare: false,
    };
    let metadata = match evaluate(ArtifactKind::Export, &classification, &grant, chrono::Utc::now())
    {
        ArtifactDecision::Allow(metadata) | ArtifactDecision::Downgrade(metadata) => metadata,
        ArtifactDecision::Deny(denial) => {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "error": denial.explanation,
                    "code": denial.code,
                    "alternative": denial.alternative,
                })),
            ))
        }
    };

    // #2041/#3270 — tells the client whether the PPTX was written back into
    // the preserved original package or regenerated for a structural edit, and
    // why when it was regenerated.
    let mut fidelity: Option<&'static str> = None;
    let mut fidelity_reason: Option<&'static str> = None;
    let mut patch: Option<crate::types::PptxPatchReport> = None;
    let (content_type, body): (&'static str, axum::body::Body) = match req_format.as_str() {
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
            let page = crate::layouts::page_for_slide_in(&presentation, first);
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
            patch = Some(exported.patch.clone());
            // #4700 — a refused patch or unreadable source must not silently
            // turn into a regenerated download; the client reports the refusal
            // and keeps the editor open.
            if exported.refused {
                let status = match exported.source_failure {
                    Some(StorageFailureKind::Temporary) => StatusCode::SERVICE_UNAVAILABLE,
                    Some(StorageFailureKind::Inaccessible) => StatusCode::FORBIDDEN,
                    _ => StatusCode::CONFLICT,
                };
                let mut body = serde_json::json!({
                    "error": "This presentation cannot be exported safely: the original PowerPoint package is unavailable or the edit cannot be written without changing it.",
                    "code": "slides_export_refused",
                    "reason": exported.reason,
                    "warnings": exported.patch.warning_codes(),
                    "retryable": exported.retryable
                });
                // #4843 — carry each typed warning (including the shared
                // column-chart builder diagnostic detail) alongside the stable
                // warning codes so native refusals are actionable through the
                // API like the worker/rules preview.
                if !exported.patch.warnings.is_empty() {
                    if let Ok(details) = serde_json::to_value(&exported.patch.warnings) {
                        body["warning_details"] = details;
                    }
                }
                if let Some(kind) = exported.source_failure {
                    body["failure"] = serde_json::json!(failure_label(kind));
                }
                return Err((status, Json(body)));
            }
            // #3718 — carry the source label in the exported package custom
            // properties, not only in the response headers.
            let bytes = stamp_ooxml_classification(&exported.bytes, &classification).map_err(
                |error| {
                    (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(serde_json::json!({
                            "error": error.to_string(),
                            "code": error.code(),
                        })),
                    )
                },
            )?;
            (
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                axum::body::Body::from(bytes),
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
    insert_headers(&mut headers, &metadata);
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

/// Rejects an export selected against an older model revision.
fn check_export_revision(
    req: &ExportRequest,
    presentation: &crate::types::Presentation,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let Some(expected) = req.revision else {
        return Ok(());
    };
    let current = crate::types::presentation_revision(presentation);
    if expected == current {
        return Ok(());
    }
    Err((
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "stale revision: the deck changed after this export was selected",
            "code": "stale_revision",
            "revision": expected,
            "current_revision": current,
            "retryable": false
        })),
    ))
}

/// #3718/#4245 — prefer the label stored with the model; fall back to the
/// source package when a legacy JSON deck predates the field. A readable
/// package with no metadata uses the same explicit Internal default as new and
/// imported decks instead of failing Drive-opened exports.
async fn resolve_classification<D: DriveOps>(
    drive: &D,
    presentation: &crate::types::Presentation,
) -> Result<Classification, (StatusCode, &'static str)> {
    if let Some(value) = presentation.classification.as_ref() {
        return Classification::from_metadata(value)
            .map_err(|_| (StatusCode::UNPROCESSABLE_ENTITY, "classification_invalid"));
    }
    if let (Some(bucket), Some(path)) =
        (presentation.source_bucket.as_ref(), presentation.source_path.as_ref())
    {
        if let Ok(bytes) = drive.get_object(bucket, path).await {
            match read_ooxml_classification(&bytes) {
                Ok(classification) => return Ok(classification),
                Err(ClassificationError::Missing) => {
                    let fallback = serde_json::json!({
                        "level": "internal",
                        "label": "Internal",
                        "exportAuthorized": true,
                        "shareable": false
                    });
                    return Classification::from_metadata(&fallback)
                        .map_err(|_| (StatusCode::UNPROCESSABLE_ENTITY, "classification_invalid"));
                }
                Err(_) => {}
            }
        }
    }
    Err((StatusCode::UNPROCESSABLE_ENTITY, "classification_missing"))
}

/// Machine label for a source-package read failure classification.
fn failure_label(kind: StorageFailureKind) -> &'static str {
    match kind {
        StorageFailureKind::Missing => "missing",
        StorageFailureKind::Inaccessible => "inaccessible",
        StorageFailureKind::Temporary => "temporary",
    }
}

/// Add the classifier headers to the PPTX download.
fn insert_headers(headers: &mut axum::http::HeaderMap, metadata: &ArtifactMetadata) {
    headers.insert(
        "x-gb-classification-level",
        axum::http::HeaderValue::from_static(metadata.classification.as_str()),
    );
    if let Ok(label) = axum::http::HeaderValue::from_str(&metadata.label) {
        headers.insert("x-gb-classification-label", label);
    }
    if let Some(watermark) = metadata.watermark.as_deref() {
        if let Ok(value) = axum::http::HeaderValue::from_str(watermark) {
            headers.insert("x-gb-classification-watermark", value);
        }
    }
    if let Ok(json) = serde_json::to_string(metadata) {
        if let Ok(value) = axum::http::HeaderValue::from_str(&json) {
            headers.insert("x-gb-artifact-metadata", value);
        }
    }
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

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "export_roundtrip_tests.rs"]
mod export_roundtrip_tests;

#[cfg(test)]
#[path = "export_source_failure_tests.rs"]
mod export_source_failure_tests;
