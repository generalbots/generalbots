//! #4792/Q01 — tenant-scoped in-memory cache keys for Office source packages.
//!
//! The shared document cache is keyed by a string. The DOCX source path used
//! the bare `doc_id`, so two tenants using the same id could read each other's
//! cached package. Owner-scoped keys keep each tenant's cache entry separate;
//! `remove_from_cache` clears both the legacy key and every owner-scoped key
//! for that document id so existing restart/cold-read tests keep working.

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
