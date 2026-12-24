//! Q01 (#4716) — public-link revocation must fail closed before the package
//! is overwritten, using the production save-back API over the in-memory Drive.

use std::sync::Arc;

use botdocs::storage::{convert_docx_to_html, remove_from_cache, DocxRegenerate, SaveBackError};
use botdocs::storage_save_back::{
    DriveSaveBackStore, SaveBackPolicy, SaveBackRequest, SourceSaveBack,
};
use botdocs::types_core::DriveSource;

use super::isolation::{doc_id, doc_key, doc_state, seed, BUCKET};
use super::isolation_evidence::{emit_and_assert, Q01EvidenceRecord};
use super::memory_drive::MemoryDrive;
use crate::{fixture, DOCX_FIXTURE};

struct RevokeFailurePolicy;

impl SaveBackPolicy for RevokeFailurePolicy {
    fn authorize(&self, _bucket: &str, _key: &str) -> Result<(), SaveBackError> {
        Ok(())
    }

    fn revoke(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Err("public link store unavailable".to_string())
    }
}

#[tokio::test]
async fn failed_public_link_revocation_fails_closed_without_writing() {
    let drive = Arc::new(MemoryDrive::default());
    let state = doc_state(drive.clone());
    let id = doc_id("revocation");
    let original = fixture(DOCX_FIXTURE);
    let html = convert_docx_to_html(&original).expect("html");
    let edited = html.replacen("ALEX RIVERA", "ALEX RIVERA Revoked", 1);
    assert_ne!(edited, html);
    seed(&drive, "alice", &id, &original, &html).await;
    remove_from_cache(&id).await;

    let package_key = doc_key("alice", &id);
    let store = DriveSaveBackStore::from_state(&state);
    let save_back = SourceSaveBack::new(&store, BUCKET, "alice", &id);
    save_back
        .bind(&DriveSource {
            bucket: BUCKET.to_string(),
            path: package_key.clone(),
        })
        .await
        .expect("bind source");
    let plan = save_back
        .plan(
            &RevokeFailurePolicy,
            &SaveBackRequest {
                content: &edited,
                title: "Resume",
                overwrite: false,
                requested: None,
                regenerate: DocxRegenerate::Refuse,
                expected_version: None,
            },
        )
        .await
        .expect("plan")
        .expect("bound source");
    let writes_before = drive.writes().len();
    let error = save_back
        .write(&RevokeFailurePolicy, &plan)
        .await
        .expect_err("a failed link revocation must fail closed");
    assert_eq!(error.code(), "doc_save_revoke_failed");
    assert_eq!(error.status(), axum::http::StatusCode::CONFLICT);
    let body = error.body();
    assert_eq!(body["code"], "doc_save_revoke_failed");
    assert_eq!(body["target"]["bucket"].as_str(), Some(BUCKET));
    assert_eq!(
        body["target"]["path"].as_str(),
        Some(package_key.as_str())
    );
    assert_eq!(
        drive.bytes(BUCKET, &package_key),
        Some(original.clone()),
        "failed revocation must leave the source package byte-identical"
    );
    assert_eq!(
        drive.writes().len(),
        writes_before,
        "failed revocation must not write new bytes or advance the binding"
    );

    let record = emit_and_assert(Q01EvidenceRecord {
        case: "revoked_link_failure_fails_closed",
        previous_revision: 1,
        draft_result: "planned_not_published",
        source_result: "unchanged_revoke_failed",
        conditional_publish_count: 0,
        recovery_action: "none",
        logical_publications: 0,
    });
    assert_eq!(record.logical_publications, 0);
}
