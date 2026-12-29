//! #4792/Q01 — tenant-scoped in-memory cache keys for Office source packages.
//!
//! The shared document cache is keyed by a string. The DOCX source path used
//! the bare `doc_id`, so two tenants using the same id could read each other's
//! cached package. Owner-scoped keys keep each tenant's cache entry separate;
//! `remove_from_cache` clears both the legacy key and every owner-scoped key
//! for that document id so existing restart/cold-read tests keep working.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::storage_core::{cache_document_bytes, get_cached_document_bytes, sanitize_owner};

pub(crate) fn scoped_key(owner: &str, doc_id: &str) -> String {
    format!("{}::{doc_id}", sanitize_owner(owner))
}

pub(crate) async fn cache_for_owner(owner: &str, doc_id: &str, bytes: Vec<u8>) {
    cache_document_bytes(&scoped_key(owner, doc_id), bytes).await;
}

pub(crate) async fn get_for_owner(owner: &str, doc_id: &str) -> Option<Vec<u8>> {
    get_cached_document_bytes(&scoped_key(owner, doc_id)).await
}

/// #4833 — in-process copy of the last DOCX fingerprint that this process read
/// or wrote for an owner-scoped document. Without it every block-patch save
/// made a Drive GET for the small fingerprint sidecar only to discover that
/// the content changed; the durable sidecar still survives a restart.
fn content_hashes() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn cache_content_hash(owner: &str, doc_id: &str, hash: &str) {
    let Ok(mut cache) = content_hashes().lock() else {
        return;
    };
    if cache.len() >= 4096 && !cache.contains_key(&scoped_key(owner, doc_id)) {
        cache.clear();
    }
    cache.insert(scoped_key(owner, doc_id), hash.to_string());
}

pub(crate) fn cached_content_hash(owner: &str, doc_id: &str) -> Option<String> {
    content_hashes()
        .lock()
        .ok()
        .and_then(|cache| cache.get(&scoped_key(owner, doc_id)).cloned())
}

/// Clears package/hash cache entries for every owner of the same document id,
/// mirroring the legacy `remove_from_cache` restart simulation.
pub(crate) fn forget_document(doc_id: &str) {
    if let Ok(mut cache) = content_hashes().lock() {
        let suffix = format!("::{doc_id}");
        cache.retain(|key, _| !key.ends_with(&suffix));
    }
}
