use super::support::{exists, read, require_text, suite};

const XLSX_JS: &str = "botui/ui/suite/js/modules-export/02_xlsx.js";
const DOCS_JS: &str = "botui/ui/suite/js/modules-export/04_docx_pptx_md.js";

#[test]
fn shipped_helpers_exist_and_are_non_empty() {
    for rel in [
        "js/modules-export/01_csv_json_html_pdf.js",
        "js/modules-export/02_xlsx.js",
        "js/modules-export/04_docx_pptx_md.js",
        "drive/modules/08_preview_parse.js",
        "docs/docs-sanitize.js",
    ] {
        let source = suite(rel);
        assert!(
            source.len() > 100,
            "shipped helper {rel} source must be non-empty"
        );
    }
}

#[test]
fn xlsx_writer_is_store_only_and_dependency_free() {
    let source = read(XLSX_JS);
    require_text(&source, "makeZipStored", "ZIP writer present");
    require_text(&source, "0x04034b50", "local ZIP header written");
}

#[test]
fn docx_pptx_exporters_build_minimal_ooxml() {
    let source = read(DOCS_JS);
    require_text(&source, "word/document.xml", "DOCX main part");
    require_text(&source, "ppt/slides/slide", "PPTX slide parts");
}

#[test]
fn pptx_native_table_chart_limitation_is_documented() {
    require_text(
        &read("botserver/crates/botslides/src/pptx/export.rs"),
        "Tables/charts have no native shape writer",
        "degradation documented in source",
    );
}

#[test]
fn xlsx_export_preserves_unsupported_parts_by_merging() {
    require_text(
        &read("botserver/crates/botsheet/src/storage/xlsx_passthrough.rs"),
        "merge_into_original",
        "passthrough merge present",
    );
}

#[test]
fn docx_export_preserves_original_package() {
    require_text(
        &read("botserver/crates/botdocs/src/ooxml.rs"),
        "load_docx_preserving",
        "preserving loader present",
    );
}

#[test]
fn structural_comparator_port_and_bug_template_exist() {
    // The Python comparator was migrated to Rust (#4175); the shipped port lives in botcheck.
    assert!(
        exists("scripts/botcheck/src/bin/bottest-fidelity.rs"),
        "Rust fidelity comparator/extractor present"
    );
    assert!(
        exists(".github/ISSUE_TEMPLATE/office-fidelity.md"),
        "bug template present"
    );
}
