//! Read-only story-map service for stored DOCX packages (#4681 / #4792).
//!
//! Builds the unified [`StoryMap`] over the stored source package without
//! mutating any object. The response exposes document, header, footer,
//! footnote and endnote handles plus protected boundaries for UI/agent parity.
//! Refusals mirror the story-patch route codes: missing package, corrupt
//! package, Drive-bound source, document not found and storage failures.

use serde_json::Value;

use crate::docx_fidelity::{build_story_map, story_kind_for_part, StoryKind, StoryMap};
use crate::state::DocState;
use crate::storage_core::get_user_docs_path;
use crate::storage_docx_source::{DocxSourceStore, DriveDocxSourceStore};
use crate::storage_docx_story::{doc_path, meta_path, package_path};
use crate::storage_save_version::stored_revision;

/// Why the read-only story map could not be produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DocxStoryMapError {
    DocumentNotFound,
    MissingPackage,
    DriveBound { bucket: String, key: String },
    CorruptPackage(String),
    Store(String),
}

impl DocxStoryMapError {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::DocumentNotFound => "docx_story_document_not_found",
            Self::MissingPackage => "docx_story_package_missing",
            Self::DriveBound { .. } => "docx_story_drive_bound",
            Self::CorruptPackage(_) => "docx_story_package_unreadable",
            Self::Store(_) => "docx_story_storage_failed",
        }
    }
}

/// One built story map plus the ordered story parts and document revision.
pub(crate) struct StoryMapRead {
    pub version: u64,
    pub parts: Vec<(String, StoryKind)>,
    pub map: StoryMap,
}

fn looks_missing(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("missing")
        || lower.contains("not found")
        || lower.contains("no such")
        || lower.contains("nosuch")
        || lower.contains("404")
}

async fn read_version(store: &dyn DocxSourceStore, namespace: &str, doc_id: &str) -> u64 {
    let meta = match store.read(&meta_path(namespace, doc_id)).await {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
        Err(_) => Value::Null,
    };
    stored_revision(&meta, true)
}

fn read_story_parts(package: &[u8]) -> Result<Vec<(String, StoryKind, String)>, DocxStoryMapError> {
    let names = botcore::office_zip::part_names(package)
        .map_err(|error| DocxStoryMapError::CorruptPackage(error))?;
    if !names.iter().any(|name| name == "word/document.xml") {
        return Err(DocxStoryMapError::CorruptPackage(
            "word/document.xml missing from package".to_string(),
        ));
    }
    let mut parts = Vec::new();
    for name in names {
        let Some(kind) = story_kind_for_part(&name) else {
            continue;
        };
        let bytes = botcore::office_zip::read_part_bytes(package, &name)
            .map_err(DocxStoryMapError::CorruptPackage)?
            .ok_or_else(|| {
                DocxStoryMapError::CorruptPackage(format!(
                    "story part {name} disappeared while reading"
                ))
            })?;
        let xml = String::from_utf8(bytes).map_err(|error| {
            DocxStoryMapError::CorruptPackage(format!("story part {name} utf8: {error}"))
        })?;
        parts.push((name, kind, xml));
    }
    Ok(parts)
}

/// Reads and builds the story map under the resolved owner namespace.
///
/// Read-only: only `read` calls are issued against the source store. The same
/// per-document lock as saves keeps the package/version snapshot consistent.
pub(crate) async fn read_story_map(
    state: &DocState,
    namespace: &str,
    doc_id: &str,
) -> Result<StoryMapRead, DocxStoryMapError> {
    let _save_guard = state.lock_document_save(&doc_path(namespace, doc_id)).await;
    if let Some(store) = state.story_store_override.as_deref() {
        return read_story_map_in_store(store, namespace, doc_id).await;
    }
    let store = DriveDocxSourceStore::from_state(state);
    read_story_map_in_store(&store, namespace, doc_id).await
}

/// Store-injected core of [`read_story_map`], exercised without a live bucket.
pub(crate) async fn read_story_map_in_store(
    store: &dyn DocxSourceStore,
    namespace: &str,
    doc_id: &str,
) -> Result<StoryMapRead, DocxStoryMapError> {
    let body_key = doc_path(namespace, doc_id);
    match store.read(&body_key).await {
        Ok(_) => {}
        Err(error) if looks_missing(&error) => return Err(DocxStoryMapError::DocumentNotFound),
        Err(error) => {
            return Err(DocxStoryMapError::Store(format!(
                "read document body: {error}"
            )))
        }
    }
    let binding_key = format!(
        "{}/{doc_id}.source.json",
        get_user_docs_path(namespace)
    );
    match store.read(&binding_key).await {
        Ok(bytes) => {
            if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(binding) =
                    crate::storage_save_back::SourceBinding::from_json(&value)
                {
                    return Err(DocxStoryMapError::DriveBound {
                        bucket: binding.bucket,
                        key: binding.key,
                    });
                }
            }
        }
        Err(error) if looks_missing(&error) => {}
        Err(error) => {
            return Err(DocxStoryMapError::Store(format!(
                "read source binding: {error}"
            )))
        }
    }
    let original = match store.read(&package_path(namespace, doc_id)).await {
        Ok(bytes) => bytes,
        Err(error) if looks_missing(&error) => return Err(DocxStoryMapError::MissingPackage),
        Err(error) => {
            return Err(DocxStoryMapError::Store(format!(
                "read source package: {error}"
            )))
        }
    };
    let version = read_version(store, namespace, doc_id).await;
    let parts = read_story_parts(&original)?;
    let refs: Vec<(&str, &str)> = parts
        .iter()
        .map(|(name, _, xml)| (name.as_str(), xml.as_str()))
        .collect();
    let map = build_story_map(&refs)
        .map_err(|error| DocxStoryMapError::CorruptPackage(error.to_string()))?;
    Ok(StoryMapRead {
        version,
        parts: parts
            .into_iter()
            .map(|(name, kind, _)| (name, kind))
            .collect(),
        map,
    })
}
