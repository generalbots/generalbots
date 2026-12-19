//! #4255 — cold source failures and version conflicts on the Drive save-back
//! path: typed refusal, zero writes to protected targets, source and binding
//! left intact, and the Docs copy reported as `model_only` with its reason.

use super::payload::keeps_docs_copy;
use super::test_support::*;
use super::*;
use botlib::traits::{BoxFutureOptionDriveMeta, BoxFutureUnit, BoxFutureVecU8};
use crate::docx_patch::{DocxPatchReport, DocxPatchWarning};
use crate::storage_docx_source::DocxPackage;
use crate::storage_drive::DriveSaveReport;
use crate::storage_save_back_error::SaveBackError;
use crate::types_core::{DocsSaveResponse, DriveSource};

#[derive(Debug)]
struct FailingReadStore {
    inner: MemoryStore,
    fail_key: String,
    error: String,
}

impl SaveBackStore for FailingReadStore {
    fn read(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        if key == self.fail_key {
            let error = self.error.clone();
            return Box::pin(async move { Err(error) });
        }
        self.inner.read(bucket, key)
    }

    fn write(
        &self,
        bucket: &str,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> BoxFutureUnit {
        self.inner.write(bucket, key, bytes, content_type)
    }

    fn metadata(&self, bucket: &str, key: &str) -> BoxFutureOptionDriveMeta {
        self.inner.metadata(bucket, key)
    }

    fn delete(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        self.inner.delete(bucket, key)
    }
}

#[tokio::test]
async fn a_cold_drive_read_failure_is_refused_with_zero_writes_and_keeps_the_binding() {
    let inner = seeded_source(sample_docx("Opened"));
    let original = inner.bytes(BOT, SOURCE).expect("the seeded source");
    let store = FailingReadStore {
        inner,
        fail_key: SOURCE.to_string(),
        error: "connection timed out".to_string(),
    };
    let policy = RecordingPolicy::new(&store.inner);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    let bound = save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("bind the Drive source");
    let events_before = store.inner.log();

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>My edit</p>",
                title: "Report",
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error) => {
            assert_eq!(error.code(), "doc_save_target_missing");
            assert_eq!(error.status(), axum::http::StatusCode::GONE);
        }
        Ok(_) => panic!("a cold source read failure must be refused"),
    }
    assert_eq!(
        store.inner.log(),
        events_before,
        "a refusal must emit no write or revoke"
    );
    assert_eq!(
        store.inner.bytes(BOT, SOURCE),
        Some(original),
        "the protected source must stay byte-identical"
    );
    let binding = save_back.binding().await.expect("binding survives the refusal");
    assert_eq!(binding.key, SOURCE);
    assert_eq!(binding.version, bound.version);
}

#[tokio::test]
async fn a_drive_source_change_keeps_source_binding_and_local_recovery_intact() {
    let store = seeded_source(sample_docx("Opened"));
    let original = store.bytes(BOT, SOURCE).expect("the seeded source");
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("bind the Drive source");
    let binding_before = save_back.binding().await.expect("the binding");
    let sidecar_before = store
        .bytes(BOT, &SourceBinding::sidecar_key(USER, DOC))
        .expect("the binding sidecar");
    let events_before = store.log();

    let newer = sample_docx("Someone else's edit");
    store.seed(BOT, SOURCE, newer.clone(), DOCX_CONTENT_TYPE);

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>Local edit</p>",
                title: "Report",
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error) => {
            assert_eq!(error.code(), "doc_save_conflict");
            let body = error.body();
            assert_eq!(body["expected_version"].as_str(), Some(binding_before.version.as_str()));
            assert_eq!(body["current_version"].as_str(), Some(etag(&newer).as_str()));
        }
        Ok(_) => panic!("a changed Drive source must be refused"),
    }
    assert_eq!(store.bytes(BOT, SOURCE), Some(newer));
    assert_eq!(
        store.bytes(BOT, &SourceBinding::sidecar_key(USER, DOC)),
        Some(sidecar_before),
        "the binding must not advance on a conflict"
    );
    assert_eq!(store.log(), events_before, "a conflict writes nothing");
    assert_ne!(original, store.bytes(BOT, SOURCE).expect("the newer source"));
}

#[test]
fn a_cold_source_fidelity_refusal_reports_model_only_and_names_the_untouched_package() {
    let patch = DocxPatchReport::refused(DocxPatchWarning::SourceReadFailed {
        detail: "stored package read failed".to_string(),
    });
    let docs_path = format!(
        "{}/drive-users-alice-.gbdrive-report-docx.html",
        crate::storage_core::get_user_docs_path(USER)
    );
    let report = DriveSaveReport {
        path: docs_path.clone(),
        version: 2,
        previous_version: 1,
        size: 42,
        overwrote: true,
        docx: Some(DocxPackage::NotWritten {
            key: SOURCE.to_string(),
            code: "docx_patch_refused".to_string(),
            report: patch.clone(),
        }),
    };
    let mut response = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..Default::default()
    };
    describe_unbound_source(&mut response, BOT, &report);
    assert_eq!(
        response.fidelity.as_deref(),
        Some("model_only"),
        "the Docs copy is saved, not reported as a native package save"
    );
    assert_eq!(response.fidelity_reason.as_deref(), Some("docx_patch_refused"));
    assert_eq!(
        response.target.as_ref().map(|target| target.path.as_str()),
        Some(docs_path.as_str())
    );
    assert_eq!(
        response.target.as_ref().map(|target| target.in_place),
        Some(false)
    );
    let untouched = response
        .untouched_source
        .as_ref()
        .expect("the untouched package is named");
    assert_eq!(untouched.path.as_str(), SOURCE);
    assert!(!untouched.in_place);
    assert_eq!(
        response.docx_patch.as_ref().map(DocxPatchReport::warning_codes),
        Some("docx_source_read_failed".to_string())
    );
    assert!(
        response
            .message
            .as_deref()
            .is_some_and(|message| message.contains("left untouched")),
        "the visible message names the refusal: {:?}",
        response.message
    );
    assert!(keeps_docs_copy(&SaveBackError::FidelityRefused {
        bucket: BOT.to_string(),
        key: SOURCE.to_string(),
        report: patch,
    }));
}
