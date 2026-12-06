//! What a save actually wrote, and the HTTP payload that says so (#3267).

use axum::Json;
use axum::http::StatusCode;
use serde_json::{Value, json};

use super::store::{
    DOCX_CONTENT_TYPE, DriveSaveBackStore, SaveBackRequest, SaveFidelity, TenantSaveBackPolicy,
};
use super::write::SourceSaveBack;
use crate::docx_patch::DocxPatchReport;
use crate::state::DocState;
use crate::storage_drive::{DriveSaveReport, save_document_with_report};
use crate::storage_save_back_error::SaveBackError;
use crate::types_core::{DocsSaveResponse, DriveSource, SaveTargetInfo};

/// Result of a completed in-place write.
#[derive(Debug, Clone)]
pub struct SaveBackOutcome {
    pub target: SaveTargetInfo,
    pub overwrote: bool,
    pub previous_size: u64,
    pub new_size: u64,
    pub previous_version: String,
    pub new_version: String,
    pub fidelity: SaveFidelity,
    /// #3263 — paragraph counts of a DOCX patch (absent for other formats).
    pub docx_patch: Option<DocxPatchReport>,
    pub message: String,
}

impl SaveBackOutcome {
    /// Copy the outcome onto the HTTP payload.
    pub fn apply(&self, response: &mut DocsSaveResponse) {
        response.target = Some(self.target.clone());
        response.overwrote = self.overwrote;
        response.previous_size = Some(self.previous_size);
        response.new_size = Some(self.new_size);
        response.previous_version = Some(self.previous_version.clone());
        response.new_version = Some(self.new_version.clone());
        response.fidelity = Some(self.fidelity.as_str().to_string());
        response.docx_patch = self.docx_patch.clone();
        response.message = Some(self.message.clone());
    }
}

/// Fill the payload for a save that only reached the Docs copy.
pub fn describe_namespace_target(
    response: &mut DocsSaveResponse,
    bucket: &str,
    report: &DriveSaveReport,
) {
    response.target = Some(SaveTargetInfo {
        bucket: bucket.to_string(),
        path: report.path.clone(),
        in_place: true,
    });
    response.overwrote = report.overwrote;
    response.previous_size = None;
    response.new_size = Some(report.size);
    response.previous_version = Some(report.previous_version.to_string());
    response.new_version = Some(report.version.to_string());
    response.fidelity = Some(SaveFidelity::Html.as_str().to_string());
    response.message = Some(format!("Saved to {}", report.path));
}

/// Fill the payload for a save whose opened file was deliberately not written.
pub fn describe_unwritten_source(
    response: &mut DocsSaveResponse,
    bucket: &str,
    report: &DriveSaveReport,
    error: &SaveBackError,
) {
    describe_namespace_target(response, bucket, report);
    response.target = Some(SaveTargetInfo {
        bucket: bucket.to_string(),
        path: report.path.clone(),
        in_place: false,
    });
    // #3263 — a fidelity refusal names the paragraphs it could not patch, so
    // the editor can show why the opened file stayed untouched.
    if let SaveBackError::FidelityRefused {
        report: patch_report,
        ..
    } = error
    {
        response.docx_patch = Some((*patch_report).clone());
    }
    let (_, key) = error.target();
    response.message = Some(format!(
        "Saved to {} (the opened file {key} was left untouched: {})",
        report.path,
        error.message()
    ));
}

/// Fill the payload for a `drive-…` document with no source binding — an id
/// opened before the binding existed, or a binding that was deleted. The write
/// reached only the Docs copy, and the response says exactly that instead of
/// implying the Drive file changed.
pub fn describe_unbound_source(response: &mut DocsSaveResponse, bucket: &str, report: &DriveSaveReport) {
    describe_namespace_target(response, bucket, report);
    response.target = Some(SaveTargetInfo {
        bucket: bucket.to_string(),
        path: report.path.clone(),
        in_place: false,
    });
    response.message = Some(format!(
        "Saved to {} (this document is not linked to a Drive file; re-open it from Drive to write back)",
        report.path
    ));
}

/// Save a document: always the Docs copy, plus the opened Drive object when a
/// binding exists and the format can carry the edit.
///
/// The order matters — plan (authorize + conflict check + bytes), then the Docs
/// copy, then the write-back — so a typed refusal never mutates anything.
pub async fn save_with_write_back(
    state: &DocState,
    user_id: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    requested: Option<&DriveSource>,
    overwrite: bool,
) -> Result<DocsSaveResponse, (StatusCode, Json<Value>)> {
    let store = DriveSaveBackStore::from_state(state);
    let save_back = SourceSaveBack::new(&store, &state.bucket_name, user_id, doc_id);
    let policy = TenantSaveBackPolicy::new(state.pool.as_ref(), &state.bucket_name, user_id);
    let request = SaveBackRequest {
        content,
        overwrite,
        requested,
    };

    let mut unwritten: Option<SaveBackError> = None;
    let plan = match save_back.plan(&policy, &request).await {
        Ok(plan) => plan,
        // A format Docs cannot write back, or a package it cannot patch without
        // losing formatting, is reported, not fatal: the Docs copy still holds
        // the user's edit and the response names both objects.
        Err(
            error @ (SaveBackError::NotRepresentable { .. }
            | SaveBackError::FidelityRefused { .. }),
        ) => {
            unwritten = Some(error);
            None
        }
        Err(error) => {
            log::warn!("docs save refused for {doc_id}: {}", error.code());
            return Err(error.into_response());
        }
    };

    let report = save_document_with_report(state, user_id, doc_id, title, content)
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error,
                        "botdocs::save_back",
                        None
                    )
                })),
            )
        })?;

    let mut response = DocsSaveResponse {
        id: doc_id.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    match plan {
        Some(plan) => {
            let outcome = save_back
                .write(&policy, &plan)
                .await
                .map_err(SaveBackError::into_response)?;
            if plan.content_type == DOCX_CONTENT_TYPE {
                // Keep the durable sibling in step with what the source now
                // holds, so exports no longer fall back to a rebuild.
                if let Err(error) = crate::storage_docx_source::persist_original_docx(
                    state, user_id, doc_id, &plan.bytes, content,
                )
                .await
                {
                    log::warn!("docs save-back: could not refresh the DOCX copy: {error}");
                }
            }
            outcome.apply(&mut response);
        }
        None => match unwritten {
            Some(error) => {
                describe_unwritten_source(&mut response, &state.bucket_name, &report, &error)
            }
            // A `drive-…` id with no binding is a copy: the Drive file this
            // document was opened from is unknown, so the response must not
            // imply it changed.
            None if doc_id.starts_with("drive-") => {
                describe_unbound_source(&mut response, &state.bucket_name, &report)
            }
            None => describe_namespace_target(&mut response, &state.bucket_name, &report),
        },
    }
    Ok(response)
}
