//! Read-only Office previews for the Drive modal.
//!
//! Chat/automation output often lands in Drive as a real `.docx`, `.xlsx` or
//! `.pptx`. Drive could download those bytes but had no renderer, so clicking
//! one fell through to a raw text dump. This module turns the three formats
//! into a safe HTML fragment:
//!
//! - DOCX/DOC/ODT/RTF: the existing `docx-rs` converter used by the editor;
//! - XLSX/XLS/XLSB/ODS: `calamine`, one HTML table per worksheet (bounded);
//! - PPTX/PPT: the slide XML text runs, one card per slide.
//!
//! #3718 — a preview is a derived artifact. Its source classification is read
//! from the OOXML custom properties or the Docs metadata sidecar before any
//! bytes are rendered. A missing/unknown classification is refused with a
//! typed code; the route never emits an unlabeled preview.
//!
//! Everything user-authored is escaped; the only HTML emitted is the wrapper.

mod docx;
mod sheet;
mod shell;
mod slides;

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::Json;
use botsecurity_core::artifact_classification::{
    codes, evaluate, read_ooxml_classification, ArtifactDecision, ArtifactGrant, ArtifactKind,
    Classification, ClassificationError,
};
use chrono::Utc;
use serde::Deserialize;

use crate::auth::DocUser;
use crate::state::DocState;

pub use shell::preview_html_with_classification;

#[derive(Debug, Deserialize)]
pub struct OfficePreviewQuery {
    pub bucket: String,
    pub path: String,
}

/// GET /api/files/office-preview?bucket=&path=
///
/// The bucket and path are client-named, so the same tenant gate as
/// `POST /api/docs/open-from-drive` runs first (#3172): a foreign bucket or a
/// path in another member's namespace answers `403`, never a read.
pub async fn handle_office_preview(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<OfficePreviewQuery>,
) -> Result<Html<String>, (StatusCode, Json<serde_json::Value>)> {
    let bucket = query.bucket.trim();
    if bucket.is_empty() || query.path.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "bucket and path are required",
                "code": "office_preview_invalid_request",
            })),
        ));
    }
    let access = botdrive::tenant_access::authorize(
        state.pool.as_ref(),
        botdrive::tenant_access::BucketRequest::new(user.id(), &state.bucket_name, bucket),
    );
    if !access.is_allowed() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "access denied for this bucket",
                "code": "office_preview_denied",
            })),
        ));
    }
    let owner = crate::storage_core::sanitize_owner(user.id());
    if !botdrive::tenant_access::path_belongs_to_owner(&query.path, &owner) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "access denied for this path",
                "code": "office_preview_denied",
            })),
        ));
    }
    let bytes = state
        .drive
        .get_object(bucket, &query.path)
        .await
        .map_err(|error| {
            log::warn!(
                "office preview: drive read of {}/{} failed: {error}",
                bucket,
                query.path
            );
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "error": "file not found",
                    "code": "office_preview_not_found",
                })),
            )
        })?;
    let extension = query.path.rsplit('.').next().unwrap_or("").to_lowercase();
    let file_name = query.path.rsplit('/').next().unwrap_or(&query.path);

    let classification = classification_for(&state, bucket, &query.path, &bytes).await?;
    let grant = ArtifactGrant::viewer();
    let metadata = match evaluate(ArtifactKind::Preview, &classification, &grant, Utc::now()) {
        ArtifactDecision::Allow(metadata) | ArtifactDecision::Downgrade(metadata) => metadata,
        ArtifactDecision::Deny(denial) => {
            log::warn!(
                "office preview refused for {}/{}: {}",
                bucket,
                query.path,
                denial.code
            );
            return Err(denial_response(denial));
        }
    };

    preview_html_with_classification(file_name, &extension, &bytes, Some(&metadata))
        .map(Html)
        .map_err(|error| {
            log::warn!(
                "office preview: conversion of {} failed: {error}",
                query.path
            );
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "error": error,
                    "code": "office_preview_unsupported",
                })),
            )
        })
}

/// Source classification, in priority order:
///
/// 1. the Office package's own custom properties (the document travels with
///    its label);
/// 2. the Docs metadata sidecar written beside a package saved by the editor.
///
/// Neither source present is a refusal. No implicit tenant default is applied.
async fn classification_for(
    state: &DocState,
    bucket: &str,
    path: &str,
    bytes: &[u8],
) -> Result<Classification, (StatusCode, Json<serde_json::Value>)> {
    match read_ooxml_classification(bytes) {
        Ok(classification) => return Ok(classification),
        Err(ClassificationError::Missing) => {}
        Err(error) => return Err(classification_response(error)),
    }

    if let Some(sidecar) = sidecar_path(path) {
        if let Ok(raw) = state.drive.get_object(bucket, &sidecar).await {
            if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&raw) {
                match Classification::from_metadata(&value) {
                    Ok(classification) => return Ok(classification),
                    Err(error) => return Err(classification_response(error)),
                }
            }
        }
    }
    Err(classification_response(ClassificationError::Missing))
}

/// `users/x/docs/id.docx` -> `users/x/docs/id.meta.json`. The Docs editor keeps
/// one sidecar per document, so a package exported beside the HTML shares it.
fn sidecar_path(path: &str) -> Option<String> {
    let (directory, file) = path.rsplit_once('/')?;
    let stem = file.rsplit_once('.')?.0;
    if stem.is_empty() {
        return None;
    }
    Some(format!("{directory}/{stem}.meta.json"))
}

fn classification_response(
    error: ClassificationError,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(serde_json::json!({
            "error": error.to_string(),
            "code": error.code(),
        })),
    )
}

fn denial_response(
    denial: botsecurity_core::artifact_classification::ArtifactDenial,
) -> (StatusCode, Json<serde_json::Value>) {
    let status = if denial.code == codes::VIEW_DENIED {
        StatusCode::FORBIDDEN
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };
    (
        status,
        Json(serde_json::json!({
            "error": denial.explanation,
            "code": denial.code,
            "alternative": denial.alternative,
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::sidecar_path;

    #[test]
    fn a_sidecar_is_derived_from_the_package_stem() {
        assert_eq!(
            sidecar_path("users/u/docs/abc.docx").as_deref(),
            Some("users/u/docs/abc.meta.json")
        );
        assert_eq!(
            sidecar_path("users/u/docs/abc.final.xlsx").as_deref(),
            Some("users/u/docs/abc.final.meta.json")
        );
        assert_eq!(sidecar_path("no-directory.docx"), None);
        assert_eq!(sidecar_path("users/u/docs/README"), None);
    }
}
