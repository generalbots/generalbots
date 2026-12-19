//! DOCX half of the fidelity contract (#2042/#2044): the imported package is
//! persisted beside the document, an untouched save returns it byte for byte
//! after a restart, one text edit changes only `word/document.xml`, and a
//! missing source is distinguished from a corrupt source.

use std::sync::Arc;

use botdocs::state::DocState;
use botdocs::storage::{
    cache_document_bytes, convert_docx_to_html, docx_bytes_with_fidelity, get_user_docs_path,
    remove_from_cache, DocxBytes, DocxFidelity, DocxRegenerate,
};

use crate::memory_drive::MemoryDrive;
use crate::{changed_parts, fixture, part, part_hash, part_hashes, DOCX_FIXTURE};

/// A `DocState` whose Drive is the in-memory bucket. The pool is never used by
/// the DOCX save path, so it is built without touching a database.
fn doc_state(drive: Arc<MemoryDrive>) -> DocState {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://unused:unused@127.0.0.1:1/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        "office-fidelity.gbai".to_string(),
        Default::default(),
    )
}

// Seed the durable import format directly. The production write adapter must
// revoke public links via PostgreSQL, which this in-memory bucket never has.
async fn seed_import(state: &DocState, id: &str, bytes: &[u8], html: &str) {
    let key = format!("{}/{id}.docx", get_user_docs_path("alice"));
    let fingerprint = serde_json::json!({
        "content_hash": part_hash(html.as_bytes()),
        "docx_source": true,
    });
    state
        .drive
        .put_object(&state.bucket_name, &key, bytes.to_vec(), None)
        .await
        .expect("seed package");
    state
        .drive
        .put_object(
            &state.bucket_name,
            &format!("{key}.source.json"),
            fingerprint.to_string().into_bytes(),
            Some("application/json"),
        )
        .await
        .expect("seed package fingerprint");
    cache_document_bytes(id, bytes.to_vec()).await;
    remove_from_cache(id).await;
}

fn doc_id(label: &str) -> String {
    format!("{label}-{}", uuid::Uuid::new_v4())
}

/// Rule 1+2: the imported package is persisted beside the document, survives a
/// cache flush (a restart) and comes back untouched, byte for byte.
#[tokio::test]
async fn docx_untouched_save_returns_the_stored_package() {
    let original = fixture(DOCX_FIXTURE);
    let state = doc_state(Arc::new(MemoryDrive::default()));
    let id = doc_id("untouched");
    let html = convert_docx_to_html(&original).expect("import the resume");
    seed_import(&state, &id, &original, &html).await;

    let DocxBytes {
        bytes, fidelity, ..
    } = docx_bytes_with_fidelity(
        &state,
        "alice",
        &id,
        "Resume",
        &html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("untouched save");

    assert_eq!(fidelity, DocxFidelity::Preserved);
    assert_eq!(fidelity.as_str(), "preserved", "export header value");
    assert_eq!(
        bytes, original,
        "an untouched save must not rebuild the DOCX"
    );
    assert_eq!(
        part_hashes(&bytes),
        part_hashes(&original),
        "every part must hash identically"
    );
}

/// Rule 2: a single text edit changes `word/document.xml` and nothing else.
#[tokio::test]
async fn docx_single_text_edit_changes_only_the_document_part() {
    let original = fixture(DOCX_FIXTURE);
    let state = doc_state(Arc::new(MemoryDrive::default()));
    let id = doc_id("edited");

    let html = convert_docx_to_html(&original).expect("import the resume");
    seed_import(&state, &id, &original, &html).await;
    let edited = html.replacen("ALEX RIVERA", "ALEX RIVERA Silva", 1);
    assert_ne!(edited, html, "fixture must contain the name to edit");

    let DocxBytes {
        bytes, fidelity, ..
    } = docx_bytes_with_fidelity(
        &state,
        "alice",
        &id,
        "Resume",
        &edited,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("edited save");

    assert_eq!(fidelity, DocxFidelity::Preserved);
    assert_eq!(
        changed_parts(&original, &bytes),
        vec!["word/document.xml".to_string()],
        "only the document part may change"
    );
    assert!(
        part(&bytes, "word/document.xml").contains("Silva"),
        "the edit must reach the document XML"
    );
}

/// Rule 4: new files are regenerated. A corrupt import requires explicit consent.
#[tokio::test]
async fn docx_missing_and_corrupt_snapshots_are_distinct() {
    let state = doc_state(Arc::new(MemoryDrive::default()));

    let missing = doc_id("missing");
    let DocxBytes { fidelity, .. } = docx_bytes_with_fidelity(
        &state,
        "alice",
        &missing,
        "New",
        "<p>New</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .expect("save without a snapshot");
    assert_eq!(fidelity, DocxFidelity::Regenerated);
    assert_eq!(fidelity.as_str(), "regenerated", "export header value");

    let corrupt = doc_id("corrupt");
    seed_import(&state, &corrupt, b"not a docx package", "<p>Original</p>").await;
    let refusal = docx_bytes_with_fidelity(
        &state,
        "alice",
        &corrupt,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .expect_err("a corrupt source must fail closed");
    assert_eq!(refusal.code(), "docx_patch_refused");
    assert_eq!(refusal.report().warning_codes(), "package_unreadable");
    let rebuilt = docx_bytes_with_fidelity(
        &state,
        "alice",
        &corrupt,
        "Doc",
        "<p>Edited</p>",
        DocxRegenerate::Allow,
    )
    .await
    .expect("explicit rebuild");
    assert_eq!(rebuilt.fidelity, DocxFidelity::Degraded);
    assert_eq!(rebuilt.patch.warning_codes(), "package_unreadable");
}
