//! #3267 — every refusal of the write-back: a changed remote (and its explicit
//! overwrite), a read-only destination, a deleted/renamed target and a format the
//! editor cannot write back.

use super::test_support::*;
use super::*;
use crate::storage_drive::DriveSaveReport;
use crate::types_core::{DocsSaveResponse, DriveSource};

#[tokio::test]
async fn a_changed_remote_object_is_refused_and_kept() {
    let store = seeded_source(sample_docx("Opened"));
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");
    let bound = save_back.binding().await.expect("the binding");

    // Someone else replaced the file after it was opened.
    let newer = sample_docx("Someone else's edit");
    store.seed(BOT, SOURCE, newer.clone(), DOCX_CONTENT_TYPE);

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>My edit</p>",
                overwrite: false,
                requested: None,
                ..Default::default()
            },
        )
        .await;
    let error = match refused {
        Err(error) => error,
        Ok(_) => panic!("a changed remote object must be refused"),
    };
    assert_eq!(error.code(), "doc_save_conflict");
    assert_eq!(error.status(), axum::http::StatusCode::CONFLICT);
    let body = error.body();
    assert_eq!(body["expected_version"].as_str(), Some(bound.version.as_str()));
    assert_eq!(
        body["current_version"].as_str(),
        Some(etag(&newer).as_str()),
        "both versions travel with the refusal"
    );
    assert_eq!(
        store.bytes(BOT, SOURCE).expect("the newer bytes"),
        newer,
        "the newer remote bytes must never be lost"
    );
}

#[tokio::test]
async fn an_explicit_overwrite_replaces_the_changed_remote() {
    let store = seeded_source(sample_docx("Opened"));
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");

    let newer = sample_docx("Other writer");
    store.seed(BOT, SOURCE, newer.clone(), DOCX_CONTENT_TYPE);

    let plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>Forced</p>",
                overwrite: true,
                requested: None,
                ..Default::default()
            },
        )
        .await
        .expect("an explicit overwrite is allowed")
        .expect("source");
    assert_eq!(plan.previous_version, etag(&newer));
    let outcome = save_back.write(&policy, &plan).await.expect("forced write");
    assert_eq!(outcome.previous_version, etag(&newer));
    let html = crate::storage::convert_docx_to_html(
        &store.bytes(BOT, SOURCE).expect("the source"),
    )
    .expect("read the patched package");
    assert!(html.contains("Forced"), "forced overwrite content: {html}");
}

#[tokio::test]
async fn a_read_only_destination_is_refused() {
    let store = seeded_source(sample_docx("Read only"));
    let policy = RecordingPolicy::read_only(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>edit</p>",
                overwrite: true,
                requested: None,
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
        Ok(_) => panic!("a read-only destination must be refused"),
    }
    assert!(
        !store
            .log()
            .iter()
            .any(|event| event == &format!("write:{BOT}/{SOURCE}")),
        "a read-only destination must not be written"
    );
}

#[tokio::test]
async fn a_deleted_or_renamed_target_is_refused() {
    let store = seeded_source(sample_docx("Will vanish"));
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");
    store.seed(BOT, "users/alice/.gbdrive/renamed.docx", sample_docx("x"), DOCX_CONTENT_TYPE);
    store
        .delete(BOT, SOURCE)
        .await
        .expect("remove the opened object");

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>edit</p>",
                overwrite: false,
                requested: None,
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error) => {
            assert_eq!(error.code(), "doc_save_target_missing");
            assert_eq!(error.status(), axum::http::StatusCode::GONE);
        }
        Ok(_) => panic!("a deleted target must be refused"),
    }
    assert!(
        !store
            .log()
            .iter()
            .any(|event| event == &format!("write:{BOT}/{SOURCE}")),
        "a deleted target must not be written"
    );
}

#[tokio::test]
async fn a_paragraph_count_drift_refuses_the_write_back_and_keeps_the_source() -> Result<(), String> {
    let store = seeded_source(sample_docx("Only paragraph"));
    let original = store.bytes(BOT, SOURCE).ok_or("the seeded source")?;
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .map_err(|error| format!("bind: {error}"))?;

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>First</p><p>Second</p>",
                overwrite: false,
                requested: None,
                ..Default::default()
            },
        )
        .await;

    match refused {
        Err(error) => {
            assert_eq!(error.code(), "doc_save_fidelity_refused");
            assert_eq!(
                error.status(),
                axum::http::StatusCode::UNPROCESSABLE_ENTITY
            );
            let body = error.body();
            assert_eq!(
                body["docx_patch"]["warnings"][0]["code"].as_str(),
                Some("paragraph_count_drift"),
                "the typed warning travels with the refusal: {body}"
            );
        }
        Ok(_) => return Err("a paragraph-count drift must be refused".to_string()),
    }
    assert_eq!(
        store.bytes(BOT, SOURCE).ok_or("the source")?,
        original,
        "the opened file must stay byte-identical when the patch is refused"
    );
    assert!(
        !store
            .log()
            .iter()
            .any(|event| event == &format!("write:{BOT}/{SOURCE}")),
        "a refused patch must not write the source"
    );
    Ok(())
}

#[tokio::test]
async fn an_unsupported_format_is_reported_without_touching_the_source() {
    let store = MemoryStore::new();
    let odt = "users/alice/.gbdrive/notes.odt";
    store.seed(BOT, odt, b"odt-bytes".to_vec(), "application/vnd.oasis.opendocument.text");
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: odt.to_string(),
        })
        .await
        .expect("record the Drive source");

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>edit</p>",
                overwrite: false,
                requested: None,
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error) => {
            // #3269 — a legacy document key is a typed format refusal, not the
            // generic "not representable": the editor can say what the file is.
            assert_eq!(error.code(), "doc_format_odt");
            assert_eq!(error.status(), axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE);
            assert_eq!(error.body()["detected_format"].as_str(), Some("odt"));
            assert_eq!(error.body()["target"]["path"].as_str(), Some(odt));
        }
        Ok(_) => panic!("only .docx/.html carry an in-place edit"),
    }
    assert_eq!(
        store.bytes(BOT, odt).expect("the source"),
        b"odt-bytes".to_vec(),
        "the source must be untouched"
    );
    assert!(
        !store
            .log()
            .iter()
            .any(|event| event.starts_with("write:") && event.contains(odt)),
        "a refused save must not emit a write event for the source"
    );
}

/// #3269 — the gate reads the bytes, not the key: a `.docx` object that holds
/// an ODT package is refused as ODT and never patched or replaced.
#[tokio::test]
async fn a_docx_key_with_odt_bytes_is_refused_by_magic_and_kept() {
    let store = MemoryStore::new();
    let odt = odt_package();
    store.seed(BOT, SOURCE, odt.clone(), DOCX_CONTENT_TYPE);
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .expect("record the Drive source");
    let events_before = store.log();

    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>edit</p>",
                overwrite: true,
                requested: None,
                ..Default::default()
            },
        )
        .await;
    match refused {
        Err(error) => {
            assert_eq!(error.code(), "doc_format_odt");
            assert_eq!(error.status(), axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE);
            assert_eq!(error.body()["extension"].as_str(), Some("docx"));
            assert_eq!(error.body()["target"]["path"].as_str(), Some(SOURCE));
        }
        Ok(_) => panic!("an ODT package under a .docx key must be refused"),
    }
    assert_eq!(store.bytes(BOT, SOURCE), Some(odt), "the object must be untouched");
    assert_eq!(
        store.log(),
        events_before,
        "a refusal must add no write and no revoke event"
    );
}

/// #3269 — a legacy binary `.doc` key is named as such in the refusal.
#[tokio::test]
async fn a_legacy_doc_key_is_refused_with_the_unsupported_format_code() {
    let store = MemoryStore::new();
    let doc = "users/alice/.gbdrive/letter.doc";
    let doc_bytes = vec![0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3, 4];
    store.seed(BOT, doc, doc_bytes.clone(), "application/msword");
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: doc.to_string(),
        })
        .await
        .expect("record the Drive source");

    match save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: "<p>edit</p>",
                overwrite: false,
                requested: None,
                ..Default::default()
            },
        )
        .await
    {
        Err(error) => {
            assert_eq!(error.code(), "doc_format_unsupported");
            assert_eq!(error.status(), axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE);
            assert_eq!(error.body()["detected_format"].as_str(), Some("doc"));
        }
        Ok(_) => panic!("legacy .doc has no in-place write"),
    }
    assert_eq!(
        store.bytes(BOT, doc).expect("the source"),
        doc_bytes,
        "the source must be untouched"
    );
}

#[tokio::test]
async fn hyperlink_and_formatting_run_crossings_report_model_only_and_keep_source()
-> Result<(), String> {
    let cases = [
        (
            "hyperlink",
            r#"<w:p><w:r><w:t>AB</w:t></w:r><w:hyperlink r:id="rId4"><w:r><w:t>CD</w:t></w:r></w:hyperlink></w:p>"#,
            "<p>AZh1D</p>",
        ),
        (
            "runs",
            r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>AB</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>CD</w:t></w:r></w:p>"#,
            "<p><strong>AZruns1</strong><em>D</em></p>",
        ),
    ];
    for (label, body, html) in cases {
        let original = docx_with_document(body)?;
        let store = seeded_source(original.clone());
        let policy = RecordingPolicy::new(&store);
        let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
        let source = DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        };
        save_back
            .bind(&source)
            .await
            .map_err(|error| format!("{label} bind: {error}"))?;
        let request = SaveBackRequest { content: html, ..Default::default() };
        let error = save_back
            .plan(&policy, &request)
            .await
            .err()
            .ok_or_else(|| format!("{label} crossing must be refused"))?;
        assert_eq!(error.code(), "doc_save_fidelity_refused", "{label}");
        assert_eq!(error.status(), axum::http::StatusCode::UNPROCESSABLE_ENTITY, "{label}");
        assert_eq!(
            error.body()["docx_patch"]["warnings"][0]["code"].as_str(),
            Some("unpatchable_paragraph"),
            "{label}: {}",
            error.body()
        );
        let report = DriveSaveReport {
            path: format!("users/alice/docs/{DOC}.html"),
            version: 2, previous_version: 1, size: html.len() as u64,
            overwrote: true, docx: None,
        };
        let mut response = DocsSaveResponse {
            id: DOC.to_string(),
            success: true,
            ..DocsSaveResponse::default()
        };
        describe_unwritten_source(&mut response, BOT, &report, &error);
        assert_eq!(response.fidelity.as_deref(), Some("model_only"), "{label}");
        assert_eq!(response.fidelity_reason.as_deref(), Some("doc_save_fidelity_refused"), "{label}");
        assert_eq!(response.untouched_source.as_ref().map(|t| t.path.as_str()), Some(SOURCE), "{label}");
        assert_eq!(
            store.bytes(BOT, SOURCE).as_deref(),
            Some(original.as_slice()),
            "{label} source bytes must stay unchanged"
        );
        assert!(
            !store.log().iter().any(|event| event == &format!("write:{BOT}/{SOURCE}")),
            "{label} must not write the source"
        );
    }
    Ok(())
}
