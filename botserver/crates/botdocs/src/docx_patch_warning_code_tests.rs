//! #4685 — every typed DOCX patch refusal has one stable machine code that
//! travels in the save response and export headers. The offline UI parity test
//! (`botui/ui/suite/tests/issue_4685_docx_table_save_offline.js`) asserts the
//! same set is mapped to catalogue keys in every locale.

use super::*;

fn expected_code(warning: &DocxPatchWarning) -> &'static str {
    match warning {
        DocxPatchWarning::ParagraphCountDrift { .. } => "paragraph_count_drift",
        DocxPatchWarning::UnpatchableParagraph { .. } => "unpatchable_paragraph",
        DocxPatchWarning::PackageUnreadable { .. } => "package_unreadable",
        DocxPatchWarning::TableStyleChange { .. } => "table_style_change",
        DocxPatchWarning::TableStructureChange { .. } => "table_structure_change",
        DocxPatchWarning::SourceReadFailed { .. } => "docx_source_read_failed",
        DocxPatchWarning::SourceMissing { .. } => "docx_source_missing",
        DocxPatchWarning::PreservationConflict { .. } => "docx_preservation_conflict",
    }
}

#[test]
fn every_warning_variant_has_one_code_and_serializes_under_it() {
    let warnings = [
        DocxPatchWarning::ParagraphCountDrift {
            source: 2,
            model: 1,
        },
        DocxPatchWarning::UnpatchableParagraph { paragraph: 3 },
        DocxPatchWarning::PackageUnreadable {
            detail: "docx_archive_unreadable".to_string(),
        },
        DocxPatchWarning::TableStyleChange { table: 0 },
        DocxPatchWarning::TableStructureChange { table: 1 },
        DocxPatchWarning::SourceReadFailed {
            detail: "stored package read failed".to_string(),
        },
        DocxPatchWarning::SourceMissing {
            detail: "stored package missing".to_string(),
        },
        DocxPatchWarning::PreservationConflict {
            detail: "detached comment anchor".to_string(),
        },
    ];
    for warning in &warnings {
        let expected = expected_code(warning);
        assert_eq!(warning.code(), expected);
        let serialized = serde_json::to_value(warning).expect("a warning serializes");
        assert_eq!(
            serialized["code"], expected,
            "the response warning code matches the typed code: {serialized}"
        );
    }

    let codes: Vec<&str> = warnings.iter().map(DocxPatchWarning::code).collect();
    let report = DocxPatchReport {
        preserved: 0,
        re_emitted: 0,
        warnings: warnings.to_vec(),
        unsupported_display: Vec::new(),
    };
    assert_eq!(report.warning_codes(), codes.join(","));
    assert!(report.is_refused());
}
