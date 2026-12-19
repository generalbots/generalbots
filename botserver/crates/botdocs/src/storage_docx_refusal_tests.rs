//! #3264 — a DOCX patch that cannot be applied never rebuilds the document
//! from the flattened model: the stored package stays byte-for-byte untouched,
//! the refusal is typed, and only `allow_regenerate` can replace it.
//!
//! #4255 — the cold storage fault matrix extends these refusal guarantees in
//! `storage_docx_cold_failure_tests.rs` (timeout, denied read, missing package
//! with source marker, truncated package, stale fingerprint, failed import
//! persist, interrupted package/fingerprint write) with zero-write assertions.
//! Retry-once, résumé 7 tables/34 cells, FIN-204 workday header/footer/table
//! and version-conflict preservation live in `storage_docx_retry_tests.rs` and
//! `storage_drive_cold_save_tests.rs`.
use super::test_support::*;
use super::*;

#[derive(Debug)]
struct UnreadableOrigin {
    package_key: String,
}

impl DocxSourceStore for UnreadableOrigin {
    fn read(&self, key: &str) -> BoxFutureVecU8 {
        let error = if key == self.package_key {
            "missing object"
        } else {
            "connection timed out"
        };
        Box::pin(async move { Err(error.to_string()) })
    }

    fn write(&self, _key: &str, _bytes: Vec<u8>, _content_type: &str) -> BoxFutureUnit {
        panic!("an uncertain source must not be written")
    }
}

#[tokio::test]
async fn missing_source_with_unreadable_origin_is_never_rebuilt() {
    let doc_id = new_doc_id("unreadable-origin");
    let store = UnreadableOrigin {
        package_key: docx_path("bob", &doc_id),
    };
    let result = bytes_with_fidelity_from(
        &store,
        "bob",
        &doc_id,
        "Report",
        "<p>Edited</p>",
        DocxRegenerate::Allow,
    )
    .await;
    assert!(matches!(
        result,
        Err(DocxSourceError::Refused(report))
            if report.warning_codes() == "docx_source_read_failed"
    ));
}

/// #3264 — an unreadable stored package is refused with a typed reason and is
/// left untouched; the save does not quietly replace it with a rebuild.
#[tokio::test]
async fn an_unreadable_stored_package_is_refused_and_kept() {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("corrupt");

    persist_original_to(&store, "bob", &doc_id, b"not a zip archive", "<p>Old</p>")
        .await
        .expect("persist the unusable package");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let refused = bytes_with_fidelity_from(
        &store,
        "bob",
        &doc_id,
        "Report",
        "<p>Recovered</p>",
        DocxRegenerate::Refuse,
    )
    .await;

    match refused {
        Err(DocxSourceError::Refused(report)) => assert_eq!(
            report.warning_codes(),
            "package_unreadable",
            "the unreadable package is named"
        ),
        Err(other) => return assert!(false, "unexpected refusal: {other}"),
        Ok(_) => return assert!(false, "an unreadable package must be refused"),
    }
    assert_eq!(
        store.bytes(&docx_path("bob", &doc_id)),
        Some(b"not a zip archive".to_vec()),
        "the stored package must stay byte-identical"
    );
    assert!(
        store
            .bytes(&source_fingerprint_path("bob", &doc_id))
            .is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains("content_hash")),
        "the fingerprint must not advance either"
    );
}

/// #3264 — the explicit opt-in is the only way a stored package becomes a
/// rebuild, and the fidelity then says `degraded`, never `preserved`.
#[tokio::test]
async fn an_explicit_regenerate_opt_in_labels_the_rebuild_degraded() {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("corrupt-optin");

    persist_original_to(&store, "bob", &doc_id, b"not a zip archive", "<p>Old</p>")
        .await
        .expect("persist the unusable package");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let rebuilt = bytes_with_fidelity_from(
        &store,
        "bob",
        &doc_id,
        "Report",
        "<p>Recovered</p>",
        DocxRegenerate::Allow,
    )
    .await
    .expect("an explicit rebuild is allowed");

    assert_eq!(rebuilt.fidelity, DocxFidelity::Degraded);
    assert_eq!(rebuilt.fidelity.as_str(), "degraded");
    assert_eq!(rebuilt.patch.warning_codes(), "package_unreadable");
    assert!(is_docx(&rebuilt.bytes));
    assert!(document_xml(&rebuilt.bytes).contains("Recovered"));
}

/// #3263/#3264 — a paragraph-count drift is a typed refusal by default: the
/// package is untouched and no bytes are handed back in its place.
#[tokio::test]
async fn an_unpatchable_package_is_refused_with_a_typed_warning() -> Result<(), String> {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("drift");
    let original = sample_docx("One paragraph");
    persist_original_to(&store, "alice", &doc_id, &original, "<p>One paragraph</p>")
        .await
        .map_err(|error| format!("persist the snapshot: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    match bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>One</p><p>Two</p>",
        DocxRegenerate::Refuse,
    )
    .await
    {
        Err(DocxSourceError::Refused(report)) => {
            assert_eq!(report.warning_codes(), "paragraph_count_drift");
        }
        Err(other) => return Err(format!("unexpected refusal: {other}")),
        Ok(_) => return Err("a paragraph-count drift must be refused".to_string()),
    }
    assert_eq!(
        store.bytes(&docx_path("alice", &doc_id)),
        Some(original),
        "a refused patch must leave the package byte-identical"
    );
    Ok(())
}

/// #3264 — the only path to a rebuild with a stored package is the explicit
/// opt-in, and it reports `degraded` plus the drift that forced it.
#[tokio::test]
async fn an_explicit_regenerate_after_a_drift_reports_degraded() -> Result<(), String> {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("drift-optin");
    persist_original_to(
        &store,
        "alice",
        &doc_id,
        &sample_docx("One paragraph"),
        "<p>One paragraph</p>",
    )
    .await
    .map_err(|error| format!("persist the snapshot: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    let rebuilt = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>One</p><p>Two</p>",
        DocxRegenerate::Allow,
    )
    .await
    .map_err(|error| format!("save: {error}"))?;

    assert_eq!(rebuilt.fidelity.as_str(), "degraded");
    assert_eq!(rebuilt.patch.warning_codes(), "paragraph_count_drift");
    assert!(document_xml(&rebuilt.bytes).contains("One"));
    Ok(())
}

/// #3264 — guard for the silent fallback itself: the rebuild call in
/// `storage_docx_source.rs` must sit behind the `regenerate.allows()` guard, so
/// a refused package can never reach it. A grep tripwire is enough here because
/// the behavioural tests above cover both branches.
#[test]
fn the_rebuild_is_only_reachable_after_an_explicit_opt_in() {
    let source = include_str!("storage_docx_source.rs");
    let guard = source
        .find("if !regenerate.allows()")
        .expect("the opt-in guard must exist");
    let rebuild = source
        .find("convert_html_to_docx(title, content)")
        .expect("the rebuild call must exist");
    assert!(
        guard < rebuild,
        "the rebuild must come after the opt-in guard"
    );
    assert_eq!(
        source.matches("convert_html_to_docx(").count(),
        1,
        "exactly one rebuild call, and it is the guarded one"
    );
}

