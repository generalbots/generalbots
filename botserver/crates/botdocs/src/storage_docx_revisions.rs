//! Stored-package lifecycle for tracked text revisions (#4830).
//!
//! Reuses the same owner namespace, save lock, optimistic revision check,
//! Drive-binding refusal and package/fingerprint persistence as story saves.
//! A no-op or refused decision returns before writing any object.

use serde_json::Value;

use botooxml::text_revision::RevisionView;

use crate::docx_fidelity::revisions::{
    document_view, RevisionDocumentView, RevisionError,
};
use crate::state::DocState;
use crate::storage_core::get_user_docs_path;
use crate::storage_docx::convert_docx_to_html;
use crate::storage_docx_source::{
    persist_original_to, DocxSourceStore, DriveDocxSourceStore,
};
use crate::storage_docx_story::{
    build_metadata, doc_path, meta_path, package_path, read_meta,
};
use crate::storage_save_version::{
    stored_revision, stored_title, stored_updated_at, version_allows, DocsVersionConflict,
};

const HTML_CONTENT_TYPE: &str = "text/html";
const JSON_CONTENT_TYPE: &str = "application/json";
const DOCUMENT_PART: &str = "word/document.xml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RevisionSaveError {
    DocumentNotFound,
    MissingPackage,
    VersionConflict(Box<DocsVersionConflict>),
    DriveBound { bucket: String, key: String },
    Revision(RevisionError),
    UnreadablePackage,
    EditorZones,
    Conversion(String),
    Store(String),
}

impl RevisionSaveError {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::DocumentNotFound => "docx_revision_document_not_found",
            Self::MissingPackage => "docx_revision_package_missing",
            Self::VersionConflict(_) => "doc_save_version_conflict",
            Self::DriveBound { .. } => "docx_revision_drive_bound",
            Self::Revision(error) => error.code(),
            Self::UnreadablePackage => "docx_revision_package_unreadable",
            Self::EditorZones => "docx_revision_editor_zones",
            Self::Conversion(_) => "docx_revision_conversion_failed",
            Self::Store(_) => "docx_revision_storage_failed",
        }
    }
}

impl From<RevisionError> for RevisionSaveError {
    fn from(error: RevisionError) -> Self {
        Self::Revision(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RevisionSaveReceipt {
    pub version: u64,
    pub previous_version: u64,
    pub changed: bool,
    pub previous_content: String,
    pub content: String,
    pub title: String,
}

fn looks_missing(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("missing")
        || lower.contains("not found")
        || lower.contains("no such")
        || lower.contains("nosuch")
        || lower.contains("404")
}

fn read_meta_path(namespace: &str, doc_id: &str) -> String {
    meta_path(namespace, doc_id)
}

fn docs_base(namespace: &str) -> String {
    get_user_docs_path(namespace)
}

async fn read_package(
    store: &dyn DocxSourceStore,
    namespace: &str,
    doc_id: &str,
) -> Result<Vec<u8>, RevisionSaveError> {
    let package_key = package_path(namespace, doc_id);
    match store.read(&package_key).await {
        Ok(bytes) => Ok(bytes),
        Err(error) if looks_missing(&error) => Err(RevisionSaveError::MissingPackage),
        Err(error) => Err(RevisionSaveError::Store(format!(
            "read source package: {error}"
        ))),
    }
}

pub(crate) async fn load_revision_view_with_store(
    store: &dyn DocxSourceStore,
    namespace: &str,
    doc_id: &str,
    view: RevisionView,
) -> Result<RevisionDocumentView, RevisionSaveError> {
    let package = read_package(store, namespace, doc_id).await?;
    let xml = crate::ooxml::main_document_xml(&package)
        .map_err(|_| RevisionSaveError::UnreadablePackage)?;
    Ok(document_view(&xml, DOCUMENT_PART, view)?)
}

/// Applies an XML-producing operation under the document save lock.
pub(crate) async fn apply_revision_document<F>(
    state: &DocState,
    namespace: &str,
    doc_id: &str,
    expected_version: Option<u64>,
    operation: F,
) -> Result<RevisionSaveReceipt, RevisionSaveError>
where
    F: FnOnce(&str) -> Result<Option<String>, RevisionError>,
{
    let store = DriveDocxSourceStore::from_state(state);
    let _guard = state.lock_document_save(&doc_path(namespace, doc_id)).await;
    apply_revision_with_store(&store, namespace, doc_id, expected_version, operation).await
}

pub(crate) async fn apply_revision_with_store<F>(
    store: &dyn DocxSourceStore,
    namespace: &str,
    doc_id: &str,
    expected_version: Option<u64>,
    operation: F,
) -> Result<RevisionSaveReceipt, RevisionSaveError>
where
    F: FnOnce(&str) -> Result<Option<String>, RevisionError>,
{
    let body_key = doc_path(namespace, doc_id);
    let body_bytes = match store.read(&body_key).await {
        Ok(bytes) => bytes,
        Err(error) if looks_missing(&error) => return Err(RevisionSaveError::DocumentNotFound),
        Err(error) => {
            return Err(RevisionSaveError::Store(format!(
                "read document body: {error}"
            )))
        }
    };
    let previous_content = String::from_utf8(body_bytes)
        .map_err(|error| RevisionSaveError::Store(format!("document body utf8: {error}")))?;
    let meta = read_meta(store, &read_meta_path(namespace, doc_id)).await;
    let previous_version = stored_revision(&meta, true);
    if !version_allows(expected_version, previous_version) {
        return Err(RevisionSaveError::VersionConflict(Box::new(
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
                    return Err(RevisionSaveError::DriveBound {
                        bucket: binding.bucket,
                        key: binding.key,
                    });
                }
            }
        }
        Err(error) if looks_missing(&error) => {}
        Err(error) => {
            return Err(RevisionSaveError::Store(format!(
                "read source binding: {error}"
            )))
        }
    }
    let original = read_package(store, namespace, doc_id).await?;
    let document_xml = crate::ooxml::main_document_xml(&original)
        .map_err(|_| RevisionSaveError::UnreadablePackage)?;
    let staged = operation(&document_xml)?.filter(|candidate| *candidate != document_xml);
    let Some(staged) = staged else {
        return Ok(RevisionSaveReceipt {
            version: previous_version,
            previous_version,
            changed: false,
            content: previous_content.clone(),
            previous_content,
            title,
        });
    };
    let (_, header_zone, footer_zone) =
        crate::storage_docx_hf::extract_header_footer_zones(&previous_content);
    if header_zone.is_some() || footer_zone.is_some() {
        return Err(RevisionSaveError::EditorZones);
    }
    let patched = crate::package_zip::rewrite_package(&original, &[DOCUMENT_PART], |name, _| {
        if name == DOCUMENT_PART {
            Ok(Some(staged.as_bytes().to_vec()))
        } else {
            Ok(None)
        }
    })
    .map_err(RevisionSaveError::Store)?;
    let content = convert_docx_to_html(&patched).map_err(RevisionSaveError::Conversion)?;
    let version = previous_version.saturating_add(1);
    let metadata = build_metadata(&meta, doc_id, &title, &content, version);
    let metadata_bytes = serde_json::to_vec(&metadata)
        .map_err(|error| RevisionSaveError::Store(format!("serialize metadata: {error}")))?;
    store
        .write(&body_key, content.as_bytes().to_vec(), HTML_CONTENT_TYPE)
        .await
        .map_err(|error| RevisionSaveError::Store(format!("write document body: {error}")))?;
    store
        .write(
            &read_meta_path(namespace, doc_id),
            metadata_bytes,
            JSON_CONTENT_TYPE,
        )
        .await
        .map_err(|error| RevisionSaveError::Store(format!("write metadata: {error}")))?;
    persist_original_to(store, namespace, doc_id, &patched, &content)
        .await
        .map_err(RevisionSaveError::Store)?;
    Ok(RevisionSaveReceipt {
        version,
        previous_version,
        changed: true,
        previous_content,
        content,
        title,
    })
}

#[cfg(test)]
#[path = "storage_docx_revisions_tests.rs"]
mod tests;
