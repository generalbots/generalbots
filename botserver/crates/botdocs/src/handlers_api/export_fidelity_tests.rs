//! #3264 — the export must never present a rebuilt package as `preserved`.

use super::*;
use crate::docx_patch::{DocxPatchWarning, DocxPatchReport};

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn unreadable() -> DocxPatchReport {
    DocxPatchReport::refused(DocxPatchWarning::PackageUnreadable {
        detail: "docx_archive_unreadable".to_string(),
    })
}

/// The whole point of #3264: whatever produced the bytes, a rebuild is labelled
/// as one and carries its typed reason — it can never read as `preserved`.
#[test]
fn a_rebuild_is_never_labelled_preserved() {
    let patch = unreadable();
    for fidelity in [DocxFidelity::Degraded, DocxFidelity::Regenerated] {
        let headers = docx_headers(fidelity, &patch, Some("docx_patch_refused"));
        let label = header(&headers, FIDELITY_HEADER).unwrap_or_default();
        assert_ne!(label, "preserved", "a rebuild must not claim fidelity");
        assert_eq!(label, fidelity.as_str());
        assert_eq!(
            header(&headers, REASON_HEADER),
            Some("docx_patch_refused"),
            "the typed reason travels with the rebuild"
        );
        assert_eq!(
            header(&headers, WARNINGS_HEADER),
            Some("package_unreadable"),
            "the patch warning names what stopped the patch"
        );
    }
}

/// A patched package keeps its counts, and a refusal never leaks into the
/// `preserved` label.
#[test]
fn a_preserved_export_keeps_the_label_and_the_counts() {
    let patch = DocxPatchReport {
        preserved: 4,
        re_emitted: 1,
        warnings: Vec::new(),
        unsupported_display: Vec::new(),
    };
    let headers = docx_headers(DocxFidelity::Preserved, &patch, None);
    assert_eq!(header(&headers, FIDELITY_HEADER), Some("preserved"));
    assert_eq!(header(&headers, PRESERVED_HEADER), Some("4"));
    assert_eq!(header(&headers, RE_EMITTED_HEADER), Some("1"));
    assert!(
        header(&headers, REASON_HEADER).is_none(),
        "a preserved package has no refusal reason"
    );
    assert!(header(&headers, WARNINGS_HEADER).is_none());
    assert_eq!(
        header(&headers, axum::http::header::CONTENT_TYPE.as_str()),
        Some(CONTENT_TYPE)
    );
}

/// A no-package export is `regenerated`: the model, not the original file.
#[test]
fn a_fresh_document_is_labelled_regenerated() {
    let headers = docx_headers(
        DocxFidelity::Regenerated,
        &DocxPatchReport::default(),
        None,
    );
    assert_eq!(header(&headers, FIDELITY_HEADER), Some("regenerated"));
}

/// #4255 — a cold source read failure never exports as `preserved`: the
/// delivered copy is labelled `degraded`, names the typed source warning and
/// carries the refusal reason; the stored package is untouched by export.
#[test]
fn a_cold_source_read_failure_export_is_degraded_and_never_preserved() {
    for (warning, expected_code, detail) in [
        (
            DocxPatchWarning::SourceReadFailed {
                detail: "stored package read failed".to_string(),
            },
            "docx_source_read_failed",
            "stored package read failed",
        ),
        (
            DocxPatchWarning::SourceMissing {
                detail: "stored package missing".to_string(),
            },
            "docx_source_missing",
            "stored package missing",
        ),
    ] {
        let patch = DocxPatchReport::refused(warning);
        let headers = docx_headers(
            DocxFidelity::Degraded,
            &patch,
            Some("docx_patch_refused"),
        );
        assert_ne!(
            header(&headers, FIDELITY_HEADER),
            Some("preserved"),
            "a cold refusal must never look preserved"
        );
        assert_eq!(header(&headers, FIDELITY_HEADER), Some("degraded"));
        assert_eq!(
            header(&headers, REASON_HEADER),
            Some("docx_patch_refused")
        );
        assert_eq!(header(&headers, WARNINGS_HEADER), Some(expected_code));
        assert_eq!(patch.warning_codes(), expected_code);
        assert_eq!(patch.warnings.len(), 1);
        assert_eq!(patch.warnings[0].code(), expected_code);
        assert!(
            format!("{:?}", patch.warnings[0]).contains(detail),
            "the typed detail travels with the warning"
        );
    }
}

/// #4210 — a downloaded Word file rebuilt after a refused table edit says
/// `degraded` and names the exact table change; it is never labelled preserved.
#[test]
fn table_refusal_download_headers_name_the_exact_change() {
    for (warning, code) in [
        (
            DocxPatchWarning::TableStyleChange { table: 0 },
            "table_style_change",
        ),
        (
            DocxPatchWarning::TableStructureChange { table: 0 },
            "table_structure_change",
        ),
    ] {
        let patch = DocxPatchReport::refused(warning);
        let headers = docx_headers(
            DocxFidelity::Degraded,
            &patch,
            Some("doc_save_fidelity_refused"),
        );
        assert_eq!(header(&headers, FIDELITY_HEADER), Some("degraded"));
        assert_eq!(
            header(&headers, REASON_HEADER),
            Some("doc_save_fidelity_refused")
        );
        assert_eq!(header(&headers, WARNINGS_HEADER), Some(code));
    }
}
