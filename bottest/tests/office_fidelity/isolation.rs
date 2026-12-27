//! Q01 (#4716) — storage, tenant and fault isolation through the production
//! DOCX save entry point.
//!
//! The in-memory Drive (with injected read/write faults) replaces the object
//! store, while `docx_bytes_with_fidelity` runs the same read/cache/patch path
//! the server uses. Every test asserts the stored package and fingerprint stay
//! byte-identical and zero objects are written on refusal. No real tenant data,
//! tokens or signed URLs enter the fixtures or evidence.

use std::sync::Arc;

use botdocs::state::DocState;
use botdocs::storage::{
    convert_docx_to_html, docx_bytes_with_fidelity, get_user_docs_path, remove_from_cache,
    DocxFidelity, DocxRegenerate,
};
use botlib::traits::DriveRepository;

use super::isolation_evidence::{emit_and_assert, Q01EvidenceRecord};
use crate::memory_drive::MemoryDrive;
use crate::{changed_parts, fixture, part, part_hash, DOCX_FIXTURE};

pub(super) const BUCKET: &str = "office-fidelity.gbai";

pub(super) fn doc_state(drive: Arc<MemoryDrive>) -> DocState {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://unused:unused@127.0.0.1:1/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        BUCKET.to_string(),
        Default::default(),
    )
}

pub(super) fn doc_key(owner: &str, id: &str) -> String {
    format!("{}/{id}.docx", get_user_docs_path(owner))
}

pub(super) fn fingerprint_key(owner: &str, id: &str) -> String {
    format!("{}/{id}.docx.source.json", get_user_docs_path(owner))
}

pub(super) fn doc_id(label: &str) -> String {
    format!("q01-{label}-{}", uuid::Uuid::new_v4())
}

pub(super) async fn seed(
    drive: &MemoryDrive,
    owner: &str,
    id: &str,
    bytes: &[u8],
    html: &str,
) {
    let key = doc_key(owner, id);
    drive
        .put_object(BUCKET, &key, bytes.to_vec(), None)
        .await
        .expect("seed package");
    let fingerprint = serde_json::json!({
        "content_hash": part_hash(html.as_bytes()),
        "docx_source": true,
        "revision": 1,
    });
    drive
        .put_object(
            BUCKET,
            &fingerprint_key(owner, id),
            fingerprint.to_string().into_bytes(),
            Some("application/json"),
        )
        .await
        .expect("seed fingerprint");
}

#[tokio::test]
async fn tenant_documents_with_the_same_id_stay_isolated_in_cache_and_drive() {
    let drive = Arc::new(MemoryDrive::default());
    let alice_state = doc_state(drive.clone());
    let bob_state = doc_state(drive.clone());
    let shared_id = doc_id("shared");
    let alice_bytes = fixture(DOCX_FIXTURE);
    let bob_bytes = fixture("FIN-204_Fee_review.docx");
    let alice_html = convert_docx_to_html(&alice_bytes).expect("alice html");
    let bob_html = convert_docx_to_html(&bob_bytes).expect("bob html");
    seed(&drive, "alice", &shared_id, &alice_bytes, &alice_html).await;
    seed(&drive, "bob", &shared_id, &bob_bytes, &bob_html).await;
    remove_from_cache(&shared_id).await;
    drive.clear_writes();

    let alice_saved = docx_bytes_with_fidelity(
        &alice_state,
        "alice",
        &shared_id,
        "Resume",
        &alice_html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("alice untouched save");
    assert_eq!(alice_saved.fidelity, DocxFidelity::Preserved);
    assert_eq!(alice_saved.bytes, alice_bytes);

    let bob_saved = docx_bytes_with_fidelity(
        &bob_state,
        "bob",
        &shared_id,
        "Fee review",
        &bob_html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("bob untouched save");
    assert_eq!(bob_saved.fidelity, DocxFidelity::Preserved);
    assert_eq!(
        bob_saved.bytes, bob_bytes,
        "bob must never receive alice's cached or stored package"
    );
    assert!(
        drive.writes().is_empty(),
        "an untouched cold save must not write any object"
    );
    assert_eq!(drive.bytes(BUCKET, &doc_key("alice", &shared_id)), Some(alice_bytes));
    assert_eq!(drive.bytes(BUCKET, &doc_key("bob", &shared_id)), Some(bob_bytes.clone()));

    // Restart: clearing the cache and building a fresh state must reopen the
    // same tenant's durable package.
    remove_from_cache(&shared_id).await;
    let restarted = doc_state(drive.clone());
    let reopened = docx_bytes_with_fidelity(
        &restarted,
        "bob",
        &shared_id,
        "Fee review",
        &bob_html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("cold reopen after restart");
    assert_eq!(reopened.bytes, bob_bytes);
    assert!(drive.writes().is_empty());

    assert_eq!(get_user_docs_path("../bob"), "users/.._bob/docs");
    assert!(!get_user_docs_path("../../bob").contains("../"));

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "tenant_same_id_cache_drive_isolation",
        previous_revision: 1,
        draft_result: "preserved",
        source_result: "unchanged",
        conditional_publish_count: 0,
        recovery_action: "reopen_same_tenant_after_restart",
        logical_publications: 0,
    });
    assert_eq!(record.logical_publications, 0);
}

#[tokio::test]
async fn denied_read_and_deleted_source_refuse_with_zero_writes() {
    let drive = Arc::new(MemoryDrive::default());
    let state = doc_state(drive.clone());
    let id = doc_id("denied");
    let original = fixture(DOCX_FIXTURE);
    let html = convert_docx_to_html(&original).expect("html");
    let edited = html.replacen("ALEX RIVERA", "ALEX RIVERA Denied", 1);
    assert_ne!(edited, html);
    seed(&drive, "alice", &id, &original, &html).await;
    remove_from_cache(&id).await;
    let package = doc_key("alice", &id);
    let fingerprint = fingerprint_key("alice", &id);
    let fingerprint_before = drive.bytes(BUCKET, &fingerprint).expect("fingerprint");
    drive.clear_writes();

    drive.fail_read(BUCKET, &package, "access denied (403)");
    let denied = docx_bytes_with_fidelity(
        &state,
        "alice",
        &id,
        "Resume",
        &edited,
        DocxRegenerate::Allow,
    )
    .await
    .expect_err("denied read must refuse");
    assert_eq!(denied.code(), "docx_patch_refused");
    assert_eq!(denied.report().warning_codes(), "docx_source_read_failed");
    assert!(drive.writes().is_empty(), "denied read must write nothing");
    assert_eq!(drive.bytes(BUCKET, &package), Some(original.clone()));
    assert_eq!(drive.bytes(BUCKET, &fingerprint), Some(fingerprint_before.clone()));

    drive.clear_read(BUCKET, &package);
    drive.remove(BUCKET, &package);
    let missing = docx_bytes_with_fidelity(
        &state,
        "alice",
        &id,
        "Resume",
        &edited,
        DocxRegenerate::Allow,
    )
    .await
    .expect_err("deleted source with history must refuse");
    assert_eq!(missing.code(), "docx_patch_refused");
    assert_eq!(missing.report().warning_codes(), "docx_source_missing");
    assert!(drive.writes().is_empty(), "missing source must write nothing");
    assert_eq!(drive.bytes(BUCKET, &package), None);
    assert_eq!(drive.bytes(BUCKET, &fingerprint), Some(fingerprint_before.clone()));

    let denied_record = emit_and_assert(Q01EvidenceRecord {
        case: "denied_read_with_source_history",
        previous_revision: 1,
        draft_result: "refused",
        source_result: "unchanged",
        conditional_publish_count: 0,
        recovery_action: "none",
        logical_publications: 0,
    });
    assert_eq!(denied_record.conditional_publish_count, 0);
    let deleted_record = emit_and_assert(Q01EvidenceRecord {
        case: "deleted_source_with_source_history",
        previous_revision: 1,
        draft_result: "refused",
        source_result: "unchanged_missing",
        conditional_publish_count: 0,
        recovery_action: "none",
        logical_publications: 0,
    });
    assert_eq!(deleted_record.logical_publications, 0);
}

#[tokio::test]
async fn replaced_corrupt_source_is_refused_and_left_intact() {
    let drive = Arc::new(MemoryDrive::default());
    let state = doc_state(drive.clone());
    let id = doc_id("corrupt");
    let original = fixture(DOCX_FIXTURE);
    let html = convert_docx_to_html(&original).expect("html");
    let edited = html.replacen("ALEX RIVERA", "ALEX RIVERA Corrupt", 1);
    seed(&drive, "alice", &id, &original, &html).await;
    remove_from_cache(&id).await;
    let package = doc_key("alice", &id);
    let fingerprint = fingerprint_key("alice", &id);
    let corrupt = b"not a docx package".to_vec();
    drive
        .put_object(BUCKET, &package, corrupt.clone(), None)
        .await
        .expect("replace source with corrupt bytes");
    drive.clear_writes();
    let fingerprint_before = drive.bytes(BUCKET, &fingerprint).expect("fingerprint");

    let refused = docx_bytes_with_fidelity(
        &state,
        "alice",
        &id,
        "Resume",
        &edited,
        DocxRegenerate::Refuse,
    )
    .await
    .expect_err("corrupt stored source must refuse");
    assert_eq!(refused.code(), "docx_patch_refused");
    assert_eq!(refused.report().warning_codes(), "package_unreadable");
    assert!(drive.writes().is_empty(), "refusal must not overwrite anything");
    assert_eq!(drive.bytes(BUCKET, &package), Some(corrupt));
    assert_eq!(drive.bytes(BUCKET, &fingerprint), Some(fingerprint_before));

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "replaced_corrupt_source_refused",
        previous_revision: 1,
        draft_result: "refused",
        source_result: "unchanged_corrupt",
        conditional_publish_count: 0,
        recovery_action: "none",
        logical_publications: 0,
    });
    assert_eq!(record.draft_result, "refused");
}

#[tokio::test]
async fn simultaneous_edits_preserve_independent_results_and_never_mutate_source() {
    let drive = Arc::new(MemoryDrive::default());
    let state = doc_state(drive.clone());
    let id = doc_id("concurrent");
    let original = fixture(DOCX_FIXTURE);
    let html = convert_docx_to_html(&original).expect("html");
    let edit_one = html.replacen("ALEX RIVERA", "ALEX RIVERA One", 1);
    let edit_two = html.replacen("ALEX RIVERA", "ALEX RIVERA Two", 1);
    assert_ne!(edit_one, html);
    assert_ne!(edit_two, html);
    seed(&drive, "alice", &id, &original, &html).await;
    remove_from_cache(&id).await;
    drive.clear_writes();

    let (one, two) = tokio::join!(
        docx_bytes_with_fidelity(&state, "alice", &id, "Resume", &edit_one, DocxRegenerate::Refuse),
        docx_bytes_with_fidelity(&state, "alice", &id, "Resume", &edit_two, DocxRegenerate::Refuse),
    );
    let one = one.expect("first simultaneous save");
    let two = two.expect("second simultaneous save");
    assert_eq!(one.fidelity, DocxFidelity::Preserved);
    assert_eq!(two.fidelity, DocxFidelity::Preserved);
    assert_eq!(
        changed_parts(&original, &one.bytes),
        vec!["word/document.xml".to_string()]
    );
    assert_eq!(
        changed_parts(&original, &two.bytes),
        vec!["word/document.xml".to_string()]
    );
    assert!(part(&one.bytes, "word/document.xml").contains("One"));
    assert!(part(&two.bytes, "word/document.xml").contains("Two"));
    assert_eq!(
        drive.bytes(BUCKET, &doc_key("alice", &id)),
        Some(original),
        "simultaneous cold saves must not rewrite the stored source"
    );
    assert!(
        drive.writes().is_empty(),
        "the read/patch path is write-free; conditional publication is a separate C10/C11 proof"
    );

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "simultaneous_read_patch_isolation",
        previous_revision: 1,
        draft_result: "preserved_independently",
        source_result: "unchanged",
        conditional_publish_count: 0,
        recovery_action: "defer_to_conditional_publish",
        logical_publications: 0,
    });
    assert_eq!(record.conditional_publish_count, 0);
}
