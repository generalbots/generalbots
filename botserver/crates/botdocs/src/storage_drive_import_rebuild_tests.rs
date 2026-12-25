//! #4210 — an explicit rebuild of an imported DOCX writes a separate
//! `.regenerated.docx` copy and leaves the stored package untouched.

use std::sync::Arc;

use botcore::shared::analytics::MetricsCollector;

use super::cold_save_tests::{
    no_revoke, paths, sample_docx, seed_imported_document, FaultDrive, Paths,
};
use super::{save_document_with_extras, DocState, DocxPackage, DocxRegenerate};
use crate::storage_core::get_user_docs_path;
use crate::storage_save_back::{apply_package_refusal, describe_namespace_target};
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
async fn an_imported_doc_rebuild_writes_a_separate_clean_regenerated_copy() {
    let drive = Arc::new(FaultDrive::new());
    let state = state(Arc::clone(&drive));
    let paths: Paths = paths();
    let original = sample_docx("Only paragraph");
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };
    seed_imported_document(&drive, &paths, "Report", &html, &original, 1);
    crate::storage_core::remove_from_cache(DOC).await;
    drive.clear_writes();

    let edited = "<p>First</p><p>Second</p>";
    let refused = save_document_with_extras(
        &state,
        USER,
        DOC,
        "Report",
        edited,
        None,
        DocxRegenerate::Refuse,
        Some(1),
        no_revoke,
    )
    .await
    .expect("the Docs copy is saved on refusal");
    assert!(matches!(refused.docx, Some(DocxPackage::NotWritten { .. })));
    assert_eq!(drive.bytes(&paths.package), Some(original.clone()));
    let fingerprint_before = drive.bytes(&paths.fingerprint).expect("fingerprint");

    let rebuilt = save_document_with_extras(
        &state,
        USER,
        DOC,
        "Report",
        edited,
        None,
        DocxRegenerate::Allow,
        Some(2),
        no_revoke,
    )
    .await
    .expect("explicit rebuild saves the Docs copy and a copy package");
    let copy_key = format!("{}/{}.regenerated.docx", get_user_docs_path(USER), DOC);
    match rebuilt.docx.as_ref() {
        Some(DocxPackage::Regenerated {
            key,
            source_key,
            reason,
            report,
        }) => {
            assert_eq!(key.as_str(), copy_key.as_str());
            assert_eq!(source_key.as_deref(), Some(paths.package.as_str()));
            assert_eq!(reason.as_deref(), Some("paragraph_count_drift"));
            assert_eq!(report.warning_codes(), "paragraph_count_drift");
        }
        other => panic!("expected a separate Regenerated package, got {other:?}"),
    }
    let copy = drive.bytes(&copy_key).expect("the regenerated copy exists");
    let copy_html = crate::storage_docx::convert_docx_to_html(&copy)
        .expect("the regenerated copy reopens");
    assert!(copy_html.contains("First") && copy_html.contains("Second"), "{copy_html}");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(copy))
        .expect("regenerated copy is a zip");
    for index in 0..archive.len() {
        let name = archive
            .by_index(index)
            .expect("zip entry")
            .name()
            .expect("name")
            .to_string();
        assert!(
            !name.starts_with("word/comments"),
            "regenerated copy must not contain orphan comment part {name}"
        );
    }
    assert_eq!(
        drive.bytes(&paths.package),
        Some(original),
        "the imported stored package must stay byte-identical"
    );
    assert_eq!(
        drive.bytes(&paths.fingerprint),
        Some(fingerprint_before),
        "the source fingerprint must not advance for a regenerated copy"
    );
    let writes = drive.write_log();
    assert!(
        !writes.iter().any(|key| key == &paths.package || key == &paths.fingerprint),
        "no write may target the stored package or fingerprint: {writes:?}"
    );

    let report = crate::storage_drive::DriveSaveReport {
        path: paths.body.clone(),
        version: rebuilt.version,
        previous_version: rebuilt.previous_version,
        size: rebuilt.size,
        overwrote: rebuilt.overwrote,
        docx: rebuilt.docx,
    };
    let mut response = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    describe_namespace_target(&mut response, BUCKET, &report);
    apply_package_refusal(&mut response, BUCKET, &report);
    assert_eq!(response.fidelity.as_deref(), Some("regenerated"));
    let target = response.target.as_ref().expect("the copy is the target");
    assert_eq!(target.path, copy_key);
    assert!(!target.in_place);
    assert!(response.untouched_source.is_none());
    let message = response.message.as_deref().unwrap_or_default();
    assert!(message.contains(&copy_key), "names the rebuilt copy: {message}");
    assert!(message.contains("left untouched"), "names the untouched source: {message}");
}
