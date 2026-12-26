//! #4255 — the full cold-source fault matrix on the DOCX source store:
//! timeout, denied read, missing package with history, truncated package, stale
//! fingerprint, import persistence failure, interrupted package/fingerprint
//! writes, retry-exactly-once with table retention, workday header/footer/table
//! retention and the new-document positive control. Every refusal leaves the
//! stored package and fingerprint untouched and writes nothing.

use super::test_support::*;
use super::*;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Default)]
pub(super) struct FaultStore {
    objects: Mutex<HashMap<String, StoredObject>>,
    writes: Mutex<Vec<String>>,
    read_faults: Mutex<HashMap<String, String>>,
    write_faults: Mutex<HashMap<String, String>>,
}

impl FaultStore {
    fn seed(&self, key: &str, bytes: &[u8]) {
        if let Ok(mut objects) = self.objects.lock() {
            objects.insert(
                key.to_string(),
                StoredObject {
                    bytes: bytes.to_vec(),
                    content_type: "application/octet-stream".to_string(),
                },
            );
        }
    }

    pub(super) fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.objects
            .lock()
            .ok()
            .and_then(|objects| objects.get(key).map(|object| object.bytes.clone()))
    }

    fn remove(&self, key: &str) {
        if let Ok(mut objects) = self.objects.lock() {
            objects.remove(key);
        }
    }

    pub(super) fn writes(&self) -> Vec<String> {
        self.writes
            .lock()
            .map(|writes| writes.clone())
            .unwrap_or_default()
    }

    pub(super) fn clear_writes(&self) {
        if let Ok(mut writes) = self.writes.lock() {
            writes.clear();
        }
    }

    pub(super) fn fail_read(&self, key: &str, error: &str) {
        if let Ok(mut faults) = self.read_faults.lock() {
            faults.insert(key.to_string(), error.to_string());
        }
    }

    pub(super) fn clear_read(&self, key: &str) {
        if let Ok(mut faults) = self.read_faults.lock() {
            faults.remove(key);
        }
    }

    fn fail_write(&self, key: &str, error: &str) {
        if let Ok(mut faults) = self.write_faults.lock() {
            faults.insert(key.to_string(), error.to_string());
        }
    }

    fn clear_write(&self, key: &str) {
        if let Ok(mut faults) = self.write_faults.lock() {
            faults.remove(key);
        }
    }
}

impl DocxSourceStore for FaultStore {
    fn read(&self, key: &str) -> BoxFutureVecU8 {
        let fault = self
            .read_faults
            .lock()
            .ok()
            .and_then(|faults| faults.get(key).cloned());
        if let Some(error) = fault {
            return Box::pin(async move { Err(error) });
        }
        let found = self.bytes(key);
        let missing = format!("missing object: {key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn write(&self, key: &str, bytes: Vec<u8>, content_type: &str) -> BoxFutureUnit {
        if let Ok(mut writes) = self.writes.lock() {
            writes.push(key.to_string());
        }
        let fault = self
            .write_faults
            .lock()
            .ok()
            .and_then(|faults| faults.get(key).cloned());
        if let Some(error) = fault {
            return Box::pin(async move { Err(error) });
        }
        let object = StoredObject {
            bytes,
            content_type: content_type.to_string(),
        };
        match self.objects.lock() {
            Ok(mut objects) => {
                objects.insert(key.to_string(), object);
                Box::pin(async { Ok(()) })
            }
            Err(error) => {
                let message = format!("fault store unavailable: {error}");
                Box::pin(async move { Err(message) })
            }
        }
    }
}

pub(super) async fn persist_and_cool(
    store: &FaultStore,
    user_identifier: &str,
    doc_id: &str,
    original: &[u8],
    html: &str,
) {
    persist_original_to(store, user_identifier, doc_id, original, html)
        .await
        .expect("persist the original package");
    crate::storage_core::remove_from_cache(doc_id).await;
}

pub(super) fn table_count(xml: &str) -> usize {
    xml.matches("<w:tbl>").count() + xml.matches("<w:tbl ").count()
}

pub(super) fn cell_count(xml: &str) -> usize {
    xml.matches("<w:tc>").count() + xml.matches("<w:tc ").count()
}

pub(super) fn assert_refused(
    result: Result<DocxBytes, DocxSourceError>,
    expected_code: &str,
) {
    match result {
        Err(DocxSourceError::Refused(report)) => {
            assert_eq!(report.warning_codes(), expected_code);
        }
        Err(other) => panic!("unexpected refusal: {other}"),
        Ok(_) => panic!("expected a refusal with {expected_code}"),
    }
}

#[tokio::test]
async fn a_transient_timeout_on_a_cold_source_read_is_refused_with_zero_writes() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("cold-timeout");
    let original = sample_docx("Old");
    persist_and_cool(&store, "alice", &doc_id, &original, "<p>Old</p>").await;
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.clear_writes();
    store.fail_read(&package, "connection timed out");

    let result = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Allow,
    )
    .await;
    assert_refused(result, "docx_source_read_failed");
    assert!(store.writes().is_empty(), "a transient timeout must write nothing");
    assert_eq!(store.bytes(&package), Some(original));
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before));
}

#[tokio::test]
async fn a_denied_cold_source_read_is_refused_with_zero_writes() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("cold-denied");
    let original = sample_docx("Old");
    persist_and_cool(&store, "alice", &doc_id, &original, "<p>Old</p>").await;
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.clear_writes();
    store.fail_read(&package, "access denied (403)");

    let result = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Refuse,
    )
    .await;
    assert_refused(result, "docx_source_read_failed");
    assert!(store.writes().is_empty(), "a denied read must write nothing");
    assert_eq!(store.bytes(&package), Some(original));
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before));
}

#[tokio::test]
async fn a_missing_package_with_source_history_is_refused_with_zero_writes() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("missing-history");
    let original = sample_docx("Old");
    persist_and_cool(&store, "alice", &doc_id, &original, "<p>Old</p>").await;
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.remove(&package);
    store.clear_writes();

    let result = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Allow,
    )
    .await;
    assert_refused(result, "docx_source_missing");
    assert!(store.writes().is_empty(), "a missing source must write nothing");
    assert_eq!(store.bytes(&package), None);
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before));
}

#[tokio::test]
async fn a_metadata_origin_marker_without_a_package_is_refused_with_zero_writes() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("missing-marker");
    let meta = doc_meta_path("alice", &doc_id);
    store.seed(&meta, br#"{"id":"imported","docx_origin":"imported"}"#);
    crate::storage_core::remove_from_cache(&doc_id).await;
    store.clear_writes();

    let result = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Allow,
    )
    .await;
    assert_refused(result, "docx_source_missing");
    assert!(store.writes().is_empty());
    assert_eq!(store.bytes(&docx_path("alice", &doc_id)), None);
}

#[tokio::test]
async fn a_truncated_package_is_refused_with_zero_writes_and_kept() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("truncated");
    let original = sample_docx("Old");
    persist_and_cool(&store, "alice", &doc_id, &original, "<p>Old</p>").await;
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    let truncated = original[..12.min(original.len())].to_vec();
    store.seed(&package, &truncated);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.clear_writes();

    let result = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Allow,
    )
    .await;
    assert_refused(result, "package_unreadable");
    assert!(store.writes().is_empty());
    assert_eq!(store.bytes(&package), Some(truncated));
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before));
}

#[tokio::test]
async fn a_stale_fingerprint_still_patches_the_package_and_writes_nothing() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("stale-fingerprint");
    let original = sample_docx("Old");
    persist_and_cool(&store, "alice", &doc_id, &original, "<p>Old</p>").await;
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    let stale = br#"{"content_hash":"0000000000000000","docx_source":true}"#.to_vec();
    store.seed(&fingerprint, &stale);
    store.clear_writes();

    let saved = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .expect("a stale fingerprint falls back to patching the package");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert!(document_xml(&saved.bytes).contains("Edited"));
    assert!(store.writes().is_empty(), "reading and patching writes nothing");
    assert_eq!(store.bytes(&fingerprint), Some(stale));
}

#[tokio::test]
async fn a_failed_import_persist_leaves_the_origin_marker_and_refuses_cold_regeneration() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("import-persist-failure");
    let original = sample_docx("Imported");
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    store.fail_write(&package, "storage write unavailable");

    let error = persist_original_to(&store, "alice", &doc_id, &original, "<p>Imported</p>")
        .await
        .expect_err("persisting the original must fail");
    assert!(error.contains("Failed to store the original DOCX"), "{error}");
    assert_eq!(store.bytes(&package), None);
    assert!(
        store
            .bytes(&fingerprint)
            .is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains("content_hash")),
        "the origin marker survives the failed package write"
    );
    crate::storage_core::remove_from_cache(&doc_id).await;
    store.clear_write(&package);
    store.clear_writes();

    let result = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Allow,
    )
    .await;
    assert_refused(result, "docx_source_missing");
    assert!(store.writes().is_empty(), "the failed import must not be overwritten");
    assert_eq!(store.bytes(&package), None);
}

#[tokio::test]
async fn an_interrupted_write_between_package_and_fingerprint_keeps_the_package_usable() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("interrupted-write");
    let original = sample_docx("Old");
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    store.fail_write(&fingerprint, "connection reset between writes");

    let error = persist_original_to(&store, "alice", &doc_id, &original, "<p>Old</p>")
        .await
        .expect_err("the interrupted fingerprint write must fail");
    assert!(error.contains("Failed to store the DOCX fingerprint"), "{error}");
    assert_eq!(store.bytes(&package), Some(original.clone()));
    assert_eq!(store.bytes(&fingerprint), None, "the interrupted write left no fingerprint");
    crate::storage_core::remove_from_cache(&doc_id).await;
    store.clear_write(&fingerprint);
    store.clear_writes();

    let saved = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .expect("the stored package still patches");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert!(document_xml(&saved.bytes).contains("Edited"));
    assert!(store.writes().is_empty());
    assert_eq!(store.bytes(&package), Some(original));
}

#[tokio::test]
async fn a_failed_package_write_keeps_the_fingerprint_and_retry_patches_once() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("failed-overwrite");
    let original = sample_docx("Old");
    persist_and_cool(&store, "alice", &doc_id, &original, "<p>Old</p>").await;
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.fail_write(&package, "storage write unavailable");
    let error = persist_original_to(
        &store, "alice", &doc_id, &sample_docx("Edited"), "<p>Edited</p>",
    )
    .await
    .expect_err("the package write must fail");
    assert!(error.contains("Failed to store the original DOCX"), "{error}");
    assert_eq!(store.bytes(&package), Some(original.clone()));
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before));
    store.clear_write(&package);
    store.clear_writes();

    let saved = bytes_with_fidelity_from(
        &store, "alice", &doc_id, "Doc", "<p>Edited</p>", DocxRegenerate::Refuse,
    )
    .await
    .expect("the retry patches the verified source");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert_eq!(document_xml(&saved.bytes).matches("Edited").count(), 1);
    assert!(store.writes().is_empty());
    assert_eq!(store.bytes(&package), Some(original));
}

#[tokio::test]
async fn a_truncated_package_is_refused_even_when_the_fingerprint_matches() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("truncated-untouched");
    let original = sample_docx("Old");
    let html = "<p>Old</p>";
    persist_and_cool(&store, "alice", &doc_id, &original, html).await;
    let package = docx_path("alice", &doc_id);
    let fingerprint = source_fingerprint_path("alice", &doc_id);
    let truncated = original[..original.len() / 2].to_vec();
    store.seed(&package, &truncated);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.clear_writes();

    let result = bytes_with_fidelity_from(
        &store, "alice", &doc_id, "Doc", html, DocxRegenerate::Allow,
    )
    .await;
    assert_refused(result, "package_unreadable");
    assert!(store.writes().is_empty());
    assert_eq!(store.bytes(&package), Some(truncated));
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before));
}
