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
use crate::storage_docx_source::{DocxPackage, DocxRegenerate};
use crate::storage_drive::{DriveSaveReport, save_document_with_report_and_policy_at};
use crate::storage_save_back_error::SaveBackError;
use crate::storage_save_version::DocsSaveError;
use crate::types_core::{DocsSaveResponse, SaveTargetInfo};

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
    /// #3264 — typed reason behind a `regenerated` fidelity.
    pub fidelity_reason: Option<String>,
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
        response.fidelity_reason = self.fidelity_reason.clone();
        response.docx_patch = self.docx_patch.clone();
        response.message = Some(self.message.clone());
    }
}

/// Canonical `.docx` sibling of a Docs body path.
fn docx_sibling_path(body_path: &str) -> String {
    body_path
        .strip_suffix(".html")
        .map(|base| format!("{base}.docx"))
        .unwrap_or_else(|| format!("{body_path}.docx"))
}

/// Fill the payload for a save that only reached the Docs copy.
///
/// Docs defaults to a real DOCX package: the response names that `.docx`
/// object and its package fidelity instead of reporting an HTML-only copy.
pub fn describe_namespace_target(
    response: &mut DocsSaveResponse,
    bucket: &str,
    report: &DriveSaveReport,
) {
    let docx_path = docx_sibling_path(&report.path);
    let (target_path, fidelity, message) = match report.docx.as_ref() {
        Some(DocxPackage::Preserved(_)) => (
            docx_path.clone(),
            SaveFidelity::Preserved,
            format!("Saved to {docx_path}"),
        ),
        Some(DocxPackage::Regenerated {
            key,
            source_key: None,
            reason: None,
            ..
        }) => (
            key.clone(),
            SaveFidelity::Regenerated,
            format!("Saved to {key}"),
        ),
        _ => (
            report.path.clone(),
            SaveFidelity::ModelOnly,
            format!("Saved to {}", report.path),
        ),
    };
    response.target = Some(SaveTargetInfo {
        bucket: bucket.to_string(),
        path: target_path.clone(),
        in_place: true,
    });
    response.overwrote = report.overwrote;
    response.previous_size = None;
    response.new_size = Some(report.size);
    response.previous_version = Some(report.previous_version.to_string());
    response.new_version = Some(report.version.to_string());
    response.fidelity = Some(fidelity.as_str().to_string());
    response.message = Some(if !report.overwrote && report.version == report.previous_version {
        format!("No changes to save to {target_path}")
    } else {
        message
    });
}

/// #3264 — the Docs copy was saved but the DOCX package beside it could not be
/// refreshed. Say `model_only` with the typed reason and name the untouched
/// package, so a later export can never look like it preserved the formatting.
/// #4210 — when the caller explicitly opted into a rebuild, the separate
/// `.regenerated.docx` copy is the target and the response says `regenerated`,
/// while the stored/opened package stays untouched.
pub(crate) fn apply_package_refusal(
    response: &mut DocsSaveResponse,
    bucket: &str,
    report: &DriveSaveReport,
) {
    if let Some(DocxPackage::Regenerated {
        report: patch,
        reason,
        key,
        source_key,
    }) = report.docx.as_ref()
    {
        // A brand-new document now gets its default `.docx` package generated
        // in place; that is the canonical save, not a lower-fidelity copy.
        if source_key.is_none() && reason.is_none() {
            return;
        }
        response.target = Some(SaveTargetInfo {
            bucket: bucket.to_string(),
            path: key.clone(),
            in_place: false,
        });
        response.fidelity = Some(SaveFidelity::Regenerated.as_str().to_string());
        response.fidelity_reason = reason.clone();
        response.docx_patch = Some(patch.clone());
        let opened = source_key
            .as_deref()
            .map(|source| format!("; the opened file {source} was left untouched"))
            .unwrap_or_default();
        response.message = Some(format!(
            "Saved a lower-fidelity copy to {key} (rebuilt from the editor model; formatting the model cannot express was not preserved){opened}"
        ));
        return;
    }
    let Some(DocxPackage::NotWritten {
        key,
        code,
        report: patch,
    }) = report.docx.as_ref()
    else {
        return;
    };
    // A write-back refusal already named the opened Drive file and its reason;
    // keep that (the more specific one) and only add what is missing.
    if response.untouched_source.is_none() {
        response.fidelity = Some(SaveFidelity::ModelOnly.as_str().to_string());
        response.fidelity_reason = Some(code.clone());
        response.docx_patch = Some(patch.clone());
        response.untouched_source = Some(SaveTargetInfo {
            bucket: bucket.to_string(),
            path: key.clone(),
            in_place: false,
        });
    }
    let base = response.message.clone().unwrap_or_default();
    response.message = Some(format!(
        "{base} (the stored DOCX package {key} was left untouched: {code})"
    ));
}

/// #3264 — which plan refusals still let the Docs copy be written.
///
/// A package Docs cannot patch, a format it cannot write back, or a rebuild the
/// caller asked for that failed all keep the edit in the Docs copy and report
/// `model_only`; an authorization, conflict or missing-target refusal aborts the
/// whole save so neither store is mutated.
pub(crate) fn keeps_docs_copy(error: &SaveBackError) -> bool {
    matches!(
        error,
        SaveBackError::NotRepresentable { .. }
            | SaveBackError::FidelityRefused { .. }
            | SaveBackError::RegenerateFailed { .. }
    )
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
    // #3264 — the Docs copy holds the edit; the opened file is untouched and
    // the response says both with the typed reason instead of implying a save.
    response.fidelity = Some(SaveFidelity::ModelOnly.as_str().to_string());
    response.fidelity_reason = Some(error.code().to_string());
    let (_, key) = error.target();
    response.untouched_source = Some(SaveTargetInfo {
        bucket: bucket.to_string(),
        path: key.to_string(),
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
    let noop = !report.overwrote && report.version == report.previous_version;
    response.message = Some(if noop {
        format!(
            "No changes to save to {} (this document is not linked to a Drive file; re-open it from Drive to write back)",
            report.path
        )
    } else {
        format!(
            "Saved to {} (this document is not linked to a Drive file; re-open it from Drive to write back)",
            report.path
        )
    });
    apply_package_refusal(response, bucket, report);
}

/// Save a document: always the Docs copy, plus the opened Drive object when a
/// binding exists and the format can carry the edit.
///
/// The order matters — plan (authorize + conflict check + bytes), then the Docs
/// copy, then the write-back — so a typed refusal never mutates anything.
/// `request.regenerate` is the caller's explicit opt-in (#3264) to rebuild a
/// package that cannot be patched; without it the save never rebuilds.
pub async fn save_with_write_back(
    state: &DocState,
    user_id: &str,
    doc_id: &str,
    request: &SaveBackRequest<'_>,
) -> Result<DocsSaveResponse, (StatusCode, Json<Value>)> {
    let store = DriveSaveBackStore::from_state(state);
    let save_back = SourceSaveBack::new(&store, &state.bucket_name, user_id, doc_id);
    let policy = TenantSaveBackPolicy::new(state.pool.as_ref(), &state.bucket_name, user_id);

    let mut unwritten: Option<SaveBackError> = None;
    if request.requested.is_some() {
        state.forget_save_binding_absent(user_id, doc_id).await;
    }
    let known_unbound = request.requested.is_none()
        && state.save_binding_absent(user_id, doc_id).await;
    let plan_result = if known_unbound {
        Ok(None)
    } else {
        save_back.plan(&policy, &request).await
    };
    let plan = match plan_result {
        Ok(plan) => plan,
        // #3264 — a format Docs cannot write back, a package it cannot patch
        // without losing formatting, or a failed explicit rebuild is reported,
        // not fatal: the Docs copy still holds the user's edit and the response
        // names both objects.
        Err(error) if keeps_docs_copy(&error) => {
            unwritten = Some(error);
            None
        }
        Err(error) => {
            log::warn!("docs save refused for {doc_id}: {}", error.code());
            return Err(error.into_response());
        }
    };
    if plan.is_none() && request.requested.is_none() && unwritten.is_none() {
        state.mark_save_binding_absent(user_id, doc_id).await;
    }

    // A bound Drive regeneration is written to its own sibling copy by the
    // save-back plan (#4255); the Docs sibling package stays untouched. Only
    // an unbound document (imported into the Docs namespace) needs the package
    // refresh to produce the explicit `.regenerated.docx` copy.
    let docs_regenerate = if plan.is_some() {
        DocxRegenerate::Refuse
    } else {
        request.regenerate
    };
    let report = save_document_with_report_and_policy_at(
        state,
        user_id,
        doc_id,
        request.title,
        request.content,
        docs_regenerate,
        request.expected_version,
    )
    .await
    .map_err(|error| match error {
        // #3710 — a stale base never touches the Docs copy or the opened
        // Drive object; the 409 names the current revision and body.
        DocsSaveError::VersionConflict(conflict) => (*conflict).into_response(),
        DocsSaveError::Failed(message) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &message,
                    "botdocs::save_back",
                    None
                )
            })),
        ),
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
            if plan.content_type == DOCX_CONTENT_TYPE
                && plan.fidelity != SaveFidelity::Regenerated
            {
                // Keep the durable sibling in step with what the source now
                // holds, so exports no longer fall back to a rebuild. An
                // explicit lower-fidelity rebuild writes a distinct Drive copy
                // (#4255); the recoverable sibling package stays untouched.
                if let Err(error) = crate::storage_docx_source::persist_original_docx(
                    state,
                    user_id,
                    doc_id,
                    &plan.bytes,
                    request.content,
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
            None => {
                describe_namespace_target(&mut response, &state.bucket_name, &report);
                apply_package_refusal(&mut response, &state.bucket_name, &report);
            }
        },
    }
    Ok(response)
}
