//! #4792 — an unbound/imported no-op save leaves every stored object and the
//! revision untouched; a genuine edit still saves and patches the DOCX.

use std::sync::Arc;

use botcore::shared::analytics::MetricsCollector;

use super::cold_save_tests::{
    no_revoke, paths, sample_docx, seed_imported_document, FaultDrive,
};
use super::{save_document_with_extras, DocState, DocxPackage, DocxRegenerate};
use crate::storage_save_back::describe_unbound_source;
use crate::types_core::DocsSaveResponse;

const BUCKET: &str = "alice.gbai";
const USER: &str = "alice";
const DOC: &str = "quarterly";

fn state(drive: Arc<FaultDrive>) -> Arc<DocState> {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://unused:unused@127.0.0.1:1/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    let mut state = DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        BUCKET.to_string(),
        Arc::new(MetricsCollector::default()),
    );
    state.skip_public_link_revocation = true;
    Arc::new(state)
}

#[tokio::test]
async fn unbound_imported_noop_keeps_objects_and_version_then_an_edit_patches() {
    let drive = Arc::new(FaultDrive::new());
    let state = state(Arc::clone(&drive));
    let paths = paths();
    let original = sample_docx("Imported report");
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };
    let meta_path = format!(
        "{}/{}.meta.json",
        crate::storage_core::get_user_docs_path(USER),
        DOC
    );
    seed_imported_document(&drive, &paths, "Report", &html, &original, 1);
    crate::storage_core::remove_from_cache(DOC).await;
    drive.clear_writes();
    let before_body = drive.bytes(&paths.body).expect("body");
    let before_meta = drive.bytes(&meta_path).expect("meta");
    let before_fingerprint = drive.bytes(&paths.fingerprint).expect("fingerprint");

    let report = save_document_with_extras(
        &state,
        USER,
        DOC,
        "Report",
        &html,
        None,
        DocxRegenerate::Refuse,
        Some(1),
        no_revoke,
    )
    .await
    .expect("the identical save succeeds as a no-op");
    assert_eq!((report.previous_version, report.version), (1, 1));
    assert!(!report.overwrote, "a no-op is not a replacement");
    assert_eq!(report.size, html.len() as u64);
    match report.docx.as_ref() {
        Some(DocxPackage::Preserved(patch)) => {
            assert!(patch.warnings.is_empty(), "{}", patch.warning_codes());
            assert_eq!(patch.re_emitted, 0);
        }
        other => panic!("expected the stored package preserved, got {other:?}"),
    }
    assert!(
        drive.write_log().is_empty(),
        "a no-op must not write or revoke: {:?}",
        drive.write_log()
    );
    assert_eq!(drive.bytes(&paths.body), Some(before_body));
    assert_eq!(drive.bytes(&meta_path), Some(before_meta));
    assert_eq!(drive.bytes(&paths.package), Some(original.clone()));
    assert_eq!(drive.bytes(&paths.fingerprint), Some(before_fingerprint));

    let mut response = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    describe_unbound_source(&mut response, BUCKET, &report);
    assert!(!response.overwrote);
    assert_eq!(response.previous_version.as_deref(), Some("1"));
    assert_eq!(response.new_version.as_deref(), Some("1"));
    assert_eq!(response.fidelity.as_deref(), Some("preserved"));
    assert_eq!(
        response.target.as_ref().map(|target| target.path.as_str()),
        Some(paths.body.as_str())
    );
    assert!(
        response
            .message
            .as_deref()
            .is_some_and(|message| message.contains("No changes to save")),
        "the response says no changes: {:?}",
        response.message
    );

    // A genuine edit still bumps the revision, writes the Docs copy and
    // patches the stored DOCX package with a fresh fingerprint.
    drive.clear_writes();
    let edited = html.replace("Imported report", "Imported report EDITED");
    assert_ne!(edited, html, "the fixture text must be editable");
    let saved = save_document_with_extras(
        &state,
        USER,
        DOC,
        "Report",
        &edited,
        None,
        DocxRegenerate::Refuse,
        Some(1),
        no_revoke,
    )
    .await
    .expect("the edit saves");
    assert_eq!((saved.previous_version, saved.version), (1, 2));
    assert!(saved.overwrote);
    assert!(matches!(saved.docx, Some(DocxPackage::Preserved(_))));
    let writes = drive.write_log();
    for key in [&paths.body, &meta_path, &paths.package, &paths.fingerprint] {
        assert!(
            writes.iter().any(|written| written == key),
            "the edit must write {key}: {writes:?}"
        );
    }
    let patched = drive.bytes(&paths.package).expect("patched package");
    assert_ne!(patched, original);
    let patched_html = crate::storage_docx::convert_docx_to_html(&patched)
        .expect("the patched package reopens");
    assert!(patched_html.contains("Imported report EDITED"), "{patched_html}");
}
