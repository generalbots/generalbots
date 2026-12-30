//! Behavioral DOCX package tests for #4258 using independently authored
//! synthetic fixtures under `tests/fixtures/4258`.

use std::io::{Cursor, Read};

use super::*;

const GOOD: &[u8] = include_bytes!("../../tests/fixtures/4258/sections_three_sections.docx");
const BAD_FOOTER_SWAP: &[u8] =
    include_bytes!("../../tests/fixtures/4258/sections_footer_swap_negative.docx");
const SHAPES: &[u8] = include_bytes!("../../tests/fixtures/4258/shapes_ten_textboxes.docx");

fn zip_part(bytes: &[u8], name: &str) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec()))
        .map_err(|error| format!("open zip: {error}"))?;
    let mut entry = archive
        .by_name(name)
        .map_err(|error| format!("read {name}: {error}"))?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|error| format!("decode {name}: {error}"))?;
    Ok(text)
}

fn rewrite_part(original: &[u8], part: &str, replacement: &str) -> Result<Vec<u8>, String> {
    crate::package_zip::rewrite_package(original, &[part], |name, _content| {
        if name == part {
            Ok(Some(replacement.as_bytes().to_vec()))
        } else {
            Ok(None)
        }
    })
}

#[test]
fn three_section_fixture_preserves_sequence_inheritance_and_complete_metrics() -> Result<(), String> {
    let sections =
        validate_sections_in_package(GOOD).map_err(|errors| errors.join("; "))?;
    assert_eq!(sections.len(), 3, "three-section fixture keeps every section");
    assert_eq!(sections[0].index, 0);
    assert_eq!(
        sections[0].headers,
        vec![
            HeaderFooterRef {
                reference_type: "default".to_string(),
                rel_id: "rIdH1".to_string()
            },
            HeaderFooterRef {
                reference_type: "first".to_string(),
                rel_id: "rIdH2".to_string()
            }
        ],
        "first/default header references keep document order"
    );
    assert_eq!(sections[0].footers.len(), 1);
    assert_eq!(sections[0].footers[0].rel_id, "rIdF1");
    assert!(sections[0].title_page);
    assert_eq!(sections[0].page_format.as_deref(), Some("lowerRoman"));
    assert_eq!(sections[0].page_start.as_deref(), Some("1"));
    assert_eq!(sections[0].page_width.as_deref(), Some("12240"));
    assert_eq!(sections[0].page_height.as_deref(), Some("15840"));
    assert!(sections[0].margins.as_deref().unwrap_or_default().contains("1440"));

    assert_eq!(sections[1].headers.len(), 2);
    assert_eq!(sections[1].headers[0].reference_type, "default");
    assert_eq!(sections[1].headers[0].rel_id, "rIdH3");
    assert_eq!(sections[1].headers[1].reference_type, "even");
    assert_eq!(sections[1].headers[1].rel_id, "rIdH4");
    assert_eq!(sections[1].footers.len(), 2);
    assert_eq!(sections[1].footers[0].rel_id, "rIdF2");
    assert_eq!(sections[1].footers[1].rel_id, "rIdF3");
    assert_eq!(sections[1].orientation.as_deref(), Some("landscape"));
    assert!(sections[1].raw_xml.contains(r#"w:orient="landscape""#));
    assert_eq!(sections[1].page_format.as_deref(), Some("decimal"));
    assert_eq!(sections[1].page_start.as_deref(), Some("1"));

    assert_eq!(sections[2].headers.len(), 1);
    assert_eq!(sections[2].headers[0].rel_id, "rIdH5");
    assert!(
        sections[2].footers.is_empty(),
        "omitted footer references encode inheritance instead of being synthesized"
    );

    let doc_xml = zip_part(GOOD, "word/document.xml")?;
    assert_eq!(
        doc_xml.matches("<w:numPr>").count(),
        3,
        "fixture references all three numbered lists"
    );
    assert_eq!(
        doc_xml.matches("<wp:anchor").count(),
        2,
        "fixture carries the floating image and textbox anchors"
    );
    assert!(doc_xml.contains("Identical phrase"));
    let doc_rels = zip_part(GOOD, "word/_rels/document.xml.rels")?;
    let ranged = section_page_ranges(&doc_xml);
    assert_eq!(
        ranged
            .iter()
            .map(|range| (range.first_page, range.last_page))
            .collect::<Vec<_>>(),
        vec![(1, 2), (3, 4), (5, 6)]
    );
    assert!(
        even_and_odd_headers_enabled(&zip_part(GOOD, "word/settings.xml")?),
        "evenAndOddHeaders is read from settings.xml"
    );

    let bindings = effective_header_footer_bindings(&doc_xml, Some(doc_rels.as_str()));
    let find = |section: usize, kind: &str, variant: &str| {
        bindings
            .iter()
            .find(|binding| {
                binding.section == section && binding.kind == kind && binding.variant == variant
            })
            .map(|binding| binding.target.clone())
    };
    assert_eq!(
        find(2, "footer", "default").as_deref(),
        Some("word/footer2.xml"),
        "appendix inherits the body default footer"
    );
    assert_eq!(
        find(2, "footer", "even").as_deref(),
        Some("word/footer3.xml"),
        "appendix keeps the inherited even footer"
    );
    assert_eq!(
        find(2, "header", "first").as_deref(),
        Some("word/header2.xml"),
        "first-page header inheritance stays effective even when omitted"
    );
    Ok(())
}

#[test]
fn noop_body_edit_stays_faithful_and_wrong_but_valid_footer_swap_fails_with_section_and_pages(
) -> Result<(), String> {
    assert!(
        validate_package_fidelity(GOOD, GOOD).is_ok(),
        "identical package passes package fidelity"
    );

    let original_doc = zip_part(GOOD, "word/document.xml")?;
    let edited_doc = original_doc.replace(
        "Landscape body starts here.",
        "Landscape body starts here!",
    );
    assert_ne!(original_doc, edited_doc, "fixture contains the edited token");
    let edited = rewrite_part(GOOD, "word/document.xml", &edited_doc)?;
    assert!(
        validate_package_fidelity(GOOD, &edited).is_ok(),
        "single body-token edit outside headers leaves sections intact"
    );

    assert!(
        validate_sections_in_package(BAD_FOOTER_SWAP).is_ok(),
        "the substituted footer is wrong but structurally valid: existing ftr part and footer relationship"
    );
    let errors = match validate_package_fidelity(GOOD, BAD_FOOTER_SWAP) {
        Ok(()) => return Err("wrong-but-valid footer substitution was accepted".to_string()),
        Err(errors) => errors,
    };
    let joined = errors.join("\n");
    assert!(
        joined.contains("section 2 footer default binding changed")
            && joined.contains("footer2.xml")
            && joined.contains("footer3.xml")
            && joined.contains("pages 3-4"),
        "negative footer swap must name section 2 and pages 3-4: {joined}"
    );
    assert!(
        joined.contains("section 3 footer default binding changed")
            && joined.contains("pages 5-6"),
        "inherited footer impact on section 3 must be named: {joined}"
    );

    let rels = zip_part(GOOD, "word/_rels/document.xml.rels")?;
    let broken_rels = rels.replace("Target=\"footer3.xml\"", "Target=\"footer9.xml\"");
    let broken = rewrite_part(GOOD, "word/_rels/document.xml.rels", &broken_rels)?;
    let errors = match validate_package_fidelity(GOOD, &broken) {
        Ok(()) => return Err("missing footer part was accepted".to_string()),
        Err(errors) => errors,
    };
    let joined = errors.join("\n");
    assert!(
        joined.contains("targets missing part word/footer9.xml")
            && joined.contains("section 2")
            && joined.contains("pages 3-4"),
        "missing footer target reports section and pages: {joined}"
    );
    Ok(())
}

#[test]
fn list_restart_overrides_are_scoped_to_their_num_and_override() -> Result<(), String> {
    let numbering = zip_part(GOOD, "word/numbering.xml")?;
    let restarts = list_restarts_from_numbering(&numbering);
    assert_eq!(restarts.len(), 3, "one entry per w:num in document order");
    assert_eq!(restarts[0].num_id, "1");
    assert_eq!(restarts[0].abstract_id.as_deref(), Some("10"));
    assert!(restarts[0].level_overrides.is_empty());

    assert_eq!(restarts[1].num_id, "2");
    assert_eq!(restarts[1].abstract_id.as_deref(), Some("10"));
    assert_eq!(restarts[1].level_overrides.len(), 2);
    assert!(
        restarts[1].level_overrides[0].contains("startOverride")
            && restarts[1].level_overrides[0].contains("w:val=\"1\""),
        "explicit restart is scoped to num 2: {:?}",
        restarts[1].level_overrides
    );
    assert!(
        restarts[1].level_overrides[1].contains("lowerLetter")
            && restarts[1].level_overrides[1].contains("w:ilvl=\"1\""),
        "embedded level override stays in its own override: {:?}",
        restarts[1].level_overrides
    );
    assert_eq!(restarts[2].num_id, "3");
    assert_eq!(restarts[2].abstract_id.as_deref(), Some("11"));
    assert!(
        restarts[2].level_overrides.is_empty(),
        "levels from a following abstract definition must not leak: {:?}",
        restarts[2].level_overrides
    );

    let changed_start = numbering.replace(
        "<w:startOverride w:val=\"1\"/>",
        "<w:startOverride w:val=\"2\"/>",
    );
    assert_ne!(numbering, changed_start);
    let changed = rewrite_part(GOOD, "word/numbering.xml", &changed_start)?;
    let errors = match validate_package_fidelity(GOOD, &changed) {
        Ok(()) => return Err("changed list restart was accepted".to_string()),
        Err(errors) => errors,
    };
    assert!(
        errors
            .iter()
            .any(|error| error.contains("word/numbering.xml changed (list restarts)")),
        "changed override must fail package fidelity: {errors:?}"
    );

    let harmless = numbering.replace(
        "<w:lvlText w:val=\"%2)\"/>",
        "<w:lvlText w:val=\"%2:\"/>",
    );
    assert_ne!(numbering, harmless);
    let changed = rewrite_part(GOOD, "word/numbering.xml", &harmless)?;
    let errors = match validate_package_fidelity(GOOD, &changed) {
        Ok(()) => return Err("non-restart numbering edit was accepted".to_string()),
        Err(errors) => errors,
    };
    assert!(
        errors
            .iter()
            .any(|error| error.contains("word/numbering.xml changed (numbering overrides)")),
        "same-restart numbering drift must still fail: {errors:?}"
    );
    Ok(())
}

#[test]
fn floating_objects_are_counted_once_across_compatibility_fallbacks() -> Result<(), String> {
    let shapes = zip_part(SHAPES, "word/document.xml")?;
    assert!(shapes.contains("<wp:anchor"));
    assert!(shapes.contains("<wp:wrapSquare"));
    assert!(shapes.contains("<a:blip"));
    let raw_textboxes = shapes.matches("<w:txbxContent").count();
    assert_eq!(
        raw_textboxes, 18,
        "fixture carries choice and fallback textbox markup"
    );
    assert_eq!(
        crate::docx_fidelity::count_logical_floating_objects(&shapes),
        10,
        "fallback markup is not a second rendered shape"
    );
    assert_eq!(
        crate::docx_fidelity::fingerprint_document(&shapes).logical_floating_objects,
        10
    );

    let nested = concat!(
        r#"<w:p><w:r><w:drawing><wps:txbx><w:txbxContent>"#,
        r#"<w:p><w:r><w:t>Box one</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Box two</w:t></w:r></w:p>"#,
        r#"</w:txbxContent></wps:txbx></w:drawing></w:r></w:p>"#
    );
    assert_eq!(
        crate::docx_fidelity::count_logical_floating_objects(nested),
        1,
        "two text boxes nested in one drawing are one logical drawing object"
    );
    let fallback_only = concat!(
        r#"<mc:AlternateContent><mc:Choice Requires="wps"><w:drawing/></mc:Choice>"#,
        r#"<mc:Fallback><w:pict><v:shape><v:textbox><w:txbxContent>"#,
        r#"<w:p><w:r><w:t>Fallback</w:t></w:r></w:p></w:txbxContent></v:textbox>"#,
        r#"</v:shape></w:pict></mc:Fallback></mc:AlternateContent>"#
    );
    assert_eq!(
        crate::docx_fidelity::count_logical_floating_objects(fallback_only),
        1,
        "fallback branch content is ignored after compatibility selection"
    );
    assert_eq!(
        crate::docx_fidelity::count_logical_floating_objects(
            r#"<w:p><w:r><w:t>No shapes</w:t></w:r></w:p>"#
        ),
        0
    );
    Ok(())
}

#[test]
fn stored_package_refuses_global_header_footer_zone_without_rewriting_sections() -> Result<(), String> {
    let html = concat!(
        r#"<div class="docs-header-zone">Single global header</div>"#,
        "<p>Body text</p>"
    );
    let outcome = crate::docx_patch::patch_docx_with_content(GOOD, &[], html)
        .map_err(|error| error.code().to_string())?;
    assert!(outcome.report.is_refused(), "global header zone must refuse a stored multi-section package");
    assert!(outcome.bytes.is_none(), "original bytes stay untouched");
    assert!(
        outcome
            .report
            .warning_codes()
            .contains("docx_preservation_conflict"),
        "refusal is typed as PreservationConflict: {:?}",
        outcome.report.warnings
    );
    match outcome.report.warnings.first() {
        Some(crate::docx_patch::DocxPatchWarning::PreservationConflict { detail }) => assert!(
            detail.contains("header/footer zones cannot be applied to a stored package"),
            "detail explains why the global zone is refused: {detail}"
        ),
        other => return Err(format!("unexpected warning: {other:?}")),
    }
    Ok(())
}

/// #4683 — exercise the real patcher and a fresh reader. The existing footer
/// swap fixture proves that valid relationship targets alone are insufficient.
#[test]
fn d05_body_edit_reopens_with_all_section_bindings() -> Result<(), String> {
    const DOC: &str = "word/document.xml";
    let before = zip_part(GOOD, DOC)?;
    let opened = crate::ooxml::load_docx_preserving(GOOD)?;
    let from = "Landscape body starts here.";
    let to = "Landscape body starts here!";
    assert_eq!(opened.html.matches(from).count(), 1);
    let edited = opened.html.replacen(from, to, 1);
    let model = crate::storage_core::html_to_paragraphs(&edited);
    let patch = crate::docx_patch::patch_docx_with_content(GOOD, &model, &edited)
        .map_err(|error| error.code().to_string())?;
    let saved = patch
        .bytes
        .ok_or_else(|| format!("{:?}", patch.report.warnings))?;
    assert_eq!(patch.report.re_emitted, 1);
    let reopened = crate::ooxml::load_docx_preserving(&saved)?;
    assert_eq!(
        crate::storage_core::html_to_paragraphs(&reopened.html),
        model
    );
    let after = zip_part(&saved, DOC)?;
    assert_eq!(after, before.replacen(from, to, 1));
    let sections = |bytes: &[u8]| validate_sections_in_package(bytes).map_err(|e| e.join("; "));
    assert_eq!(sections(&saved)?, sections(GOOD)?);
    validate_package_fidelity(GOOD, &saved).map_err(|e| e.join("; "))?;
    let mut source = read_parts(GOOD)?;
    let mut output = read_parts(&saved)?;
    source.remove(DOC);
    output.remove(DOC);
    assert_eq!(source, output);
    Ok(())
}

#[test]
fn d05_rejects_reference_changes_even_at_constant_counts() -> Result<(), String> {
    use crate::docx_fidelity::docx_fidelity_4257_support::{companion_parts, package, COMPANION_DOC};

    let rels = "word/_rels/document.xml.rels";
    let old = zip_part(GOOD, rels)?;
    let redirected = old.replacen("Target=\"numbering.xml\"", "Target=\"styles.xml\"", 1);
    assert_ne!(old, redirected);
    let bad = rewrite_part(GOOD, rels, &redirected)?;
    assert!(validate_package_fidelity(GOOD, &bad).is_err());

    let original = package(&companion_parts())?;
    validate_package_fidelity(&original, &original).map_err(|e| e.join("; "))?;
    for (needle, replacement) in [
        (
            "<w:bookmarkEnd w:id=\"1\"/>",
            "<w:bookmarkEnd w:id=\"999\"/>",
        ),
        ("> REF ", "> PAGEREF "),
    ] {
        let changed = COMPANION_DOC.replacen(needle, replacement, 1);
        assert_ne!(changed, COMPANION_DOC);
        let bad = rewrite_part(&original, "word/document.xml", &changed)?;
        assert!(
            validate_package_fidelity(&original, &bad).is_err(),
            "{needle}"
        );
    }
    Ok(())
}
