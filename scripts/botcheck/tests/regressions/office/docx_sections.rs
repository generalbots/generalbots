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
    let source = read("botserver/crates/botdocs/src/docx_fidelity/source_parse.rs");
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

#[test]
fn behavioral_fixtures_and_tests_cover_sections_numbering_floats_and_render() {
    let root = root();
    let fixture_dir = root.join("botserver/crates/botdocs/tests/fixtures/4258");
    for name in [
        "sections_three_sections.docx",
        "sections_footer_swap_negative.docx",
        "shapes_ten_textboxes.docx",
        "render_product_first_render.json",
        "render_word_saved.json",
        "render_tolerances.json",
        "manifest.json",
    ] {
        let path = fixture_dir.join(name);
        let bytes = fs::read(&path)
            .unwrap_or_else(|error| panic!("missing fixture {}: {error}", path.display()));
        assert!(!bytes.is_empty(), "fixture {name} must not be empty");
        if name.ends_with(".docx") {
            assert_eq!(&bytes[..2], b"PK", "fixture {name} must be a DOCX zip package");
        }
    }
    let fixture_manifest = read("botserver/crates/botdocs/tests/fixtures/4258/manifest.json");
    assert!(
        fixture_manifest.contains("Independently authored synthetic equivalents"),
        "fixtures must document synthetic provenance"
    );
    assert!(
        fixture_manifest.contains("PageSpecificHeadFoot.docx")
            && fixture_manifest.contains("shapes-with-text.docx"),
        "reference fixtures must be listed as not vendored"
    );

    let sections = read("botserver/crates/botdocs/src/docx_fidelity/sections.rs");
    assert!(
        sections.contains("#[path = \"sections_tests.rs\"]")
            && sections.contains("mod tests;"),
        "sections behavioral tests must be active"
    );
    let section_tests = read("botserver/crates/botdocs/src/docx_fidelity/sections_tests.rs");
    for marker in [
        "fn section_summaries_preserve_reference_order_inheritance_and_page_metrics",
        "fn section_page_ranges_follow_page_breaks_section_breaks_and_last_rendered_breaks",
        "fn validate_section_relationships_reports_section_and_page_numbers",
        "fn wrong_but_valid_footer_substitution_reports_affected_section_and_pages",
        "fn compare_section_summaries_rejects_orphan_breaks_resets_and_variant_drift",
    ] {
        assert!(section_tests.contains(marker), "missing sections behavioral test: {marker}");
    }

    let package = read("botserver/crates/botdocs/src/docx_fidelity/package.rs");
    assert!(
        package.contains("#[path = \"package_tests.rs\"]"),
        "package behavioral tests must be active"
    );
    let package_tests = read("botserver/crates/botdocs/src/docx_fidelity/package_tests.rs");
    for marker in [
        "include_bytes!(\"../../tests/fixtures/4258/sections_three_sections.docx\")",
        "include_bytes!(\"../../tests/fixtures/4258/sections_footer_swap_negative.docx\")",
        "include_bytes!(\"../../tests/fixtures/4258/shapes_ten_textboxes.docx\")",
        "fn three_section_fixture_preserves_sequence_inheritance_and_complete_metrics",
        "fn noop_body_edit_stays_faithful_and_wrong_but_valid_footer_swap_fails_with_section_and_pages",
        "fn list_restart_overrides_are_scoped_to_their_num_and_override",
        "fn floating_objects_are_counted_once_across_compatibility_fallbacks",
        "fn stored_package_refuses_global_header_footer_zone_without_rewriting_sections",
    ] {
        assert!(package_tests.contains(marker), "missing package behavioral test: {marker}");
    }

    let render = read("botserver/crates/botdocs/src/docx_render_compare.rs");
    for marker in [
        "PRODUCT_RENDER_SOURCE",
        "WORD_RENDER_SOURCE",
        "pub struct RenderObservation",
        "pub struct RenderTolerances",
        "pub use eval::compare_render_observations;",
        "predeclared",
    ] {
        assert!(render.contains(marker), "render comparison marker missing: {marker}");
    }
    let render_eval = read("botserver/crates/botdocs/src/docx_render_compare_eval.rs");
    for marker in [
        "pub fn compare_render_observations",
        "missing page",
        "missing object",
        "missing its label",
        "approved antialias mask",
    ] {
        assert!(render_eval.contains(marker), "render comparison eval marker missing: {marker}");
    }
    let lib = read("botserver/crates/botdocs/src/lib.rs");
    assert!(lib.contains("pub mod docx_render_compare;"), "render comparison module must be wired");
    let render_tests = read("botserver/crates/botdocs/src/docx_render_compare_tests.rs");
    for marker in [
        "fn render_comparison_passes_within_tolerances_and_masks_only_antialias",
        "fn render_comparison_fails_on_missing_page_object_label_clipping_and_bounds",
        "fn render_comparison_rejects_beyond_antialias_and_unseparated_sources",
    ] {
        assert!(render_tests.contains(marker), "missing render comparison test: {marker}");
    }
}

#[test]
fn wrong_but_valid_footer_substitution_is_wired_into_4247_diagnostics() {
    let docx_sections = read("scripts/botcheck/src/bin/office_fidelity/docx_sections.rs");
    for marker in [
        "pub fn compare_header_footer_bindings",
        "affects every page in section",
        "pages {first_page}-{last_page}",
        "relationship changed",
    ] {
        assert!(docx_sections.contains(marker), "#4247 section binding diagnostic missing: {marker}");
    }
    let package = read("scripts/botcheck/src/bin/office_fidelity/package.rs");
    assert!(
        package.contains("compare_header_footer_bindings(before, after, &mut deltas)"),
        "#4247 package comparison must call section binding comparison"
    );
    let mod_rs = read("scripts/botcheck/src/bin/office_fidelity/mod.rs");
    assert!(mod_rs.contains("pub mod docx_sections;"), "docx_sections module must be wired");
    let manifest = read("botsampledocs/manifest.json");
    for marker in [
        "NEG-DOCX-SWAPPED-FOOTER",
        "\"category\": \"footer\"",
        "\"must_include\": [\"section 2\", \"pages 3-4\"",
        "sections_three_sections.docx",
    ] {
        assert!(manifest.contains(marker), "negative footer control marker missing: {marker}");
    }
    let certify = read("scripts/botcheck/src/bin/office_fidelity/certify.rs");
    assert!(
        certify.contains("\"NEG-DOCX-SWAPPED-FOOTER\""),
        "negative footer control must be required by the #4247 certifier"
    );
}
