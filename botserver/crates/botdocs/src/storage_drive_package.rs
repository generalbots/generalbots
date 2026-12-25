//! #2042/#3264 — the DOCX package kept beside a saved document.
//!
//! Split from `storage_drive` so that file stays under the size limit. Nothing
//! here writes a document: it refreshes (or deliberately leaves alone) the
//! `.docx` sibling that makes a faithful export possible.

use crate::storage_cache_scope::get_for_owner;
use crate::state::DocState;
use crate::storage_docx_source::{DocxBytes, DocxFidelity, DocxPackage, DocxRegenerate, DocxSourceError};

/// #2042 — refresh the package kept beside the document.
///
/// #3264 — this never falls back to a rebuild. When the stored package cannot
/// be patched it returns [`DocxSourceError`] and writes nothing, so the package
/// (the only thing that makes a faithful export possible) survives while the
/// Docs HTML copy keeps the user's edit.
pub async fn save_document_as_docx(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    regenerate: DocxRegenerate,
) -> Result<DocxBytes, DocxSourceError> {
    let saved = crate::storage_docx_source::docx_bytes_with_fidelity(
        state,
        user_identifier,
        doc_id,
        title,
        content,
        regenerate,
    )
    .await?;
    if saved.fidelity == DocxFidelity::Degraded {
        // #3264/#4210 — an explicit rebuild of an existing stored package is a
        // distinct lower-fidelity copy; the opened package, its fingerprint and
        // the cache stay byte-for-byte untouched.
        let copy = crate::storage_docx_copy::persist_regenerated_copy(
            state,
            user_identifier,
            doc_id,
            &saved.bytes,
        )
        .await
        .map_err(DocxSourceError::Store)?;
        log::info!(
            "docs: saved regenerated copy {copy} for {doc_id} ({} paragraph(s) preserved, {} re-emitted, patch refused: {})",
            saved.patch.preserved,
            saved.patch.re_emitted,
            saved.patch.warning_codes()
        );
        return Ok(saved);
    }
    // Persist through the same path as the import so the package and its
    // fingerprint stay in step: a later save then knows the HTML this package
    // represents and only patches when the text actually changed.
    crate::storage_docx_source::persist_original_docx(
        state,
        user_identifier,
        doc_id,
        &saved.bytes,
        content,
    )
    .await
    .map_err(DocxSourceError::Store)?;
    if saved.patch.is_refused() {
        log::warn!(
            "docs: saved {doc_id} with the {} package; patch refused ({})",
            saved.fidelity.as_str(),
            saved.patch.warning_codes()
        );
    } else {
        log::info!(
            "docs: saved {doc_id} with the {} package ({} paragraph(s) preserved, {} re-emitted)",
            saved.fidelity.as_str(),
            saved.patch.preserved,
            saved.patch.re_emitted
        );
    }

    Ok(saved)
}

/// #3264 — what the save did with the DOCX package beside the document.
///
/// A document that never had a package returns `None`. A package that could not
/// be patched returns [`DocxPackage::NotWritten`] (the package is untouched),
/// never a silently rebuilt one.
pub(crate) async fn refresh_package(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    docx_path: &str,
    title: &str,
    content: &str,
    regenerate: DocxRegenerate,
) -> Option<DocxPackage> {
    let has_source_package = get_for_owner(user_identifier, doc_id).await.is_some()
        || matches!(
            state
                .drive
                .object_exists(&state.bucket_name, docx_path)
                .await,
            Ok(true)
        )
        || !matches!(
            crate::storage_docx_source::has_source_history(state, user_identifier, doc_id).await,
            Ok(false)
        );
    if !has_source_package {
        return None;
    }
    match save_document_as_docx(state, user_identifier, doc_id, title, content, regenerate).await {
        Ok(saved) if saved.fidelity == DocxFidelity::Preserved => {
            Some(DocxPackage::Preserved(saved.patch))
        }
        Ok(saved) => {
            let reason = saved
                .patch
                .is_refused()
                .then(|| saved.patch.warning_codes());
            let (key, source_key) = if saved.fidelity == DocxFidelity::Degraded {
                (
                    crate::storage_docx_copy::regenerated_copy_key(docx_path),
                    Some(docx_path.to_string()),
                )
            } else {
                (docx_path.to_string(), None)
            };
            Some(DocxPackage::Regenerated {
                report: saved.patch,
                reason,
                key,
                source_key,
            })
        }
        Err(error) => {
            log::warn!(
                "docs: the DOCX package for {doc_id} was not refreshed ({}); the Docs copy holds the edit",
                error
            );
            Some(DocxPackage::NotWritten {
                key: docx_path.to_string(),
                code: error.code().to_string(),
                report: error.report(),
            })
        }
    }
}
