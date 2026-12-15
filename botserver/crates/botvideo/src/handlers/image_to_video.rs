//! Image-to-video HTTP surface (#3098):
//!
//! - `GET  /api/video/motion-templates`        — the data-driven catalog
//! - `POST /api/video/image-to-video`          — template + still image + optional prompt → queued run
//! - `GET  /api/video/image-to-video/:id`      — run state and its timeline
//! - `GET  /api/video/exports/:id/download`    — the rendered clip
//!
//! Refusals are sanitized client messages (no internal paths, no engine
//! detail); a rejected still image never reaches the disk.

use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

use botsecurity_core::content_disposition::attachment_disposition;
use botsecurity_core::upload_policy::{self, UploadClass};

use crate::engine::image_to_video::{ImageToVideoSubmitError, ValidatedStillImage};
use crate::engine::scope_for;
use crate::engine::templates;
use crate::engine::VideoEngine;
use crate::requests::*;
use crate::responses::*;
use crate::routes::AppState;
use crate::safe_error::SafeErrorResponse;

#[derive(Debug, serde::Deserialize)]
pub struct ImageToVideoListQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// The motion template catalog, as the picker consumes it.
pub async fn list_motion_templates(State(_state): State<Arc<AppState>>) -> impl IntoResponse {
    let infos: Vec<MotionTemplateInfo> = templates::catalog()
        .templates()
        .iter()
        .map(MotionTemplateInfo::from)
        .collect();
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({ "templates": infos })),
    )
}

/// Lists recent image-to-video runs for the authenticated owner. This is a
/// read-only discovery path; it never submits or resumes a generation.
pub async fn list_image_to_video_runs(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ImageToVideoListQuery>,
) -> Response {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection.into_response(),
    };
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let offset = query.offset.unwrap_or(0).max(0);
    let engine = VideoEngine::new(state.conn.clone());
    match engine.list_image_to_video_runs(&scope, limit + 1, offset).await {
        Ok(mut items) => {
            let has_more = items.len() > limit as usize;
            if has_more { items.truncate(limit as usize); }
            (StatusCode::OK, axum::Json(serde_json::json!({
                "items": items,
                "has_more": has_more,
                "offset": offset,
                "limit": limit,
            }))).into_response()
        }
        Err(error) => {
            log::error!("image-to-video history lookup failed: {error}");
            SafeErrorResponse::internal_error().into_response()
        }
    }
}

/// Multipart fields the picker sends.
struct UploadedImage {
    file_name: String,
    content_type: String,
    bytes: Vec<u8>,
}

/// Validates the multipart body and queues the run. Answers `202` with the
/// pending run so the caller can poll it or watch the progress WebSocket.
pub async fn create_image_to_video(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    mut multipart: axum::extract::Multipart,
) -> Response {
    // Refuse an oversized body before it is buffered.
    if let Err(error) = upload_policy::check_declared_length(UploadClass::Image, &headers) {
        return upload_policy::rejection_json(&error, &headers).into_response();
    }

    // The tenant is the verified caller, never a multipart field: a body can
    // not choose another organization or bot (GHSA-rp5g-2pq5-ghh7).
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection.into_response(),
    };

    let mut template_id = String::new();
    let mut prompt = String::new();
    let mut duration_text = String::new();
    let mut aspect_text = String::new();
    let mut project_text = String::new();
    let mut name_text = String::new();
    let mut image: Option<UploadedImage> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        let field_name = field.name().unwrap_or("").to_string();
        let file_name = field
            .file_name()
            .map(|value| value.to_string())
            .unwrap_or_else(String::new);
        let content_type = field
            .content_type()
            .map(|value| value.to_string())
            .unwrap_or_else(String::new);
        let bytes = match field.bytes().await {
            Ok(bytes) => bytes,
            Err(e) => {
                log::error!("image-to-video multipart read failed: {e}");
                return bad_request("Could not read the submitted image");
            }
        };

        match field_name.as_str() {
            "template_id" => template_id = as_text(&bytes),
            "prompt" => prompt = as_text(&bytes),
            "duration_ms" => duration_text = as_text(&bytes),
            "aspect" => aspect_text = as_text(&bytes),
            "project_id" => project_text = as_text(&bytes),
            "name" => name_text = as_text(&bytes),
            "image" => {
                image = Some(UploadedImage {
                    file_name,
                    content_type,
                    bytes: bytes.to_vec(),
                })
            }
            // `bot_id` / `organization_id` are deliberately ignored: the
            // tenant comes from the verified scope above.
            _ => {}
        }
    }

    if template_id.trim().is_empty() {
        return bad_request("A motion template is required");
    }
    let image = match image {
        Some(image) => image,
        None => return bad_request("A still image is required"),
    };

    // The still image is validated against the shared image policy before
    // anything is persisted, so a wrong format or an oversized file fails
    // here with a clean message and leaves no file behind.
    let validated = match upload_policy::validate_upload(
        UploadClass::Image,
        &image.file_name,
        &image.content_type,
        &image.bytes,
    ) {
        Ok(upload) => upload,
        Err(error) => {
            log::warn!("image-to-video still image refused: {}", error.log_detail());
            return upload_policy::rejection_json(&error, &headers).into_response();
        }
    };

    let mut request = ImageToVideoSubmitRequest {
        template_id: template_id.trim().to_string(),
        prompt: Some(prompt),
        duration_ms: match parse_duration_ms(&duration_text) {
            Ok(value) => value,
            Err(message) => return bad_request(&message),
        },
        aspect: Some(aspect_text.trim().to_string()).filter(|value| !value.is_empty()),
        project_id: match parse_optional_uuid(&project_text, "project_id") {
            Ok(value) => value,
            Err(message) => return bad_request(&message),
        },
        name: Some(name_text),
    };
    let prompt_blank = request
        .prompt
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty();
    if prompt_blank {
        request.prompt = None;
    }
    let name_blank = request
        .name
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty();
    if name_blank {
        request.name = None;
    }

    let engine = VideoEngine::new(state.conn.clone());
    let still = ValidatedStillImage {
        filename: validated.filename,
        mime: validated.mime,
        bytes: image.bytes,
    };

    match engine
        .submit_image_to_video(&scope, &request, &still, state.cache.as_ref())
        .await
    {
        Ok(submission) => {
            let template = match templates::catalog().find(&request.template_id) {
                Some(template) => MotionTemplateInfo::from(template),
                None => {
                    return internal_error();
                }
            };
            let body = ImageToVideoSubmitResponse {
                export_id: submission.export_id,
                project_id: submission.project_id,
                template,
                status: "pending".to_string(),
                duration_ms: submission.job.duration_ms,
                aspect: submission.job.aspect,
                estimated_cost_usd: submission.job.estimated_cost_usd,
                cost_cap_usd: templates::run_cost_cap_usd(),
            };
            (StatusCode::ACCEPTED, axum::Json(serde_json::json!(body))).into_response()
        }
        Err(ImageToVideoSubmitError::Database(message)) => {
            log::error!("image-to-video submit failed: {message}");
            internal_error()
        }
        Err(ImageToVideoSubmitError::Storage(message)) => {
            log::error!("image-to-video submit failed: {message}");
            internal_error()
        }
        Err(error) => (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!(SafeErrorResponse::bad_request(
                error.to_string()
            ))),
        )
            .into_response(),
    }
}

/// Run state: the export row plus the ordered timeline frames that carry the
/// template, prompt, model, cost and duration.
pub async fn get_image_to_video_run(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(export_id): Path<Uuid>,
) -> Response {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection.into_response(),
    };
    let engine = VideoEngine::new(state.conn.clone());
    match engine.owned_project_of_export(&scope, export_id).await {
        Ok(_) => {}
        Err(diesel::result::Error::NotFound) => return not_found("Render run"),
        Err(e) => {
            log::error!("image-to-video run authorization failed for {export_id}: {e}");
            return internal_error();
        }
    }

    match engine.get_image_to_video_run(export_id).await {
        Ok(run) => (StatusCode::OK, axum::Json(serde_json::json!(run))).into_response(),
        Err(diesel::result::Error::NotFound) => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!(SafeErrorResponse::not_found(
                "Render run"
            ))),
        )
            .into_response(),
        Err(e) => {
            log::error!("image-to-video run lookup failed: {e}");
            internal_error()
        }
    }
}

/// Streams the rendered clip as an attachment.
pub async fn download_export(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(export_id): Path<Uuid>,
) -> Response {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection.into_response(),
    };
    let engine = VideoEngine::new(state.conn.clone());
    // Owner check before the file name is built or the clip is read.
    match engine.owned_project_of_export(&scope, export_id).await {
        Ok(_) => {}
        Err(diesel::result::Error::NotFound) => return not_found("Render run"),
        Err(e) => {
            log::error!("Render download authorization failed for {export_id}: {e}");
            return internal_error();
        }
    }

    let export = match engine.get_export_status(export_id).await {
        Ok(export) => export,
        Err(diesel::result::Error::NotFound) => {
            return not_found("Render run");
        }
        Err(e) => {
            log::error!("image-to-video download lookup failed: {e}");
            return internal_error();
        }
    };

    if export.status != "completed" {
        return bad_request("The clip is not ready yet");
    }

    let format = match export.format.as_str() {
        "mp4" | "webm" | "mov" | "mkv" => export.format.clone(),
        _ => {
            return bad_request("The clip format is not downloadable");
        }
    };
    let mime = match format.as_str() {
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        _ => "video/x-matroska",
    };

    let path = format!(
        "{}/{}.{}",
        crate::render::export_output_dir(),
        export_id,
        format
    );
    let data = match std::fs::read(&path) {
        Ok(data) => data,
        Err(e) => {
            log::error!("image-to-video download read failed for {export_id}: {e}");
            return not_found("Clip");
        }
    };

    let file_name = format!("clip-{export_id}.{format}");
    let headers = [
        (axum::http::header::CONTENT_TYPE, mime.to_string()),
        (
            axum::http::header::CONTENT_DISPOSITION,
            attachment_disposition(&file_name),
        ),
        (axum::http::header::CONTENT_LENGTH, data.len().to_string()),
        (
            axum::http::header::X_CONTENT_TYPE_OPTIONS,
            "nosniff".to_string(),
        ),
    ];
    (headers, data).into_response()
}

fn as_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}

fn parse_duration_ms(raw: &str) -> Result<Option<i64>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    // Any integer is passed through: the catalog owns the positivity and
    // range rules, so a bad value is one typed refusal, not two vocabularies.
    match trimmed.parse::<i64>() {
        Ok(value) => Ok(Some(value)),
        Err(_) => Err("duration_ms must be a whole number of milliseconds".to_string()),
    }
}

fn parse_optional_uuid(raw: &str, field: &str) -> Result<Option<Uuid>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match Uuid::parse_str(trimmed) {
        Ok(value) => Ok(Some(value)),
        Err(_) => Err(format!("{field} must be a valid id")),
    }
}

fn bad_request(message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        axum::Json(serde_json::json!(SafeErrorResponse::bad_request(message))),
    )
        .into_response()
}

fn not_found(resource: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!(SafeErrorResponse::not_found(resource))),
    )
        .into_response()
}

fn internal_error() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!(SafeErrorResponse::internal_error())),
    )
        .into_response()
}

#[cfg(test)]
#[path = "image_to_video_tests.rs"]
mod image_to_video_tests;
