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

#[tokio::test]
async fn an_unbound_source_is_authorized_before_any_metadata_read_or_binding()
-> Result<(), String> {
    let original = sample_docx("Cross tenant");
    let store = seeded_source(original.clone());
    let policy = RecordingPolicy::read_only(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>My edit</p>",
                requested: Some(&DriveSource {
                    bucket: BOT.to_string(),
                    path: SOURCE.to_string(),
                }),
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error) => {
            assert_eq!(error.code(), "doc_save_read_only");
            assert_eq!(error.status(), axum::http::StatusCode::FORBIDDEN);
            assert_eq!(error.target(), (BOT, SOURCE));
        }
        Ok(_) => return Err("a denied destination must be refused before binding".to_string()),
    }
    assert!(save_back.binding().await.is_none(), "denied source must not be bound");
    let sidecar = SourceBinding::sidecar_key(USER, DOC);
    assert!(
        store.bytes(BOT, &sidecar).is_none(),
        "no sidecar may be written before authorization"
    );
    assert!(store.log().is_empty(), "a denied source request writes nothing");
    Ok(())
}

#[tokio::test]
async fn binding_an_absent_source_refuses_without_writing_a_sidecar() -> Result<(), String> {
    let store = MemoryStore::new();
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    let source = DriveSource {
        bucket: BOT.to_string(),
        path: SOURCE.to_string(),
    };
    match save_back.bind(&source).await {
        Ok(_) => return Err("binding an absent source must fail".to_string()),
        Err(message) => assert!(message.contains("does not exist"), "names absence: {message}"),
    }
    assert!(save_back.binding().await.is_none());
    assert!(store.keys().is_empty(), "no empty-version binding may be recorded");
    assert!(store.log().is_empty(), "refused bind writes nothing");
    Ok(())
}

#[tokio::test]
async fn a_first_save_naming_an_absent_source_is_refused_without_binding() -> Result<(), String> {
    let store = MemoryStore::new();
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    let source = DriveSource {
        bucket: BOT.to_string(),
        path: SOURCE.to_string(),
    };
    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>My edit</p>",
                requested: Some(&source),
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error) => {
            assert_eq!(error.code(), "doc_save_target_missing");
            assert_eq!(error.status(), axum::http::StatusCode::GONE);
            assert_eq!(error.target(), (BOT, SOURCE));
        }
        Ok(_) => return Err("an absent named source must be refused".to_string()),
    }
    assert!(save_back.binding().await.is_none(), "absence must not leave a binding");
    assert!(store.keys().is_empty());
    assert!(store.log().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_noop_save_keeps_the_source_and_emits_no_replacement_or_revoke() -> Result<(), String> {
    let original = sample_docx("Unchanged");
    let store = seeded_source(original.clone());
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .map_err(|error| format!("bind: {error}"))?;
    let events_before = store.log();
    let plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>Unchanged</p>",
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.code().to_string())?
        .ok_or_else(|| "a bound document has a source".to_string())?;
    let outcome = save_back
        .write(&policy, &plan)
        .await
        .map_err(|error| error.code().to_string())?;
    assert!(!outcome.overwrote, "a no-op is not a replacement");
    assert_eq!(outcome.previous_version, outcome.new_version);
    assert_eq!(outcome.new_version, etag(&original));
    assert_eq!(outcome.target.path, SOURCE);
    assert!(outcome.target.in_place);
    assert_eq!(store.bytes(BOT, SOURCE), Some(original));
    assert_eq!(store.log(), events_before, "a no-op writes or revokes nothing");
    let binding = save_back.binding().await.ok_or_else(|| "binding remains".to_string())?;
    assert_eq!(binding.version, etag(&store.bytes(BOT, SOURCE).ok_or("source")?));
    Ok(())
}

#[tokio::test]
async fn a_failed_public_link_revocation_leaves_source_and_binding_unchanged()
-> Result<(), String> {
    let original = sample_docx("Original");
    let store = seeded_source(original.clone());
    let policy = RecordingPolicy::fail_revoke(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    let bound = save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .map_err(|error| format!("bind: {error}"))?;
    let sidecar = SourceBinding::sidecar_key(USER, DOC);
    let sidecar_before = store.bytes(BOT, &sidecar).ok_or_else(|| "binding".to_string())?;
    let plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>Edited</p>",
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.code().to_string())?
        .ok_or_else(|| "a bound document has a source".to_string())?;
    match save_back.write(&policy, &plan).await {
        Err(SaveBackError::RevokeFailed { bucket, key }) => {
            assert_eq!(bucket, BOT);
            assert_eq!(key, SOURCE);
        }
        Err(other) => return Err(format!("unexpected refusal: {}", other.code())),
        Ok(_) => return Err("a failed revocation must fail closed".to_string()),
    }
    assert_eq!(store.bytes(BOT, SOURCE), Some(original), "original bytes must survive");
    assert_eq!(store.bytes(BOT, &sidecar), Some(sidecar_before), "binding must not advance");
    assert!(
        !store.log().iter().any(|event| event == &format!("write:{BOT}/{SOURCE}")),
        "failed revocation must not write the source"
    );
    assert_eq!(save_back.binding().await.ok_or("binding")?.version, bound.version);
    Ok(())
}

#[tokio::test]
async fn overwrite_permission_cannot_bypass_a_fidelity_refusal() -> Result<(), String> {
    let original = sample_docx("Only paragraph");
    let store = seeded_source(original.clone());
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .map_err(|error| format!("bind: {error}"))?;
    let events_before = store.log();
    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>First</p><p>Second</p>",
                overwrite: true,
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error @ SaveBackError::FidelityRefused { .. }) => {
            assert_eq!(error.code(), "doc_save_fidelity_refused");
            assert_eq!(
                error.body()["docx_patch"]["warnings"][0]["code"].as_str(),
                Some("paragraph_count_drift")
            );
        }
        Err(other) => return Err(format!("unexpected refusal: {}", other.code())),
        Ok(_) => return Err("overwrite must not bypass fidelity verification".to_string()),
    }
    assert_eq!(store.bytes(BOT, SOURCE), Some(original));
    assert_eq!(store.log(), events_before, "refusal writes and revokes nothing");
    Ok(())
}
