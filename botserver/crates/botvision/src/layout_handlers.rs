//! HTTP surface of the layout parser (#3091).
//!
//! Two ways in: a synchronous parse for a caller that wants the layout right
//! away (the knowledge-base ingestion path and the acceptance test), and a job
//! for a multi-page scan that takes minutes. Both accept the file as base64 in
//! a JSON body, so no multipart parser is needed, and both answer a corrupt or
//! encrypted file with a sanitized message instead of a stack trace.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::handlers::resolve_branch;
use crate::layout::{self, DocumentLayout, LayoutError, LayoutSource, ParseOptions};
use crate::queue::{JobStatus, LayoutJobRequest, LayoutQueue};

/// Submitted payload.
#[derive(Debug, Deserialize)]
pub struct LayoutSubmitRequest {
    /// Name handed to the OCR engine.
    pub file_name: String,
    /// Declared media type; the magic bytes still decide.
    pub mime_type: String,
    /// File bytes, base64.
    pub data_base64: String,
    /// Caller identifier; generated when absent.
    pub document_id: Option<String>,
    /// Parser knobs.
    pub options: Option<ParseOptions>,
}

/// Accepts a layout job and returns its id.
pub async fn submit_layout_job(
    headers: HeaderMap,
    Json(request): Json<LayoutSubmitRequest>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, String)> {
    let data = decode_payload(&request)?;
    let queue = LayoutQueue::global();
    let branch_id = resolve_branch(&headers)?;
    if let Some(document_id) = request.document_id.as_deref() {
        if let Some(existing) = queue.find_reusable(branch_id, document_id) {
            return Ok((
                StatusCode::OK,
                Json(json!({
                    "job_id": existing.id,
                    "status": existing.status,
                    "reused": true
                })),
            ));
        }
    }
    let job_id = queue
        .submit(LayoutJobRequest {
            branch_id,
            document_id: request.document_id.clone(),
            file_name: request.file_name.clone(),
            mime_type: request.mime_type.clone(),
            data,
            options: request.options.clone().unwrap_or_else(Default::default),
        })
        .map_err(|error| failure("botvision::layout::submit", &error))?;
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"job_id": job_id, "status": "queued"})),
    ))
}

/// Parses a document and returns the layout immediately.
pub async fn parse_layout_document(
    Json(request): Json<LayoutSubmitRequest>,
) -> Result<Json<DocumentLayout>, (StatusCode, String)> {
    let data = decode_payload(&request)?;
    let options = request.options.clone().unwrap_or_else(Default::default);
    let source = source_of(&request, data);
    let engine: Box<dyn layout::LayoutOcrEngine> = match layout::ReqwestOcrEngine::from_stack() {
        Some(engine) => Box::new(engine),
        None => Box::new(layout::MissingEngine),
    };
    let document = layout::parse_document(&source, &options, engine.as_ref(), None)
        .await
        .map_err(|error| failure("botvision::layout::parse", &error))?;
    Ok(Json(document))
}

/// Reads one job: status, per-page status and, once finished, the outputs.
pub async fn get_layout_job(
    headers: HeaderMap,
    Path(job_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    let queue = LayoutQueue::global();
    let Some(job) = queue.get(job_id, branch) else {
        log::warn!("layout job {job_id} is unknown; answering a sanitized not-found");
        let sanitized = botsecurity_core::error_sanitizer::log_and_sanitize_str(
            "layout job not found",
            "botvision::layout::job",
            None,
        );
        return Err((StatusCode::NOT_FOUND, sanitized.message));
    };
    let mut value = serde_json::to_value(&job).unwrap_or_else(|error| {
        log::error!("layout job {job_id} could not be serialized: {error}");
        Value::Null
    });
    if job.status == JobStatus::Completed && value.is_object() {
        if let Some(layout) = job.layout.as_ref() {
            value["outputs"] = json!({
                "markdown": layout.markdown,
                "searchable_text": layout.searchable_text,
                "json": layout.to_json_value(),
            });
        }
    }
    Ok(Json(value))
}

/// The caller's recent layout jobs.
pub async fn list_layout_jobs(headers: HeaderMap) -> Result<Json<Value>, (StatusCode, String)> {
    let queue = LayoutQueue::global();
    let jobs = queue.list(resolve_branch(&headers)?, 100);
    Ok(Json(json!({ "items": jobs })))
}

/// Builds the parser input from a request and its decoded bytes.
fn source_of(request: &LayoutSubmitRequest, data: Vec<u8>) -> LayoutSource {
    let mut source = LayoutSource::new(data, request.file_name.clone(), request.mime_type.clone());
    if let Some(document_id) = request.document_id.clone() {
        source = source.with_document_id(document_id);
    }
    source
}

/// Decodes the base64 payload, refusing an oversized one before it allocates.
fn decode_payload(request: &LayoutSubmitRequest) -> Result<Vec<u8>, (StatusCode, String)> {
    let limit = layout::images::MAX_DOCUMENT_BYTES / 3 * 4 + 8;
    if request.data_base64.len() > limit {
        log::warn!("layout submit: payload exceeds the {} byte budget", limit);
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            LayoutError::PayloadTooLarge.message(),
        ));
    }
    base64::engine::general_purpose::STANDARD
        .decode(request.data_base64.as_bytes())
        .map_err(|error| {
            log::warn!("layout submit: payload is not valid base64: {error}");
            botsecurity_core::error_sanitizer::log_and_sanitize_tuple(
                &error,
                "botvision::layout::payload",
                StatusCode::BAD_REQUEST,
            )
        })
}

/// Sanitized failure for a handler: a file problem is the caller's to fix, an
/// engine problem is ours.
fn failure(context: &str, error: &LayoutError) -> (StatusCode, String) {
    let status = if error.is_file_error() {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    botsecurity_core::error_sanitizer::log_and_sanitize_tuple(error, context, status)
}
