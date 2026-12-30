//! Read-only checks for the #4792 no-op save path.
//!
//! A save whose HTML and package already represent the same content must not
//! rewrite the package/fingerprint or revoke links. These helpers only read;
//! callers skip the write when they say the stored state is current.

use super::*;
use crate::state::DocState;
use crate::storage_cache_scope::{cache_content_hash, cache_for_owner};

/// State-level wrapper used by the Docs save no-op check.
pub(crate) async fn package_matches_content_for_state(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    content: &str,
) -> bool {
    let store = DriveDocxSourceStore::from_state(state);
    package_matches_content(&store, user_identifier, doc_id, content).await
}

/// True when the stored package and its fingerprint already hold exactly these
/// bytes and this content hash; updates the process cache as a read would.
pub(super) async fn skip_persist(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
    bytes: &[u8],
    content_hash: &str,
) -> bool {
    if !already_persisted(store, user_identifier, doc_id, bytes, content_hash).await {
        return false;
    }
    cache_for_owner(user_identifier, doc_id, bytes.to_vec()).await;
    cache_content_hash(user_identifier, doc_id, content_hash);
    true
}

/// True when the stored package and its fingerprint already hold exactly these
/// bytes and this content hash.
async fn already_persisted(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
    bytes: &[u8],
    content_hash: &str,
) -> bool {
    let Ok(package) = store.read(&docx_path(user_identifier, doc_id)).await else {
        return false;
    };
    if package != bytes {
        return false;
    }
    let Ok(fingerprint) = store
        .read(&source_fingerprint_path(user_identifier, doc_id))
        .await
    else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&fingerprint) else {
        return false;
    };
    value.get("content_hash").and_then(serde_json::Value::as_str) == Some(content_hash)
}

/// True when the durable package is a valid DOCX and its fingerprint matches
/// the HTML content the save is about to write. A missing/unreadable package
/// or a stale fingerprint is not a no-op: the normal refresh path runs.
pub(super) async fn package_matches_content(
    store: &dyn DocxSourceStore,
    user_identifier: &str,
    doc_id: &str,
    content: &str,
) -> bool {
    let content_hash = content_fingerprint(content);
    let Ok(package) = store.read(&docx_path(user_identifier, doc_id)).await else {
        return false;
    };
    if !matches!(
        crate::doc_format_gate::detect(&package),
        crate::doc_format_gate::DetectedFormat::Docx
    ) {
        return false;
    }
    let Ok(fingerprint) = store
        .read(&source_fingerprint_path(user_identifier, doc_id))
        .await
    else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&fingerprint) else {
        return false;
    };
    value.get("content_hash").and_then(serde_json::Value::as_str) == Some(content_hash.as_str())
}
