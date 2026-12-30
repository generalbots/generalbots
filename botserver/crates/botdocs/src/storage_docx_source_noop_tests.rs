//! #4792 — persisting the already-stored package with identical bytes and
//! content fingerprint is a true no-op and issues no write/revoke.

use super::cold_failure_tests::FaultStore;
use super::test_support::*;
use super::*;

#[tokio::test]
async fn persisting_the_same_package_and_content_fingerprint_writes_nothing() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("persist-noop");
    let original = sample_docx("Same report");
    let html = "<p>Same report</p>";
    persist_and_cool(&store, "alice", &doc_id, &original, html).await;
    let package_before = store
        .bytes(&docx_path("alice", &doc_id))
        .expect("package");
    let fingerprint_before = store
        .bytes(&source_fingerprint_path("alice", &doc_id))
        .expect("fingerprint");
    store.clear_writes();

    persist_original_to(&store, "alice", &doc_id, &original, html)
        .await
        .expect("the identical persist is a no-op");
    assert!(
        store.writes().is_empty(),
        "a no-op persist must not rewrite the package or fingerprint: {:?}",
        store.writes()
    );
    assert_eq!(store.bytes(&docx_path("alice", &doc_id)), Some(package_before));
    assert_eq!(
        store.bytes(&source_fingerprint_path("alice", &doc_id)),
        Some(fingerprint_before)
    );

    let edited_package = sample_docx("Same report EDITED");
    persist_original_to(&store, "alice", &doc_id, &edited_package, html)
        .await
        .expect("different bytes still persist");
    assert!(
        store.writes().iter().any(|key| key == &docx_path("alice", &doc_id)),
        "changed package bytes must be written"
    );
}
