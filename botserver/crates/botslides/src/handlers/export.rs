use super::admission::Rejection;
use super::export_budget::ExportBudget;
use crate::auth::SlidesUser;
use crate::storage::{
    get_presentation_pptx_path, parse_owned_presentation, presentation_json_path,
    presentation_read_error, DriveOps,
};
use crate::types::{ExportRequest, Presentation};
use crate::ui::{
    export_slide_to_png, export_to_html, export_to_json, export_to_markdown, export_to_odp,
    export_to_pdf, export_to_svg,
};
use crate::SlidesState;
use axum::{
    body::{Body, Bytes},
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use botcore::AdmissionPermit;
use botsecurity_core::artifact_classification::{
    evaluate, read_ooxml_classification, stamp_ooxml_classification, ArtifactDecision,
    ArtifactGrant, ArtifactKind, ArtifactMetadata, Classification,
};
use std::sync::Arc;

pub async fn handle_export_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<ExportRequest>,
) -> Response {
    match export_presentation(&state, user, req).await {
        Err((StatusCode::TOO_MANY_REQUESTS, body)) => {
            (StatusCode::TOO_MANY_REQUESTS, [("Retry-After", "1")], body).into_response()
        }
        Err(error) => error.into_response(),
        Ok(response) => response,
    }
}

async fn export_presentation<D: DriveOps>(
    state: &SlidesState<D>,
    user: SlidesUser,
    req: ExportRequest,
) -> Result<Response, Rejection> {
    let user_id = user.owner_id().to_string();

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    let key = presentation_json_path(&user_id, &req.id).map_err(deck_not_found)?;
    let (mut budget, bytes) = ExportBudget::load_deck(drive, &user_id, &key).await?;
    let bytes = bytes.map_err(presentation_read_error).map_err(deck_not_found)?;
    let presentation = parse_owned_presentation(&bytes, &user_id, &req.id)
        .map_err(deck_not_found)?;
    drop(bytes);

    if req.format == "svg" && presentation.slides.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "No slides to export" })),
        ));
    }

    // #3718 — a deck export is a durable artifact. The model carries the label
    // read from the source package; a legacy deck without one is refused
    // instead of being exported with an implicit public classification.
    let source = match (&presentation.classification, &presentation.source_bucket, &presentation.source_path) {
        (None, Some(bucket), Some(path)) => budget.load_package(drive, bucket, path).await?,
        _ => None,
    };
    let classification = match resolve_classification(&presentation, source.as_deref()) {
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

    drop(source);
    budget.reserve(0)?;
    let original = if req.format == "pptx" {
        let key = get_presentation_pptx_path(&user_id, &presentation.id);
        budget.load_package(drive, "gbo", &key).await?
    } else {
        None
    };

    let png_width = req.width.unwrap_or(1920).clamp(64, 8192) as u32;
    if req.format == "png" {
        budget.reserve_png(png_slide(&presentation, &req)?, png_width)?;
    }

    // A canceled request may leave a running blocking task. Move the permit
    // with the work so that its buffers remain accounted for until it exits.
    let permit = budget.into_permit();
    tokio::task::spawn_blocking(move || {
        render_export(req, presentation, classification, metadata, original, png_width, permit)
    })
    .await
    .map_err(|error| export_failed(&error.to_string()))?
}

fn render_export(
    req: ExportRequest,
    presentation: Presentation,
    classification: Classification,
    metadata: ArtifactMetadata,
    original: Option<Vec<u8>>,
    png_width: u32,
    permit: AdmissionPermit,
) -> Result<Response, Rejection> {
    // #2041/#3270 — tells the client whether the PPTX was written back into
    // the preserved original package or regenerated for a structural edit, and
    // why when it was regenerated.
    let mut fidelity: Option<&'static str> = None;
    let mut fidelity_reason: Option<&'static str> = None;
    let mut patch: Option<crate::types::PptxPatchReport> = None;
    let (content_type, body): (&'static str, Vec<u8>) = match req.format.as_str() {
        "html" => (
            "text/html",
            export_to_html(&presentation).into_bytes(),
        ),
        "json" => (
            "application/json",
            export_to_json(&presentation).into_bytes(),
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
                export_to_svg(first, page.width as u32, page.height as u32).into_bytes(),
            )
        }
        "md" | "markdown" => (
            "text/markdown",
            export_to_markdown(&presentation).into_bytes(),
        ),
        "odp" => {
            let bytes = export_to_odp(&presentation).map_err(|error| export_failed(&error))?;
            (
                "application/vnd.oasis.opendocument.presentation",
                bytes,
            )
        }
        "pptx" => {
            // #2041 — write back into the preserved original package when only
            // text changed; regenerate only for structural edits.
            let exported =
                crate::pptx::export_pptx_with_original(&presentation, original.as_deref())
                    .map_err(|error| export_failed(&error))?;
            fidelity = Some(exported.fidelity);
            fidelity_reason = exported.reason;
            // #3268 — the export headers mirror the patch counters, so a client
            // that only sees the downloaded file still knows what happened.
            patch = Some(exported.patch);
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
                bytes,
            )
        }
        "pdf" => {
            let pdf = export_to_pdf(&presentation).map_err(|error| export_failed(&error))?;
            ("application/pdf", pdf)
        }
        // #3095 — a real raster PNG of one slide (a poster exports as a single
        // image), produced offline by the crate's own rasteriser.
        "png" => {
            let slide = png_slide(&presentation, &req)?;
            let png = export_slide_to_png(slide, png_width).map_err(|e| export_failed(&e))?;
            ("image/png", png)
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
    let body = Bytes::from_owner(ExportBody { bytes: body, _permit: permit });
    Ok((headers, Body::from(body)).into_response())
}

/// #3718 — prefer the label stored with the model; fall back to the source
/// package when a legacy JSON deck predates the field. No implicit level.
fn resolve_classification(
    presentation: &Presentation,
    source: Option<&[u8]>,
) -> Result<Classification, (StatusCode, &'static str)> {
    if let Some(value) = presentation.classification.as_ref() {
        return Classification::from_metadata(value)
            .map_err(|_| (StatusCode::UNPROCESSABLE_ENTITY, "classification_invalid"));
    }
    source
        .and_then(|bytes| read_ooxml_classification(bytes).ok())
        .ok_or((StatusCode::UNPROCESSABLE_ENTITY, "classification_missing"))
}

fn png_slide<'a>(presentation: &'a Presentation, req: &ExportRequest) -> Result<&'a crate::types::Slide, Rejection> {
    presentation.slides.get(req.slide_index.unwrap_or(0)).ok_or_else(|| {
        let error = if presentation.slides.is_empty() {
            "No slides to export"
        } else {
            "Invalid slide index"
        };
        (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": error })))
    })
}

fn deck_not_found(error: String) -> Rejection {
    (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": error })))
}

fn export_failed(error: &str) -> Rejection {
    let error = botsecurity_core::error_sanitizer::log_and_sanitize_json(
        error, "botslides::handlers::export", None,
    );
    (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": error })))
}

// Keep the reservation while the response still owns its buffered bytes.
struct ExportBody {
    bytes: Vec<u8>,
    _permit: AdmissionPermit,
}

impl AsRef<[u8]> for ExportBody {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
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
