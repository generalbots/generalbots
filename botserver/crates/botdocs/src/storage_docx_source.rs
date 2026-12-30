//! #2042/#2044 — durable source package for DOCX documents.
//!
//! Import keeps the uploaded package next to the document JSON; a save patches
//! the edited text into it and an untouched save returns it byte for byte.
//! Split from `storage_drive` so that file stays under the size limit.
//!
//! #3264 — a patch that cannot be applied (paragraph-count drift, an
//! unpatchable paragraph, an unreadable package) is a typed refusal by default:
//! no bytes are produced and the stored package is left byte-for-byte as it
//! was. Only an explicit [`DocxRegenerate::Allow`] rebuilds from the flattened
//! HTML model, and that result is `degraded`, never `preserved`.

use std::sync::Arc;

use botlib::traits::{BoxFutureUnit, BoxFutureVecU8, DriveRepository};

use crate::docx_patch::{DocxPatchReport, DocxPatchWarning};
use crate::state::{DbPool, DocState};
use crate::storage_cache_scope::{
    cache_content_hash, cache_for_owner, cached_content_hash, get_for_owner,
};
use crate::storage_core::{get_user_docs_path, html_to_paragraphs};
use crate::storage_docx::convert_html_to_docx;

pub use crate::docx_source_types::{
    DocxBytes, DocxFidelity, DocxPackage, DocxRegenerate, DocxSourceError,
};

pub(crate) const DOCX_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// The object-store surface the source snapshot needs, narrowed from
/// [`DriveRepository`] so the persistence path can be exercised without a live
/// bucket. Keys are full object keys inside the bot bucket.
pub(crate) trait DocxSourceStore: Send + Sync + std::fmt::Debug {
    fn read(&self, key: &str) -> BoxFutureVecU8;
    fn write(&self, key: &str, bytes: Vec<u8>, content_type: &str) -> BoxFutureUnit;
}

/// [`DocxSourceStore`] over the bot's Drive bucket — the durable copy that
/// makes fidelity survive a restart.
#[derive(Debug)]
pub(crate) struct DriveDocxSourceStore {
    drive: Arc<dyn DriveRepository>,
    bucket: String,
    /// GHSA-7g4m-qrx4-c49j — the package is rewritten in place, so its public
    /// links must be revoked before the new bytes land.
    pool: Arc<DbPool>,
    #[cfg(test)]
    skip_public_link_revocation: bool,
}

impl DriveDocxSourceStore {
    pub(crate) fn from_state(state: &DocState) -> Self {
        Self {
            drive: Arc::clone(&state.drive),
            bucket: state.bucket_name.clone(),
            pool: Arc::clone(&state.pool),
            #[cfg(test)]
            skip_public_link_revocation: state.skip_public_link_revocation,
        }
    }
}

impl DocxSourceStore for DriveDocxSourceStore {
    fn read(&self, key: &str) -> BoxFutureVecU8 {
        let drive = Arc::clone(&self.drive);
        let bucket = self.bucket.clone();
        let key = key.to_string();
        Box::pin(async move { drive.get_object(&bucket, &key).await })
    }

    fn write(&self, key: &str, bytes: Vec<u8>, content_type: &str) -> BoxFutureUnit {
        let drive = Arc::clone(&self.drive);
        let bucket = self.bucket.clone();
        let pool = Arc::clone(&self.pool);
        #[cfg(test)]
        let skip_revoke = self.skip_public_link_revocation;
        #[cfg(not(test))]
        let skip_revoke = false;
        let key = key.to_string();
        let content_type = content_type.to_string();
        Box::pin(async move {
            // GHSA-7g4m-qrx4-c49j — the package overwrites the key an existing
            // public link resolves. Fail closed: no revocation, no write.
            if !skip_revoke {
                botdrive::drive_handlers::revoke_links_for_pool(&pool, &bucket, &key)
                    .map_err(|e| format!("revoke public links: {e}"))?;
            }
            drive
                .put_object(&bucket, &key, bytes, Some(&content_type))
                .await
        })
    }
}

fn docx_path(user_identifier: &str, doc_id: &str) -> String {
    format!("{}/{}.docx", get_user_docs_path(user_identifier), doc_id)
}

fn source_fingerprint_path(user_identifier: &str, doc_id: &str) -> String {
    format!(
        "{}/{}.docx.source.json",
        get_user_docs_path(user_identifier),
        doc_id
    )
}

/// Stable 64-bit FNV-1a fingerprint of the HTML the stored package represents.
/// Used to tell "the user changed nothing" from "the text changed" without
/// comparing normalised paragraphs, which differ from the package by design.
pub(crate) fn content_fingerprint(content: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in content.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn doc_meta_path(user_identifier: &str, doc_id: &str) -> String {
    format!("{}/{}.meta.json", get_user_docs_path(user_identifier), doc_id)
}

fn error_looks_missing(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("missing")
        || lower.contains("not found")
        || lower.contains("no such")
        || lower.contains("nosuch")
        || lower.contains("404")
}

/// Whether any durable source history exists for this document. The source
/// fingerprint sidecar (or the document metadata origin marker) survives a
/// process restart even when the package object itself is temporarily
/// unreadable, so an empty in-memory cache is never mistaken for a new file.
async fn source_history_exists(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
) -> Result<bool, String> {
    let fingerprint = match store.read(&source_fingerprint_path(user_identifier, doc_id)).await {
        Ok(_) => return Ok(true),
        Err(error) if error_looks_missing(&error) => Ok(false),
        Err(error) => Err(error),
    };
    match store.read(&doc_meta_path(user_identifier, doc_id)).await {
        Ok(bytes) => {
            let metadata: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|error| format!("invalid document metadata: {error}"))?;
            if metadata.get("docx_origin").is_some() {
                return Ok(true);
            }
            fingerprint
        }
        Err(error) if error_looks_missing(&error) => fingerprint,
        Err(error) => Err(error),
    }
}

pub(crate) async fn has_source_history(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
) -> Result<bool, String> {
    let store = DriveDocxSourceStore::from_state(state);
    source_history_exists(&store, user_identifier, doc_id).await
}

enum SourceLookup {
    Found(Vec<u8>),
    None,
    Unavailable(DocxPatchWarning),
}

async fn lookup_original_docx(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
) -> SourceLookup {
    if let Some(bytes) = get_for_owner(user_identifier, doc_id).await {
        return SourceLookup::Found(bytes);
    }
    match store.read(&docx_path(user_identifier, doc_id)).await {
        Ok(bytes) => {
            cache_for_owner(user_identifier, doc_id, bytes.clone()).await;
            SourceLookup::Found(bytes)
        }
        Err(error) if error_looks_missing(&error) => {
            match source_history_exists(store, user_identifier, doc_id).await {
                Ok(false) => SourceLookup::None,
                Ok(true) => SourceLookup::Unavailable(DocxPatchWarning::SourceMissing {
                    detail: "stored package missing".to_string(),
                }),
                Err(error) => {
                    log::warn!("docs: could not verify source history for {doc_id}: {error}");
                    SourceLookup::Unavailable(DocxPatchWarning::SourceReadFailed {
                        detail: "source history could not be verified".to_string(),
                    })
                }
            }
        }
        Err(error) => {
            log::warn!("docs: package read failed for {doc_id}: {error}");
            SourceLookup::Unavailable(DocxPatchWarning::SourceReadFailed {
                detail: "stored package read failed".to_string(),
            })
        }
    }
}

/// The stored package for a document: the process cache first, then the Drive
/// copy written beside the HTML. The Drive copy is what survives a restart.
#[cfg(test)]
async fn original_docx(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
) -> Option<Vec<u8>> {
    match lookup_original_docx(store, user_identifier, doc_id).await {
        SourceLookup::Found(bytes) => Some(bytes),
        SourceLookup::None | SourceLookup::Unavailable(_) => None,
    }
}

/// Whether the current HTML still matches the one the stored package was
/// written from. A match means the save is untouched and the package can be
/// returned byte for byte instead of rewriting its XML.
async fn matches_last_saved_content(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
    content: &str,
) -> bool {
    let current = content_fingerprint(content);
    // #4833 — the process already knows the stored package's fingerprint after
    // a persist/read; comparing that avoids a Drive GET for the tiny sidecar on
    // every block-patch save. A cold process still reads the durable copy.
    if let Some(cached) = cached_content_hash(user_identifier, doc_id) {
        return cached == current;
    }
    let path = source_fingerprint_path(user_identifier, doc_id);
    let Ok(bytes) = store.read(&path).await else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    let Some(stored) = value
        .get("content_hash")
        .and_then(serde_json::Value::as_str)
    else {
        return false;
    };
    cache_content_hash(user_identifier, doc_id, stored);
    stored == current
}

/// #2042 — patch the edited text into the stored package when it exists,
/// otherwise rebuild. The fidelity reports what the bytes are and the patch
/// report says how many paragraphs were preserved vs re-emitted (#3263), so
/// callers can log it and surface it in the export response.
///
/// #3264 — when a stored package exists but cannot be patched this returns a
/// typed [`DocxSourceError`] and no bytes; the package stays byte-for-byte
/// untouched. [`DocxRegenerate::Allow`] is reserved for an explicit "save a
/// rebuilt copy" action and labels the result `degraded`, never `preserved`.
pub async fn docx_bytes_with_fidelity(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    regenerate: DocxRegenerate,
) -> Result<DocxBytes, DocxSourceError> {
    let store = DriveDocxSourceStore::from_state(state);
    bytes_with_fidelity_from(&store, user_identifier, doc_id, title, content, regenerate).await
}

pub(crate) async fn bytes_with_fidelity_from(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    regenerate: DocxRegenerate,
) -> Result<DocxBytes, DocxSourceError> {
    let mut report = DocxPatchReport::default();
    let mut stored_package = false;
    match lookup_original_docx(store, user_identifier, doc_id).await {
        SourceLookup::Found(original_bytes) => {
        stored_package = true;
        // #2044/#4255 — untouched save: the HTML is exactly what the import
        // produced and the package is a readable DOCX, so return it unchanged
        // instead of rewriting its XML. A truncated package is never preserved.
        if matches!(
            crate::doc_format_gate::detect(&original_bytes),
            crate::doc_format_gate::DetectedFormat::Docx
        ) && matches_last_saved_content(store, user_identifier, doc_id, content).await
        {
            return Ok(DocxBytes {
                bytes: original_bytes,
                fidelity: DocxFidelity::Preserved,
                patch: report,
            });
        }
        let paragraphs = html_to_paragraphs(content);
        let refusal = match crate::docx_patch::patch_docx_with_content(
            &original_bytes,
            &paragraphs,
            content,
        ) {
            Ok(outcome) => {
                report = outcome.report;
                if let Some(patched) = outcome.bytes {
                    return Ok(DocxBytes {
                        bytes: patched,
                        fidelity: DocxFidelity::Preserved,
                        patch: report,
                    });
                }
                // #3263 — the package cannot be patched without guessing at
                // paragraph positions. #3264 — that is a refusal, not a
                // licence to rebuild: the package is left untouched.
                log::warn!(
                    "docs: stored package for {doc_id} cannot be patched safely ({}); leaving it untouched",
                    report.warning_codes()
                );
                DocxSourceError::Refused(report.clone())
            }
            Err(error) => {
                log::warn!(
                    "docs: could not read the stored package for {doc_id} ({}): {}",
                    error.code(),
                    error.detail()
                );
                report = DocxPatchReport::refused(DocxPatchWarning::PackageUnreadable {
                    detail: error.code().to_string(),
                });
                // #4255 — a truncated ZIP package may still hold recoverable
                // bytes; never replace it with a rebuild, even on opt-in.
                if original_bytes.starts_with(b"PK\x03\x04") {
                    return Err(DocxSourceError::Refused(report));
                }
                DocxSourceError::Refused(report.clone())
            }
        };
        // #3264 — the ONLY way to reach the rebuild below with a stored
        // package is an explicit caller opt-in; the fidelity then says
        // `degraded` and the report carries the reason.
        if !regenerate.allows() {
            return Err(refusal);
        }
        log::warn!("docs: rebuilding {doc_id} from the text model on the caller's explicit request");
        }
        SourceLookup::Unavailable(warning) => {
            // #4255 — a source history exists but the package could not be
            // read. Never replace it with regenerated text, even on an explicit
            // rebuild request; keep the stored bytes/fingerprint untouched.
            let report = DocxPatchReport::refused(warning);
            log::warn!(
                "docs: source for {doc_id} is unavailable ({}); refusing to regenerate over it",
                report.warning_codes()
            );
            return Err(DocxSourceError::Refused(report));
        }
        SourceLookup::None => {}
    }
    // A new document's default package mirrors the editor body (no title para).
    let title = if stored_package { title } else { "" };
    let bytes = convert_html_to_docx(title, content).map_err(DocxSourceError::Rebuild)?;
    let fidelity = if stored_package { DocxFidelity::Degraded } else { DocxFidelity::Regenerated };
    Ok(DocxBytes { bytes, fidelity, patch: report })
}

/// #2042 — persist the package so the next save (and every save after a
/// restart) can patch it instead of rebuilding. `source_content` is the HTML
/// the package represents; it is fingerprinted so an untouched save can return
/// the package unchanged. Save and import both go through here, which keeps the
/// fingerprint in step with the bytes on disk.
pub async fn persist_original_docx(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    bytes: &[u8],
    source_content: &str,
) -> Result<(), String> {
    let store = DriveDocxSourceStore::from_state(state);
    persist_original_to(&store, user_identifier, doc_id, bytes, source_content).await
}

pub(crate) async fn persist_original_to(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
    bytes: &[u8],
    source_content: &str,
) -> Result<(), String> {
    let content_hash = content_fingerprint(source_content);
    if source_noop::skip_persist(store, user_identifier, doc_id, bytes, &content_hash).await {
        return Ok(());
    }
    let fingerprint = serde_json::json!({
        "content_hash": content_hash,
        "docx_source": true,
    });
    let fingerprint_bytes = fingerprint.to_string().into_bytes();
    let package_key = docx_path(user_identifier, doc_id);
    let fingerprint_key = source_fingerprint_path(user_identifier, doc_id);
    if let Err(error) = store
        .write(&package_key, bytes.to_vec(), DOCX_CONTENT_TYPE)
        .await
    {
        // #4255 — never advance the fingerprint over a package that was not
        // replaced. Only a document with neither package nor marker gets one.
        let marker_missing = store
            .read(&fingerprint_key)
            .await
            .err()
            .is_some_and(|e| error_looks_missing(&e));
        let package_missing = store
            .read(&package_key)
            .await
            .err()
            .is_some_and(|e| error_looks_missing(&e));
        if marker_missing && package_missing {
            let _ = store
                .write(&fingerprint_key, fingerprint_bytes, "application/json")
                .await;
        }
        return Err(format!("Failed to store the original DOCX: {error}"));
    }
    cache_for_owner(user_identifier, doc_id, bytes.to_vec()).await;
    store
        .write(&fingerprint_key, fingerprint_bytes, "application/json")
        .await
        .map_err(|e| format!("Failed to store the DOCX fingerprint: {e}"))?;
    cache_content_hash(user_identifier, doc_id, &content_hash);
    Ok(())
}

/// Records that a document came from an imported DOCX even if the package
/// write failed. Best effort: callers log the error and keep the import.
pub async fn mark_docx_source_history(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    source_content: &str,
) -> Result<(), String> {
    let store = DriveDocxSourceStore::from_state(state);
    let content_hash = content_fingerprint(source_content);
    let fingerprint = serde_json::json!({
        "content_hash": content_hash,
        "docx_source": true,
    });
    store
        .write(
            &source_fingerprint_path(user_identifier, doc_id),
            fingerprint.to_string().into_bytes(),
            "application/json",
        )
        .await
        .map_err(|e| format!("Failed to store the DOCX source marker: {e}"))?;
    cache_content_hash(user_identifier, doc_id, &content_hash);
    Ok(())
}

#[path = "storage_docx_source_noop.rs"]
pub(crate) mod source_noop;
#[cfg(test)] #[path = "storage_docx_test_support.rs"] mod test_support;
#[cfg(test)] #[path = "storage_docx_source_tests.rs"] mod tests;
#[cfg(test)] #[path = "storage_docx_source_table_tests.rs"] mod table_tests;
#[cfg(test)] #[path = "storage_docx_source_table_atomicity_tests.rs"] mod table_atomicity_tests;
#[cfg(test)] #[path = "storage_docx_source_table_verification_tests.rs"] mod table_verification_tests;
#[cfg(test)] #[path = "storage_docx_refusal_tests.rs"] mod refusal_tests;
#[cfg(test)] #[path = "storage_docx_cold_failure_tests.rs"] mod cold_failure_tests;
#[cfg(test)] #[path = "storage_docx_source_noop_tests.rs"] mod source_noop_tests;
#[cfg(test)] #[path = "storage_docx_retry_tests.rs"] mod retry_tests;
