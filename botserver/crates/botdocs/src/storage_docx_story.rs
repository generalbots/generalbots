//! Story-scoped DOCX save service (#4681 / #4792).
//!
//! Wraps [`crate::docx_patch::patch_story_paragraph`] in the Docs storage
//! lifecycle: the caller's resolved owner namespace, the per-document save
//! lock, optimistic revision checks, the stored source package and its
//! fingerprint. Only the explicitly targeted story part is rewritten; every
//! other package entry stays byte-for-byte untouched (enforced by
//! `story_patch` itself, not merely assumed here).
//!
//! The body story is also reflected into the stored editor HTML. Header,
//! footer, footnote and endnote edits leave the editor HTML untouched because
//! that model is the body text; their package is still updated in place and
//! the next untouched save returns those exact bytes.

use chrono::Utc;
use serde_json::Value;

use crate::docx_fidelity::StoryMapError;
use crate::docx_patch::{patch_story_paragraph, DocxPatchReport, StoryPatchError};
use crate::state::DocState;
use crate::storage_core::{count_words, get_user_docs_path};
use crate::storage_docx::convert_docx_to_html;
use crate::storage_docx_source::{
    persist_original_to, DocxSourceStore, DriveDocxSourceStore,
};
use crate::storage_drive::DOC_META_EXTRAS;
use crate::storage_save_version::{
    stored_revision, stored_title, stored_updated_at, version_allows, DocsVersionConflict,
};

const HTML_CONTENT_TYPE: &str = "text/html";
const JSON_CONTENT_TYPE: &str = "application/json";

/// Why a story-scoped package save did not write anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DocxStorySaveError {
    /// The Docs HTML body does not exist in the resolved owner namespace.
    DocumentNotFound,
    /// The document exists but has no stored source DOCX package.
    MissingPackage,
    /// The caller's base revision is stale; nothing was written.
    VersionConflict(Box<DocsVersionConflict>),
    /// The document is bound to an external Drive file; writing only the Docs
    /// sibling package would silently leave that file stale.
    DriveBound { bucket: String, key: String },
    /// The unified story map or patch engine refused the explicit target.
    Target(StoryPatchError),
    /// The paragraph patch itself was refused with typed warnings.
    Refused(DocxPatchReport),
    /// The patched package could not be rendered back into the editor model.
    Conversion(String),
    /// A source-store read or write failed. Diagnostic text stays server-side.
    Store(String),
}

impl DocxStorySaveError {
    /// Stable machine code for logs/tests; the handler builds the HTTP payload.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::DocumentNotFound => "docx_story_document_not_found",
            Self::MissingPackage => "docx_story_package_missing",
            Self::VersionConflict(_) => "doc_save_version_conflict",
            Self::DriveBound { .. } => "docx_story_drive_bound",
            Self::Target(StoryPatchError::Story(StoryMapError::UnresolvableStory(_))) => {
                "docx_story_target_not_found"
            }
            Self::Target(StoryPatchError::Story(StoryMapError::AmbiguousParagraphId(_))) => {
                "docx_story_target_ambiguous"
            }
            Self::Target(StoryPatchError::UnsupportedTarget(_)) => {
                "docx_story_target_unsupported"
            }
            Self::Target(StoryPatchError::Package(_)) => "docx_story_package_unreadable",
            Self::Target(StoryPatchError::PackageIntegrity(_)) => {
                "docx_story_package_integrity"
            }
            Self::Refused(_) => "docx_story_patch_refused",
            Self::Conversion(_) => "docx_story_conversion_failed",
            Self::Store(_) => "docx_story_storage_failed",
        }
    }
}

/// What one story-scoped save wrote, plus the body/title for post-save hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocxStorySaveReceipt {
    pub version: u64,
    pub previous_version: u64,
    pub changed: bool,
    pub report: DocxPatchReport,
    pub previous_content: String,
    pub content: String,
    pub title: String,
}

fn docs_base(namespace: &str) -> String {
    get_user_docs_path(namespace)
}

pub(crate) fn doc_path(namespace: &str, doc_id: &str) -> String {
    format!("{}/{doc_id}.html", docs_base(namespace))
}

pub(crate) fn meta_path(namespace: &str, doc_id: &str) -> String {
    format!("{}/{doc_id}.meta.json", docs_base(namespace))
}

pub(crate) fn package_path(namespace: &str, doc_id: &str) -> String {
    format!("{}/{doc_id}.docx", docs_base(namespace))
}

#[cfg(test)]
pub(crate) fn fingerprint_path(namespace: &str, doc_id: &str) -> String {
    format!("{}/{doc_id}.docx.source.json", docs_base(namespace))
}

fn looks_missing(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("missing")
        || lower.contains("not found")
        || lower.contains("no such")
        || lower.contains("nosuch")
        || lower.contains("404")
}

pub(crate) async fn read_meta(store: &dyn DocxSourceStore, path: &str) -> Value {
    match store.read(path).await {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

pub(crate) fn build_metadata(
    meta: &Value,
    doc_id: &str,
    title: &str,
    content: &str,
    version: u64,
) -> Value {
    let created_at = meta
        .get("created_at")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().to_rfc3339());
    let mut metadata = serde_json::json!({
        "id": doc_id,
        "title": title,
        "created_at": created_at,
        "updated_at": Utc::now().to_rfc3339(),
        "word_count": count_words(content),
        "version": version,
    });
    for key in DOC_META_EXTRAS {
        if let Some(value) = meta.get(key) {
            metadata[key] = value.clone();
        }
    }
    metadata
}

/// Patches one paragraph inside the stored DOCX package of `doc_id`.
///
/// Runs under the same per-document save lock as the normal Docs save. The
/// package, fingerprint, body HTML and metadata version are advanced together;
/// a refusal returns before any write, leaving every object untouched.
pub(crate) async fn patch_story_document(
    state: &DocState,
    namespace: &str,
    doc_id: &str,
    part: &str,
    para_id: &str,
    text: &str,
    expected_version: Option<u64>,
) -> Result<DocxStorySaveReceipt, DocxStorySaveError> {
    let store = DriveDocxSourceStore::from_state(state);
    patch_story_with_store(
        state,
        &store,
        namespace,
        doc_id,
        part,
        para_id,
        text,
        expected_version,
    )
    .await
}

/// Same operation with an injected source store, so the handler route can be
/// exercised end-to-end in tests without a live database or Drive bucket.
pub(crate) async fn patch_story_with_store(
    state: &DocState,
    store: &dyn DocxSourceStore,
    namespace: &str,
    doc_id: &str,
    part: &str,
    para_id: &str,
    text: &str,
    expected_version: Option<u64>,
) -> Result<DocxStorySaveReceipt, DocxStorySaveError> {
    let _save_guard = state.lock_document_save(&doc_path(namespace, doc_id)).await;
    patch_story_in_store(
        store,
        namespace,
        doc_id,
        part,
        para_id,
        text,
        expected_version,
    )
    .await
}

/// Store-injected core of [`patch_story_document`], exercised directly by the
/// service tests without a live database or Drive bucket.
pub(crate) async fn patch_story_in_store(
    store: &dyn DocxSourceStore,
    namespace: &str,
    doc_id: &str,
    part: &str,
    para_id: &str,
    text: &str,
    expected_version: Option<u64>,
) -> Result<DocxStorySaveReceipt, DocxStorySaveError> {
    let body_key = doc_path(namespace, doc_id);
    let body_bytes = match store.read(&body_key).await {
        Ok(bytes) => bytes,
        Err(error) if looks_missing(&error) => return Err(DocxStorySaveError::DocumentNotFound),
        Err(error) => {
            return Err(DocxStorySaveError::Store(format!(
                "read document body: {error}"
            )))
        }
    };
    let previous_content = String::from_utf8(body_bytes)
        .map_err(|error| DocxStorySaveError::Store(format!("document body utf8: {error}")))?;
    let meta = read_meta(store, &meta_path(namespace, doc_id)).await;
    let previous_version = stored_revision(&meta, true);
    if !version_allows(expected_version, previous_version) {
        return Err(DocxStorySaveError::VersionConflict(Box::new(
            DocsVersionConflict {
                doc_id: doc_id.to_string(),
                expected_version: expected_version.unwrap_or(previous_version),
                current_version: previous_version,
                current_title: stored_title(&meta),
                current_content: Some(previous_content),
                current_updated_at: stored_updated_at(&meta),
            },
        )));
    }
    let title = stored_title(&meta).unwrap_or_else(|| "Untitled Document".to_string());
    let binding_key = format!("{}/{doc_id}.source.json", docs_base(namespace));
    match store.read(&binding_key).await {
        Ok(bytes) => {
            if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(binding) = crate::storage_save_back::SourceBinding::from_json(&value) {
                    return Err(DocxStorySaveError::DriveBound {
                        bucket: binding.bucket,
                        key: binding.key,
                    });
                }
            }
        }
        Err(error) if looks_missing(&error) => {}
        Err(error) => {
            return Err(DocxStorySaveError::Store(format!(
                "read source binding: {error}"
            )))
        }
    }
    let package_key = package_path(namespace, doc_id);
    let original = match store.read(&package_key).await {
        Ok(bytes) => bytes,
        Err(error) if looks_missing(&error) => return Err(DocxStorySaveError::MissingPackage),
        Err(error) => {
            return Err(DocxStorySaveError::Store(format!(
                "read source package: {error}"
            )))
        }
    };
    let outcome = patch_story_paragraph(&original, part, para_id, text)
        .map_err(DocxStorySaveError::Target)?;
    let Some(patched) = outcome.bytes else {
        return Err(DocxStorySaveError::Refused(outcome.report));
    };
    if patched == original {
        return Ok(DocxStorySaveReceipt {
            version: previous_version,
            previous_version,
            changed: false,
            report: outcome.report,
            content: previous_content.clone(),
            previous_content,
            title,
        });
    }
    let content = if part.trim_start_matches('/') == crate::docx_patch::DOCUMENT_PART {
        // A body story edit re-renders the editor model from the package. If
        // the stored editor model carries global header/footer zones, that
        // re-render would drop them; refuse instead of losing the zones.
        let (_, header_zone, footer_zone) =
            crate::storage_docx_hf::extract_header_footer_zones(&previous_content);
        if header_zone.is_some() || footer_zone.is_some() {
            return Err(DocxStorySaveError::Refused(DocxPatchReport::refused(
                crate::docx_patch::DocxPatchWarning::PreservationConflict {
                    detail: "body story patch cannot replace editor header/footer zones"
                        .to_string(),
                },
            )));
        }
        convert_docx_to_html(&patched).map_err(DocxStorySaveError::Conversion)?
    } else {
        previous_content.clone()
    };
    let version = previous_version.saturating_add(1);
    let metadata = build_metadata(&meta, doc_id, &title, &content, version);
    let metadata_bytes = serde_json::to_vec(&metadata)
        .map_err(|error| DocxStorySaveError::Store(format!("serialize metadata: {error}")))?;

    store
        .write(&body_key, content.as_bytes().to_vec(), HTML_CONTENT_TYPE)
        .await
        .map_err(|error| DocxStorySaveError::Store(format!("write document body: {error}")))?;
    store
        .write(&meta_path(namespace, doc_id), metadata_bytes, JSON_CONTENT_TYPE)
        .await
        .map_err(|error| DocxStorySaveError::Store(format!("write metadata: {error}")))?;
    persist_original_to(store, namespace, doc_id, &patched, &content)
        .await
        .map_err(DocxStorySaveError::Store)?;

    Ok(DocxStorySaveReceipt {
        version,
        previous_version,
        changed: true,
        report: outcome.report,
        previous_content,
        content,
        title,
    })
}

#[cfg(test)]
#[path = "storage_docx_story_test_support.rs"]
pub(crate) mod test_support;
#[cfg(test)]
#[path = "storage_docx_story_tests.rs"]
mod tests;
