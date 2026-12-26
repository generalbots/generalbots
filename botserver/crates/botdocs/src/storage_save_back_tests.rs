//! #3267 — writing the opened Drive object back in place, the revoke-before-write
//! ordering, the durable binding and the response payload.

use super::test_support::*;
use super::*;
use super::payload::{apply_package_refusal, keeps_docs_copy};
use crate::storage_docx_source::DocxPackage;
use crate::storage_drive::DriveSaveReport;
use crate::storage_save_back_error::SaveBackError;
use crate::types_core::{DocsSaveResponse, DriveSource, SaveTargetInfo};

#[tokio::test]
async fn in_place_save_updates_the_same_key_and_not_a_copy() {
    let store = seeded_source(sample_docx("Original text"));
    let original = store.bytes(BOT, SOURCE).expect("the seeded source");
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);

    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");

    let request = SaveBackRequest {
        content: "<p>Edited text</p>",
        overwrite: false,
        requested: None,
        ..Default::default()
    };
    let plan = save_back
        .plan(&policy, &request)
        .await
        .expect("plan the write-back")
        .expect("a bound document has a source");
    let outcome = save_back.write(&policy, &plan).await.expect("write back");

    let updated = store.bytes(BOT, SOURCE).expect("the source still exists");
    assert_ne!(updated, original, "the opened object must hold the new bytes");
    let html = crate::storage::convert_docx_to_html(&updated).expect("read the patched package");
    assert!(html.contains("Edited text"), "patched text: {html}");

    // Exactly two objects: the source and the binding sidecar. No hidden copy.
    assert_eq!(
        store.keys(),
        vec![
            SOURCE.to_string(),
            SourceBinding::sidecar_key(USER, DOC),
        ]
    );
    assert_eq!(outcome.target.path, SOURCE);
    assert_eq!(outcome.target.bucket, BOT);
    assert!(outcome.target.in_place);
    assert!(outcome.overwrote);
    assert_eq!(outcome.previous_size, original.len() as u64);
    assert_eq!(outcome.new_size, updated.len() as u64);
    assert_ne!(outcome.previous_version, outcome.new_version);
    assert_eq!(outcome.fidelity, SaveFidelity::InPlace);
}

#[tokio::test]
async fn public_links_are_revoked_before_the_write() {
    let store = seeded_source(sample_docx("Revoke first"));
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");

    let plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>New text</p>",
                overwrite: false,
                requested: None,
                ..Default::default()
            },
        )
        .await
        .expect("plan")
        .expect("source");
    save_back.write(&policy, &plan).await.expect("write back");

    let events = store.log();
    let revoked = events
        .iter()
        .position(|event| event == &format!("revoke:{BOT}/{SOURCE}"))
        .expect("a revocation happened");
    let written = events
        .iter()
        .position(|event| event == &format!("write:{BOT}/{SOURCE}"))
        .expect("a write happened");
    assert!(revoked < written, "revoke must precede the write: {events:?}");
}

#[tokio::test]
async fn the_binding_survives_a_restart_and_is_per_document() {
    let store = seeded_source(sample_docx("Bound"));
    let first = SourceSaveBack::new(&store, BOT, USER, DOC);
    first
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");

    // A new process reads the sidecar instead of the in-memory state.
    let second = SourceSaveBack::new(&store, BOT, USER, DOC);
    let binding = second.binding().await.expect("the binding survived");
    assert_eq!(binding.bucket, BOT);
    assert_eq!(binding.key, SOURCE);
    assert_eq!(binding.size, store.bytes(BOT, SOURCE).expect("source").len() as u64);

    // Another document id, and another user, must not see it.
    assert!(
        SourceSaveBack::new(&store, BOT, USER, "drive-other")
            .binding()
            .await
            .is_none()
    );
    assert!(
        SourceSaveBack::new(&store, BOT, "bob", DOC)
            .binding()
            .await
            .is_none()
    );
}

#[test]
fn the_save_response_names_the_target_sizes_and_versions() {
    let outcome = SaveBackOutcome {
        target: SaveTargetInfo {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
            in_place: true,
        },
        overwrote: true,
        previous_size: 120,
        new_size: 140,
        previous_version: "\"aaa\"".to_string(),
        new_version: "\"bbb\"".to_string(),
        fidelity: SaveFidelity::InPlace,
        fidelity_reason: None,
        docx_patch: None,
        message: format!("Saved to {SOURCE}"),
    };
    let mut response = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    outcome.apply(&mut response);

    let body = serde_json::to_value(&response).expect("the payload serializes");
    assert_eq!(body["id"].as_str(), Some(DOC));
    assert_eq!(body["target"]["bucket"].as_str(), Some(BOT));
    assert_eq!(body["target"]["path"].as_str(), Some(SOURCE));
    assert_eq!(body["target"]["in_place"].as_bool(), Some(true));
    assert_eq!(body["overwrote"].as_bool(), Some(true));
    assert_eq!(body["previous_size"].as_u64(), Some(120));
    assert_eq!(body["new_size"].as_u64(), Some(140));
    assert_eq!(body["previous_version"].as_str(), Some("\"aaa\""));
    assert_eq!(body["new_version"].as_str(), Some("\"bbb\""));
    assert_eq!(body["fidelity"].as_str(), Some("in_place"));

    // A response without a write names no target instead of inventing one.
    let bare = serde_json::to_value(DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    })
    .expect("the payload serializes");
    assert!(bare.get("target").is_none());
    assert!(bare.get("new_version").is_none());
}

#[tokio::test]
async fn a_paragraph_edit_reports_preserved_and_re_emitted_counts() -> Result<(), String> {
    use docx_rs::{Docx, Paragraph, Run};
    let mut buffer = std::io::Cursor::new(Vec::new());
    Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("Keep me")))
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("Edit me")))
        .build()
        .pack(&mut buffer)
        .map_err(|error| format!("pack the two-paragraph DOCX: {error}"))?;
    let store = seeded_source(buffer.into_inner());
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .map_err(|error| format!("bind: {error}"))?;

    let plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>Keep me</p><p>Edited</p>",
                overwrite: false,
                requested: None,
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.code().to_string())?
        .ok_or("a bound document has a source")?;

    let patch = plan.patch.clone().ok_or("a DOCX plan carries a report")?;
    assert_eq!(patch.preserved, 1, "the untouched paragraph is preserved");
    assert_eq!(patch.re_emitted, 1, "only the edited paragraph is patched");
    assert!(patch.warnings.is_empty());

    let outcome = save_back
        .write(&policy, &plan)
        .await
        .map_err(|error| error.code().to_string())?;
    let stored = store.bytes(BOT, SOURCE).ok_or("the source still exists")?;
    let html = crate::storage::convert_docx_to_html(&stored)
        .map_err(|error| format!("read the patched package: {error}"))?;
    assert!(html.contains("Keep me"), "untouched text survives: {html}");
    assert!(html.contains("Edited"), "the edit landed: {html}");
    assert!(outcome.docx_patch.is_some(), "the outcome carries the report");
    Ok(())
}

#[test]
fn a_fidelity_refusal_names_the_drift_in_the_response() {
    let report = DriveSaveReport {
        path: format!("users/alice/docs/{DOC}.html"),
        version: 2,
        previous_version: 1,
        size: 42,
        overwrote: true,
        docx: None,
    };
    let error = SaveBackError::FidelityRefused {
        bucket: BOT.to_string(),
        key: SOURCE.to_string(),
        report: crate::docx_patch::DocxPatchReport::refused(
            crate::docx_patch::DocxPatchWarning::ParagraphCountDrift {
                source: 3,
                model: 2,
            },
        ),
    };
    let mut response = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    describe_unwritten_source(&mut response, BOT, &report, &error);

    let patch = response.docx_patch.as_ref().expect("the report travels");
    assert_eq!(patch.warning_codes(), "paragraph_count_drift");
    assert_eq!(
        response.target.as_ref().map(|target| target.in_place),
        Some(false)
    );
    // #3264 — the Docs copy was saved; the response must never say in_place.
    assert_eq!(response.fidelity.as_deref(), Some("model_only"));
    assert_eq!(
        response.fidelity_reason.as_deref(),
        Some("doc_save_fidelity_refused")
    );
    let untouched = response.untouched_source.as_ref().expect("names the source");
    assert_eq!(untouched.path, SOURCE);
    assert!(!untouched.in_place);
    let message = response.message.as_deref().unwrap_or_default();
    assert!(message.contains("left untouched"), "says what happened: {message}");
}

/// #3264 — a Docs-copy save whose stored package could not be refreshed says
/// `model_only` with the typed reason and names the package left untouched,
/// instead of reporting the Docs copy as the only thing that changed silently.
#[test]
fn a_refused_package_refresh_is_reported_as_model_only_with_its_source() {
    let package_key = format!("users/alice/docs/{DOC}.docx");
    let report = DriveSaveReport {
        path: format!("users/alice/docs/{DOC}.html"),
        version: 2,
        previous_version: 1,
        size: 42,
        overwrote: true,
        docx: Some(DocxPackage::NotWritten {
            key: package_key.clone(),
            code: "docx_patch_refused".to_string(),
            report: crate::docx_patch::DocxPatchReport::refused(
                crate::docx_patch::DocxPatchWarning::ParagraphCountDrift {
                    source: 3,
                    model: 2,
                },
            ),
        }),
    };
    let mut response = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    describe_namespace_target(&mut response, BOT, &report);
    apply_package_refusal(&mut response, BOT, &report);

    assert_eq!(response.fidelity.as_deref(), Some("model_only"));
    assert_eq!(response.fidelity_reason.as_deref(), Some("docx_patch_refused"));
    assert_eq!(
        response.docx_patch.as_ref().map(|patch| patch.warning_codes()),
        Some("paragraph_count_drift".to_string())
    );
    assert_eq!(
        response.untouched_source.as_ref().map(|target| target.path.as_str()),
        Some(package_key.as_str())
    );
    let message = response.message.as_deref().unwrap_or_default();
    assert!(message.contains(&package_key), "names the untouched package: {message}");
}

/// A refreshed package reports the in-place DOCX package, never HTML only.
#[test]
fn a_refreshed_package_reports_docx_preserved_fidelity() {
    let report = DriveSaveReport {
        path: format!("users/alice/docs/{DOC}.html"),
        version: 2,
        previous_version: 1,
        size: 42,
        overwrote: true,
        docx: Some(DocxPackage::Preserved(crate::docx_patch::DocxPatchReport::default())),
    };
    let mut response = DocsSaveResponse { id: DOC.to_string(), success: true, ..DocsSaveResponse::default() };
    describe_namespace_target(&mut response, BOT, &report);
    apply_package_refusal(&mut response, BOT, &report);
    assert_eq!(response.fidelity.as_deref(), Some("preserved"));
    let target = response.target.as_ref().expect("target is named");
    assert_eq!(target.path, format!("users/alice/docs/{DOC}.docx"));
    assert!(target.in_place && response.untouched_source.is_none());
}

#[test]
fn a_copy_is_never_reported_as_the_opened_file() {
    let report = DriveSaveReport {
        path: format!("users/alice/docs/{DOC}.html"),
        version: 2,
        previous_version: 1,
        size: 42,
        overwrote: true,
        docx: None,
    };

    // No binding: a `drive-…` document whose source is unknown.
    let mut unbound = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    describe_unbound_source(&mut unbound, BOT, &report);
    assert_eq!(
        unbound.target.as_ref().map(|target| target.in_place),
        Some(false)
    );
    assert!(unbound
        .message
        .as_deref()
        .unwrap_or_default()
        .contains("not linked to a Drive file"));

    // A format Docs cannot write back: the opened file is named as untouched.
    let mut unwritten = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    describe_unwritten_source(
        &mut unwritten,
        BOT,
        &report,
        &SaveBackError::NotRepresentable {
            bucket: BOT.to_string(),
            key: "users/alice/.gbdrive/notes.odt".to_string(),
            extension: "odt".to_string(),
        },
    );
    assert_eq!(
        unwritten.target.as_ref().map(|target| target.in_place),
        Some(false)
    );
    let message = unwritten.message.as_deref().unwrap_or_default();
    assert!(message.contains("notes.odt"), "names the untouched file: {message}");
    assert!(message.contains("left untouched"), "says what happened: {message}");
}

/// #3264 — a package that cannot be patched must not abort the save: the Docs
/// copy is written and the response says `model_only`. Only a refusal that
/// concerns the destination itself aborts, so nothing is mutated.
#[test]
fn an_unpatchable_package_still_keeps_the_docs_copy() {
    let fidelity = SaveBackError::FidelityRefused {
        bucket: BOT.to_string(),
        key: SOURCE.to_string(),
        report: crate::docx_patch::DocxPatchReport::refused(
            crate::docx_patch::DocxPatchWarning::ParagraphCountDrift {
                source: 3,
                model: 2,
            },
        ),
    };
    assert!(keeps_docs_copy(&fidelity));
    assert!(keeps_docs_copy(&SaveBackError::NotRepresentable {
        bucket: BOT.to_string(),
        key: "users/alice/.gbdrive/notes.odt".to_string(),
        extension: "odt".to_string(),
    }));
    assert!(keeps_docs_copy(&SaveBackError::RegenerateFailed {
        bucket: BOT.to_string(),
        key: SOURCE.to_string(),
    }));

    assert!(!keeps_docs_copy(&SaveBackError::Conflict {
        bucket: BOT.to_string(),
        key: SOURCE.to_string(),
        expected: "\"a\"".to_string(),
        current: "\"b\"".to_string(),
    }));
    assert!(!keeps_docs_copy(&SaveBackError::Missing {
        bucket: BOT.to_string(),
        key: SOURCE.to_string(),
    }));
    assert!(!keeps_docs_copy(&SaveBackError::ReadOnly {
        bucket: BOT.to_string(),
        key: SOURCE.to_string(),
    }));
}
