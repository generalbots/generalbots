//! Q01 (#4716) — stale revision, tenant mismatch and failed-verification
//! isolation on the production DOCX path and the in-memory Drive.

use std::sync::Arc;

use botdocs::storage::{
    convert_docx_to_html, docx_bytes_with_fidelity, remove_from_cache, DocxFidelity, DocxRegenerate,
};
use botlib::traits::DriveRepository;

use super::isolation::{doc_id, doc_key, doc_state, fingerprint_key, seed, BUCKET};
use super::isolation_evidence::{emit_and_assert, Q01EvidenceRecord};
use super::isolation_publish::{conditional_publish, stored_revision};
use super::memory_drive::MemoryDrive;
use crate::{fixture, part, DOCX_FIXTURE};

#[tokio::test]
async fn stale_revision_and_tenant_mismatch_never_update_another_object() {
    let drive = Arc::new(MemoryDrive::default());
    let alice_state = doc_state(drive.clone());
    let bob_state = doc_state(drive.clone());
    let shared_id = doc_id("tenant-publish");
    let alice_original = fixture(DOCX_FIXTURE);
    let bob_original = fixture("FIN-204_Fee_review.docx");
    let alice_html = convert_docx_to_html(&alice_original).expect("alice html");
    let bob_html = convert_docx_to_html(&bob_original).expect("bob html");
    let alice_edit = alice_html.replacen("ALEX RIVERA", "ALEX RIVERA Published", 1);
    let bob_edit = bob_html.replacen(
        "<h1><strong>Fee review</strong></h1>",
        "<h1><strong>Fee review Published</strong></h1>",
        1,
    );
    assert_ne!(alice_edit, alice_html);
    assert_ne!(bob_edit, bob_html);
    seed(&drive, "alice", &shared_id, &alice_original, &alice_html).await;
    seed(&drive, "bob", &shared_id, &bob_original, &bob_html).await;
    remove_from_cache(&shared_id).await;
    drive.clear_writes();

    let alice_draft = docx_bytes_with_fidelity(
        &alice_state, "alice", &shared_id, "Resume", &alice_edit, DocxRegenerate::Refuse,
    )
    .await
    .expect("alice draft");
    assert_eq!(alice_draft.fidelity, DocxFidelity::Preserved);
    let first = conditional_publish(
        &drive, "alice", &shared_id, 1, &alice_draft.bytes, &alice_edit,
    )
    .await;
    assert!(first.committed && first.acknowledged);
    assert_eq!(first.revision_after, 2);
    let alice_bytes = drive
        .bytes(BUCKET, &doc_key("alice", &shared_id))
        .expect("alice package");
    let writes_before_stale = drive.writes().len();

    let stale = conditional_publish(
        &drive, "alice", &shared_id, 1, &alice_draft.bytes, &alice_edit,
    )
    .await;
    assert!(!stale.committed && !stale.acknowledged);
    assert_eq!(stale.error.as_deref(), Some("stale revision"));
    assert_eq!(stale.revision_after, 2);
    assert_eq!(drive.writes().len(), writes_before_stale);
    assert_eq!(stored_revision(&drive, "alice", &shared_id), 2);
    assert_eq!(
        drive.bytes(BUCKET, &doc_key("alice", &shared_id)),
        Some(alice_bytes.clone())
    );
    let stale_record = emit_and_assert(Q01EvidenceRecord {
        case: "stale_revision_refused",
        previous_revision: 1,
        draft_result: "preserved",
        source_result: "stale_refused",
        conditional_publish_count: 0,
        recovery_action: "reload_current_revision",
        logical_publications: 0,
    });
    assert_eq!(stale_record.logical_publications, 0);

    remove_from_cache(&shared_id).await;
    let bob_draft = docx_bytes_with_fidelity(
        &bob_state, "bob", &shared_id, "Fee review", &bob_edit, DocxRegenerate::Refuse,
    )
    .await
    .expect("bob draft");
    assert_eq!(bob_draft.fidelity, DocxFidelity::Preserved);
    assert_ne!(bob_draft.bytes, alice_draft.bytes);
    assert!(part(&bob_draft.bytes, "word/document.xml").contains("Fee review Published"));
    let bob_publish = conditional_publish(
        &drive, "bob", &shared_id, 1, &bob_draft.bytes, &bob_edit,
    )
    .await;
    assert!(bob_publish.committed && bob_publish.acknowledged);
    assert_eq!(bob_publish.revision_after, 2);
    assert_ne!(doc_key("alice", &shared_id), doc_key("bob", &shared_id));
    assert_eq!(stored_revision(&drive, "alice", &shared_id), 2);
    assert_eq!(stored_revision(&drive, "bob", &shared_id), 2);
    assert_eq!(
        drive.bytes(BUCKET, &doc_key("alice", &shared_id)),
        Some(alice_bytes),
        "a same-id tenant publication must never update alice's object"
    );

    let tenant_record = emit_and_assert(Q01EvidenceRecord {
        case: "tenant_mismatch_same_id_publish",
        previous_revision: bob_publish.previous_revision,
        draft_result: "preserved",
        source_result: "own_tenant_published_other_unchanged",
        conditional_publish_count: 1,
        recovery_action: "none",
        logical_publications: 1,
    });
    assert_eq!(tenant_record.conditional_publish_count, 1);
}

#[tokio::test]
async fn failed_verification_never_updates_source_or_another_tenant_object() {
    let drive = Arc::new(MemoryDrive::default());
    let alice_state = doc_state(drive.clone());
    let shared_id = doc_id("failed-verification");
    let alice_original = fixture(DOCX_FIXTURE);
    let bob_original = fixture("FIN-204_Fee_review.docx");
    let alice_html = convert_docx_to_html(&alice_original).expect("alice html");
    let bob_html = convert_docx_to_html(&bob_original).expect("bob html");
    seed(&drive, "alice", &shared_id, &alice_original, &alice_html).await;
    seed(&drive, "bob", &shared_id, &bob_original, &bob_html).await;
    remove_from_cache(&shared_id).await;
    let corrupt = b"not a docx package".to_vec();
    drive
        .put_object(BUCKET, &doc_key("alice", &shared_id), corrupt.clone(), None)
        .await
        .expect("replace alice's source with corrupt bytes");
    drive.clear_writes();

    let keys_before = drive.keys();
    let alice_fingerprint_before = drive
        .bytes(BUCKET, &fingerprint_key("alice", &shared_id))
        .expect("alice fingerprint");
    let bob_bytes_before = drive
        .bytes(BUCKET, &doc_key("bob", &shared_id))
        .expect("bob package");
    let bob_fingerprint_before = drive
        .bytes(BUCKET, &fingerprint_key("bob", &shared_id))
        .expect("bob fingerprint");
    let edited = alice_html.replacen("ALEX RIVERA", "ALEX RIVERA Refused", 1);
    assert_ne!(edited, alice_html);

    let refused = docx_bytes_with_fidelity(
        &alice_state, "alice", &shared_id, "Resume", &edited, DocxRegenerate::Refuse,
    )
    .await
    .expect_err("failed verification must refuse");
    assert_eq!(refused.code(), "docx_patch_refused");
    assert_eq!(refused.report().warning_codes(), "package_unreadable");
    assert!(drive.writes().is_empty(), "failed verification must write nothing");
    assert_eq!(drive.keys(), keys_before, "no object may be created or removed");
    assert_eq!(drive.bytes(BUCKET, &doc_key("alice", &shared_id)), Some(corrupt));
    assert_eq!(
        drive.bytes(BUCKET, &fingerprint_key("alice", &shared_id)),
        Some(alice_fingerprint_before)
    );
    assert_eq!(
        drive.bytes(BUCKET, &doc_key("bob", &shared_id)),
        Some(bob_bytes_before)
    );
    assert_eq!(
        drive.bytes(BUCKET, &fingerprint_key("bob", &shared_id)),
        Some(bob_fingerprint_before)
    );

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "failed_verification_refused",
        previous_revision: 1,
        draft_result: "refused",
        source_result: "unchanged_other_tenant_untouched",
        conditional_publish_count: 0,
        recovery_action: "none",
        logical_publications: 0,
    });
    let serialized = record.to_json().to_string();
    assert!(!serialized.contains("ALEX RIVERA"));
    assert!(!serialized.contains("corrupt"));
}
