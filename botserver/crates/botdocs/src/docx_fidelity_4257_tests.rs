//! #4257 — field, bookmark, note and display-record behavioural tests.
//!
//! Fixtures are independently authored equivalents (not the Apache POI files):
//! `field_codes_companion` models FieldCodes.docx with nested/split/simple/
//! locked/stale fields, bookmarks, hyperlinks, a table footnote and an
//! endnote; `form_footnotes_equivalent` models the form_footnotes.docx contract
//! with exactly 178 field markers, 36 bookmark starts, six tables, ten
//! numbering properties and one real footnote target. `table_footnotes` is
//! covered by the companion's table-cell footnote reference.

use std::collections::BTreeMap;

use super::docx_fidelity_4257_support::*;
use crate::docx_fidelity::anchors::snapshot_bookmarks;
use crate::docx_fidelity::display::{is_local_reference, record_unsupported_display};
use crate::docx_fidelity::fields::{snapshot_fields, FieldKind};
use crate::docx_fidelity::fingerprint::fingerprint_document;
use crate::docx_fidelity::notes::{
    note_references_in_part, parse_note_part, resolve_note_links, validate_note_parts, NoteKind,
};

#[test]
fn companion_field_snapshots_separate_instructions_results_switches_and_locks(
) -> Result<(), String> {
    let fields = snapshot_fields(COMPANION_DOC, "word/document.xml")?;
    assert_eq!(fields.len(), 7, "2 REF + PAGEREF + locked DATE + IF + nested REF + simple REF");

    let ref1 = fields
        .iter()
        .find(|field| {
            field.structure.instruction_runs.len() == 3
                && field.structure.instruction.contains("REF")
                && field.structure.nesting_depth == 0
                && field.structure.result_text == "TERM-12"
        })
        .ok_or_else(|| "split REF field missing".to_string())?;
    assert_eq!(
        ref1.structure.instruction_runs,
        vec![" REF ".to_string(), "Term ".to_string(), "\\h".to_string()]
    );
    assert_eq!(ref1.structure.switches, vec!["\\h".to_string()]);
    assert_eq!(ref1.structure.result_text, "TERM-12");
    assert!(ref1.structure.has_separate);
    assert!(!ref1.structure.locked);

    let stale = fields
        .iter()
        .find(|field| field.structure.result_text == "TERM-STALE-00")
        .ok_or_else(|| "stale cached REF missing".to_string())?;
    assert_eq!(stale.structure.field_type, "REF");
    assert!(stale.structure.instruction.contains("\\* MERGEFORMAT"));
    assert_eq!(stale.structure.switches, vec!["\\* MERGEFORMAT".to_string()]);

    let pageref = fields
        .iter()
        .find(|field| field.structure.field_type == "PAGEREF")
        .ok_or_else(|| "PAGEREF missing".to_string())?;
    assert_eq!(pageref.structure.result_text, "1");
    assert_eq!(pageref.structure.switches, vec!["\\h".to_string()]);

    let locked = fields
        .iter()
        .find(|field| field.structure.field_type == "DATE")
        .ok_or_else(|| "locked DATE missing".to_string())?;
    assert!(locked.structure.locked);
    assert_eq!(locked.structure.result_text, "2020-01-01");
    assert!(locked.structure.instruction.contains("yyyy-MM-dd"));

    let nested_if = fields
        .iter()
        .find(|field| field.structure.field_type == "IF")
        .ok_or_else(|| "nested IF missing".to_string())?;
    assert_eq!(nested_if.structure.nesting_depth, 0);
    assert_eq!(nested_if.structure.result_text, "NO");
    assert!(nested_if.structure.instruction.contains("YES"));
    assert!(fields.iter().any(|field| {
        field.structure.field_type == "REF"
            && field.structure.nesting_depth == 1
            && field.structure.result_text == "TERM-12"
    }));

    let simple = fields
        .iter()
        .find(|field| field.structure.kind == FieldKind::Simple)
        .ok_or_else(|| "fldSimple field missing".to_string())?;
    assert_eq!(simple.structure.field_type, "REF");
    assert_eq!(simple.structure.result_text, "TERM-12");
    assert_eq!(simple.structure.instruction, " REF Term \\h ");
    Ok(())
}

#[test]
fn companion_bookmarks_pair_ends_and_keep_story_coordinates() -> Result<(), String> {
    let bookmarks = snapshot_bookmarks(COMPANION_DOC, "word/document.xml")?;
    assert_eq!(bookmarks.len(), 3);
    let term = bookmarks
        .iter()
        .find(|bookmark| bookmark.name == "Term")
        .ok_or_else(|| "Term bookmark missing".to_string())?;
    assert_eq!(term.span_text, "TERM-12");
    assert_eq!(term.start.offset, 10);
    assert_eq!(term.end.offset, 17);
    assert_eq!(term.start.part, "word/document.xml");
    assert_eq!(term.start.paragraph, Some(0));
    assert_eq!(term.end.paragraph, Some(0));
    assert!(term.start_tag.contains("w:name=\"Term\""));

    let box_term = bookmarks
        .iter()
        .find(|bookmark| bookmark.name == "BoxTerm")
        .ok_or_else(|| "textbox bookmark missing".to_string())?;
    assert_eq!(box_term.span_text, "BOX-TERM-1");
    assert_eq!(box_term.start.depth, 1);
    assert_eq!(box_term.end.depth, 1);

    let header = snapshot_bookmarks(COMPANION_HEADER, "word/header1.xml")?;
    assert_eq!(header.len(), 1);
    assert_eq!(header[0].name, "HeaderTerm");
    assert_eq!(header[0].part, "word/header1.xml");
    assert_eq!(header[0].span_text, "HDR-12");
    assert_ne!(header[0].part, term.start.part);

    let footer = snapshot_bookmarks(COMPANION_FOOTER, "word/footer1.xml")?;
    assert_eq!(footer.len(), 1);
    assert_eq!(footer[0].name, "FooterTerm");
    assert_eq!(footer[0].part, "word/footer1.xml");
    assert_eq!(footer[0].span_text, "FTR-12");
    Ok(())
}

#[test]
fn note_links_resolve_owning_parts_and_reject_separators() -> Result<(), String> {
    let references = note_references_in_part(COMPANION_DOC, "word/document.xml")?;
    assert_eq!(references.len(), 2);
    let footnote = references
        .iter()
        .find(|reference| reference.kind == NoteKind::Footnote)
        .ok_or_else(|| "footnote reference missing".to_string())?;
    assert_eq!(footnote.id, "2");
    assert_eq!(footnote.story_part, "word/document.xml");
    let endnote = references
        .iter()
        .find(|reference| reference.kind == NoteKind::Endnote)
        .ok_or_else(|| "endnote reference missing".to_string())?;
    assert_eq!(endnote.id, "3");

    let footnotes = parse_note_part(COMPANION_FOOTNOTES, "word/footnotes.xml")?;
    assert_eq!(footnotes.real_ids, vec!["2".to_string()]);
    assert_eq!(footnotes.separator_ids, vec!["-1".to_string()]);
    assert_eq!(footnotes.continuation_separator_ids, vec!["0".to_string()]);
    let endnotes = parse_note_part(COMPANION_ENDNOTES, "word/endnotes.xml")?;
    assert_eq!(endnotes.real_ids, vec!["3".to_string()]);

    let mut parts = BTreeMap::new();
    parts.insert(
        "word/footnotes.xml".to_string(),
        COMPANION_FOOTNOTES.as_bytes().to_vec(),
    );
    parts.insert(
        "word/endnotes.xml".to_string(),
        COMPANION_ENDNOTES.as_bytes().to_vec(),
    );
    let links = resolve_note_links(COMPANION_DOC, Some(COMPANION_RELS), &parts)
        .map_err(|errors| errors.join("; "))?;
    assert_eq!(links.len(), 2);
    assert!(links.iter().any(|link| {
        link.kind == NoteKind::Footnote
            && link.id == "2"
            && link.note_part == "word/footnotes.xml"
    }));
    assert!(links.iter().any(|link| {
        link.kind == NoteKind::Endnote
            && link.id == "3"
            && link.note_part == "word/endnotes.xml"
    }));
    validate_note_parts(COMPANION_DOC, Some(COMPANION_RELS), &parts)
        .map_err(|errors| errors.join("; "))?;

    // An untyped note keeps its id: id 0 is a real note in the pinned
    // DOCX-AGREEMENT-01 fixture, not a reserved separator unless w:type says
    // so. Treating every non-positive id as a separator refused valid saves.
    let untyped_zero = r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="0"><w:p><w:r><w:t>Real note</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let untyped = parse_note_part(untyped_zero, "word/footnotes.xml")?;
    assert_eq!(untyped.real_ids, vec!["0".to_string()]);
    assert!(!untyped.is_separator("0"));

    let separator_target = COMPANION_DOC
        .replace("w:footnoteReference w:id=\"2\"", "w:footnoteReference w:id=\"-1\"");
    let errors = validate_note_parts(&separator_target, Some(COMPANION_RELS), &parts)
        .err()
        .ok_or_else(|| "separator target must be rejected".to_string())?;
    assert!(
        errors.iter().any(|error| error.contains("targets a separator note")),
        "errors: {errors:?}"
    );
    Ok(())
}

#[test]
fn multi_story_fields_share_no_coordinates() -> Result<(), String> {
    let body = snapshot_fields(COMPANION_DOC, "word/document.xml")?;
    let header = snapshot_fields(COMPANION_HEADER, "word/header1.xml")?;
    let footer = snapshot_fields(COMPANION_FOOTER, "word/footer1.xml")?;
    let footnote = snapshot_fields(COMPANION_FOOTNOTES, "word/footnotes.xml")?;
    assert_eq!(body.len(), 7);
    assert_eq!(header.len(), 1);
    assert_eq!(footer.len(), 1);
    assert_eq!(footnote.len(), 0);
    assert_eq!(header[0].structure.part, "word/header1.xml");
    assert_eq!(header[0].structure.field_type, "REF");
    assert_eq!(footer[0].structure.part, "word/footer1.xml");
    assert_eq!(footer[0].structure.field_type, "PAGEREF");
    assert!(body.iter().all(|field| field.structure.part == "word/document.xml"));
    assert!(body
        .iter()
        .any(|field| field.begin.depth == 0 && field.structure.paragraph.is_some()));
    Ok(())
}

#[test]
fn structural_fingerprint_locks_instructions_bookmarks_hyperlinks_notes_and_hidden(
) -> Result<(), String> {
    let fingerprint = fingerprint_document(COMPANION_DOC);
    assert_eq!(fingerprint.field_structures.len(), 7);
    assert!(fingerprint.field_structure_error.is_none());
    assert_eq!(fingerprint.simple_fields.len(), 1);
    assert_eq!(fingerprint.bookmarks.len(), 3);
    assert!(fingerprint.bookmark_error.is_none());
    assert_eq!(fingerprint.hyperlink_anchors.len(), 1);
    assert!(fingerprint.hyperlink_anchors[0].contains("w:anchor=\"Term\""));
    assert_eq!(fingerprint.note_references.len(), 2);
    assert!(fingerprint
        .note_references
        .iter()
        .any(|tag| tag.contains("footnoteReference")));
    assert!(fingerprint
        .note_references
        .iter()
        .any(|tag| tag.contains("endnoteReference")));
    assert!(fingerprint
        .protected_runs
        .iter()
        .any(|run| run.contains("w:instrText")));
    assert!(fingerprint
        .protected_runs
        .iter()
        .any(|run| run.contains("w:vanish")));
    assert!(fingerprint
        .protected_runs
        .iter()
        .any(|run| run.contains("w:footnoteReference")));
    Ok(())
}

#[test]
fn unsupported_display_is_recorded_separately_from_save_refusal() -> Result<(), String> {
    let records = record_unsupported_display(COMPANION_DOC, "word/document.xml")?;
    assert_eq!(records.len(), 7);
    assert!(records.iter().all(|record| !record.displayed_result.is_empty()));
    let locked = records
        .iter()
        .find(|record| record.field_type == "DATE")
        .ok_or_else(|| "DATE record missing".to_string())?;
    assert!(locked.locked);
    assert!(!locked.local_reference);
    assert!(locked.reason.contains("locked"));
    let ifield = records
        .iter()
        .find(|record| record.field_type == "IF")
        .ok_or_else(|| "IF record missing".to_string())?;
    assert!(!ifield.local_reference);
    let stale = records
        .iter()
        .find(|record| record.displayed_result == "TERM-STALE-00")
        .ok_or_else(|| "stale record missing".to_string())?;
    assert!(stale.local_reference);
    let header = record_unsupported_display(COMPANION_HEADER, "word/header1.xml")?;
    assert_eq!(header.len(), 1);
    assert_eq!(header[0].part, "word/header1.xml");

    let fields = snapshot_fields(COMPANION_DOC, "word/document.xml")?;
    assert_eq!(
        fields
            .iter()
            .filter(|field| is_local_reference(&field.structure))
            .count(),
        5
    );

    let original = package(&companion_parts())?;
    let model = model_from(COMPANION_DOC);
    let edited: Vec<String> = model
        .iter()
        .map(|text| {
            if text == "1. Clause TERM-12 applies." {
                "1. Clause TERM-18 applies.".to_string()
            } else {
                text.clone()
            }
        })
        .collect();
    let outcome = crate::docx_patch::patch_docx_with_content(
        &original,
        &edited,
        "<div class=\"docs-header-zone\">Header</div><p>body</p>",
    )
    .map_err(|error| error.code().to_string())?;
    assert!(outcome.bytes.is_none(), "header/footer zone edit must be refused");
    assert!(outcome.report.is_refused());
    assert!(outcome.report.warning_codes().contains("docx_preservation_conflict"));
    assert_eq!(outcome.report.unsupported_display.len(), 7);
    Ok(())
}

