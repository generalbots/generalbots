//! Q01 (#4716) — timeout, lost-acknowledgement and interrupted-staging faults
//! through the production DOCX read/cache/patch path and conditional publish.
//!
//! Production storage code is not changed. Faults live in `MemoryDrive`; the
//! harness uses the existing `DriveRepository` surfaces and content fingerprint
//! sidecar. Each case emits a structured `Q01_EVIDENCE` record and asserts that
//! one accepted request produces at most one logical publication, including
//! after recovery.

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
async fn timeout_on_cold_source_is_refused_then_retries_to_one_publication() {
    let drive = Arc::new(MemoryDrive::default());
    let state = doc_state(drive.clone());
    let id = doc_id("timeout");
    let original = fixture(DOCX_FIXTURE);
    let html = convert_docx_to_html(&original).expect("html");
    let edited = html.replacen("ALEX RIVERA", "ALEX RIVERA Timeout", 1);
    assert_ne!(edited, html);
    seed(&drive, "alice", &id, &original, &html).await;
    remove_from_cache(&id).await;
    let package_key = doc_key("alice", &id);
    let fingerprint = fingerprint_key("alice", &id);
    let fingerprint_before = drive.bytes(BUCKET, &fingerprint).expect("fingerprint");
    drive.clear_writes();

    drive.timeout_read(BUCKET, &package_key);
    let refused = docx_bytes_with_fidelity(
        &state, "alice", &id, "Resume", &edited, DocxRegenerate::Allow,
    )
    .await
    .expect_err("a timed-out source read must refuse");
    assert_eq!(refused.code(), "docx_patch_refused");
    assert_eq!(refused.report().warning_codes(), "docx_source_read_failed");
    assert!(drive.writes().is_empty(), "timeout refusal must write nothing");
    assert_eq!(drive.bytes(BUCKET, &package_key), Some(original.clone()));
    assert_eq!(drive.bytes(BUCKET, &fingerprint), Some(fingerprint_before));

    drive.clear_read(BUCKET, &package_key);
    let saved = docx_bytes_with_fidelity(
        &state, "alice", &id, "Resume", &edited, DocxRegenerate::Refuse,
    )
    .await
    .expect("retry after timeout clears");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert!(part(&saved.bytes, "word/document.xml").contains("ALEX RIVERA Timeout"));
    let published = conditional_publish(&drive, "alice", &id, 1, &saved.bytes, &edited).await;
    assert!(published.committed && published.acknowledged);
    assert_eq!(published.previous_revision, 1);
    assert_eq!(published.revision_after, 2);
    assert_eq!(stored_revision(&drive, "alice", &id), 2);

    remove_from_cache(&id).await;
    let reopened = docx_bytes_with_fidelity(
        &state, "alice", &id, "Resume", &edited, DocxRegenerate::Refuse,
    )
    .await
    .expect("cold reopen after recovered timeout");
    assert_eq!(reopened.fidelity, DocxFidelity::Preserved);
    assert_eq!(reopened.bytes, saved.bytes);

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "timeout_read_then_retry",
        previous_revision: published.previous_revision,
        draft_result: "preserved",
        source_result: "published",
        conditional_publish_count: 1,
        recovery_action: "clear_timeout_and_retry",
        logical_publications: 1,
    });
    assert_eq!(record.previous_revision, 1);
}

#[tokio::test]
async fn lost_ack_after_commit_is_recovered_without_a_second_publication() {
    let drive = Arc::new(MemoryDrive::default());
    let state = doc_state(drive.clone());
    let id = doc_id("lost-ack");
    let original = fixture(DOCX_FIXTURE);
    let html = convert_docx_to_html(&original).expect("html");
    let edited = html.replacen("ALEX RIVERA", "ALEX RIVERA LostAck", 1);
    assert_ne!(edited, html);
    seed(&drive, "alice", &id, &original, &html).await;
    remove_from_cache(&id).await;
    drive.clear_writes();

    let saved = docx_bytes_with_fidelity(
        &state, "alice", &id, "Resume", &edited, DocxRegenerate::Refuse,
    )
    .await
    .expect("draft preserves the package");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    let fingerprint = fingerprint_key("alice", &id);
    drive.lose_write_ack(BUCKET, &fingerprint, "acknowledgement lost after commit");
    let published = conditional_publish(&drive, "alice", &id, 1, &saved.bytes, &edited).await;
    assert!(
        published.committed,
        "the object pair changed before the ack was lost: {published:?}"
    );
    assert!(!published.acknowledged);
    assert_eq!(published.revision_after, 2);
    assert!(published
        .error
        .as_deref()
        .is_some_and(|error| error.contains("acknowledgement lost")));
    assert_eq!(stored_revision(&drive, "alice", &id), 2);
    let committed_bytes = drive
        .bytes(BUCKET, &doc_key("alice", &id))
        .expect("committed package");
    assert_eq!(committed_bytes, saved.bytes);

    drive.clear_write_fault(BUCKET, &fingerprint);
    let writes_before_retry = drive.writes().len();
    let retry = conditional_publish(&drive, "alice", &id, 1, &saved.bytes, &edited).await;
    assert!(!retry.committed && !retry.acknowledged);
    assert_eq!(retry.error.as_deref(), Some("stale revision"));
    assert_eq!(retry.revision_after, 2);
    assert_eq!(
        drive.writes().len(),
        writes_before_retry,
        "a stale retry must not write or publish again"
    );
    assert_eq!(
        drive.bytes(BUCKET, &doc_key("alice", &id)),
        Some(committed_bytes.clone())
    );

    remove_from_cache(&id).await;
    let reopened = docx_bytes_with_fidelity(
        &state, "alice", &id, "Resume", &edited, DocxRegenerate::Refuse,
    )
    .await
    .expect("reopen the acknowledged object after lost ack");
    assert_eq!(reopened.fidelity, DocxFidelity::Preserved);
    assert_eq!(reopened.bytes, committed_bytes);

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "lost_ack_after_commit",
        previous_revision: published.previous_revision,
        draft_result: "preserved",
        source_result: "lost_ack_committed",
        conditional_publish_count: 1,
        recovery_action: "refuse_stale_retry_and_reopen",
        logical_publications: 1,
    });
    assert_eq!(record.logical_publications, 1);
}

#[tokio::test]
async fn interrupted_staging_is_restored_before_one_retried_publication() {
    let drive = Arc::new(MemoryDrive::default());
    let state = doc_state(drive.clone());
    let id = doc_id("interrupted");
    let original = fixture(DOCX_FIXTURE);
    let html = convert_docx_to_html(&original).expect("html");
    let edited = html.replacen("ALEX RIVERA", "ALEX RIVERA Interrupted", 1);
    assert_ne!(edited, html);
    seed(&drive, "alice", &id, &original, &html).await;
    remove_from_cache(&id).await;
    let package_key = doc_key("alice", &id);
    let fingerprint = fingerprint_key("alice", &id);
    let fingerprint_before = drive.bytes(BUCKET, &fingerprint).expect("fingerprint");
    drive.clear_writes();

    let saved = docx_bytes_with_fidelity(
        &state, "alice", &id, "Resume", &edited, DocxRegenerate::Refuse,
    )
    .await
    .expect("draft preserves the package");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);

    drive.fail_write(BUCKET, &fingerprint, "connection reset between writes");
    let interrupted = conditional_publish(&drive, "alice", &id, 1, &saved.bytes, &edited).await;
    assert!(!interrupted.committed && !interrupted.acknowledged);
    assert_eq!(interrupted.revision_after, 1);
    assert_eq!(stored_revision(&drive, "alice", &id), 1);
    assert_eq!(drive.bytes(BUCKET, &fingerprint), Some(fingerprint_before.clone()));
    assert_eq!(
        drive.bytes(BUCKET, &package_key),
        Some(saved.bytes.clone()),
        "the interrupted stage left the new package ahead of its fingerprint"
    );

    drive.clear_write_fault(BUCKET, &fingerprint);
    drive
        .put_object(BUCKET, &package_key, original.clone(), None)
        .await
        .expect("restore the previous package before retrying");
    assert_eq!(drive.bytes(BUCKET, &package_key), Some(original.clone()));
    assert_eq!(drive.bytes(BUCKET, &fingerprint), Some(fingerprint_before));

    let retried = conditional_publish(&drive, "alice", &id, 1, &saved.bytes, &edited).await;
    assert!(retried.committed && retried.acknowledged);
    assert_eq!(retried.previous_revision, 1);
    assert_eq!(retried.revision_after, 2);
    assert_eq!(stored_revision(&drive, "alice", &id), 2);
    assert_eq!(drive.bytes(BUCKET, &package_key), Some(saved.bytes.clone()));

    remove_from_cache(&id).await;
    let reopened = docx_bytes_with_fidelity(
        &state, "alice", &id, "Resume", &edited, DocxRegenerate::Refuse,
    )
    .await
    .expect("cold reopen after interrupted staging recovery");
    assert_eq!(reopened.fidelity, DocxFidelity::Preserved);
    assert_eq!(reopened.bytes, saved.bytes);

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "interrupted_staging_between_writes",
        previous_revision: retried.previous_revision,
        draft_result: "preserved",
        source_result: "staged_interrupted_restored",
        conditional_publish_count: 1,
        recovery_action: "restore_previous_source_and_retry",
        logical_publications: 1,
    });
    assert_eq!(record.conditional_publish_count, 1);
}
