//! #4258 — DOCX section pagination, linked headers, list restarts and
//! floating-anchor fidelity source contracts. Runtime DOCX behavior is covered
//! by the botdocs crate's own files; this botcheck guards the wiring that keeps
//! package-level preservation active on every patch.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap_or_else(|error| panic!("read {path}: {error}"))
}

#[test]
fn patch_finish_validates_the_whole_package_not_only_document_xml() {
    let finish = read("botserver/crates/botdocs/src/docx_patch/finish.rs");
    for marker in [
        "validate_document_preservation",
        "validate_package_fidelity(original, &bytes)",
        "DocxPatchWarning::PreservationConflict",
        "bytes: None",
    ] {
        assert!(finish.contains(marker), "package fidelity wiring missing: {marker}");
    }
    let mod_rs = read("botserver/crates/botdocs/src/docx_patch/mod.rs");
    assert!(mod_rs.contains("mod finish;"), "finish module must be active");
    assert!(
        mod_rs.contains("header/footer zones cannot be applied to a stored package"),
        "global header/footer zone must not overwrite a multi-section package"
    );
    assert!(
        mod_rs.contains("validate_document_preservation(xml, &result)"),
        "pure XML patch path must also enforce structural preservation"
    );
}

#[test]
fn section_summaries_preserve_inheritance_and_complete_page_metrics() {
    let sections = read("botserver/crates/botdocs/src/docx_fidelity/sections.rs");
    for marker in [
        "pub struct HeaderFooterRef",
        "reference_type",
        "rel_id",
        "headerReference",
        "footerReference",
        "titlePg",
        "pgNumType",
        "pgSz",
        "pgMar",
        "cols",
        "page_numbering",
        "page_size_xml",
        "columns_xml",
        "raw_xml",
        "validate_section_relationships",
        "affects every page in section",
        "points at relationship type",
        "targets missing part",
        "section properties changed",
    ] {
        assert!(sections.contains(marker), "section preservation marker missing: {marker}");
    }
    let package = read("botserver/crates/botdocs/src/docx_fidelity/package.rs");
    for marker in [
        "validate_package_fidelity",
        "validate_sections_in_package",
        "section_summaries_from_document",
        "compare_section_summaries",
        "evenAndOddHeaders",
        "word/_rels/document.xml.rels changed",
        "word/settings.xml removed",
        "word/numbering.xml changed (list restarts)",
    ] {
        assert!(package.contains(marker), "package fidelity marker missing: {marker}");
    }
}

#[test]
fn list_restart_overrides_are_scoped_to_their_num_and_override() {
    let package = read("botserver/crates/botdocs/src/docx_fidelity/package.rs");
    for marker in [
        "pub fn list_restarts_from_numbering",
        "abstract_id",
        "level_overrides",
        "override_depth",
        "lvlOverride",
        "startOverride",
        "override_depth = 0",
        "override_text.clear()",
        "even_and_odd_headers_enabled",
    ] {
        assert!(package.contains(marker), "numbering restart marker missing: {marker}");
    }
}

#[test]
fn floating_objects_are_counted_once_across_compatibility_fallbacks() {
    let fingerprint = read("botserver/crates/botdocs/src/docx_fidelity/fingerprint.rs");
    for marker in [
        "pub fn count_logical_floating_objects",
        "fallback_depth",
        "container_depth",
        "\"drawing\" | \"pict\" | \"object\"",
        "txbxContent",
        "floating_geometry",
        "mask_t_text",
        "paragraph_properties",
        "own_content",
    ] {
        assert!(fingerprint.contains(marker), "floating/paragraph marker missing: {marker}");
    }
    let validate = read("botserver/crates/botdocs/src/docx_fidelity/validate.rs");
    for marker in [
        "paragraph properties changed across body patch",
        "anchor identity changed",
        "crossed the edited text range",
        "moved from offset",
    ] {
        assert!(validate.contains(marker), "anchor offset validation missing: {marker}");
    }
    let source = read("botserver/crates/botdocs/src/docx_fidelity/source.rs");
    assert!(
        source.contains("\"drawing\" | \"pict\" | \"object\""),
        "floating anchors must be tracked as paragraph anchors"
    );
}

#[test]
fn header_footer_zone_extraction_handles_nested_markup_without_global_rewrite() {
    let hf = read("botserver/crates/botdocs/src/storage_docx_hf.rs");
    for marker in [
        "matching_div_end",
        "body HTML without those zones",
        "patched in place (#4258)",
        "extract_page_start",
        "apply_docx_header_footer",
    ] {
        assert!(hf.contains(marker), "header/footer marker missing: {marker}");
    }
    let mod_rs = read("botserver/crates/botdocs/src/docx_fidelity/mod.rs");
    for marker in [
        "count_logical_floating_objects",
        "even_and_odd_headers_enabled",
        "section_summaries_from_document",
        "validate_package_fidelity",
    ] {
        assert!(mod_rs.contains(marker), "public fidelity export missing: {marker}");
    }
}
