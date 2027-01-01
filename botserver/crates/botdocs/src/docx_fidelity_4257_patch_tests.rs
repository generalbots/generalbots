//! #4257 — package save, large-seed and negative-copy behavioural tests.

use std::collections::BTreeMap;

use super::docx_fidelity_4257_support::*;
use crate::docx_fidelity::anchors::snapshot_bookmarks;
use crate::docx_fidelity::fields::snapshot_fields;
use crate::docx_fidelity::fingerprint::fingerprint_document;
use crate::docx_fidelity::notes::{
    note_references_in_part, resolve_note_links, validate_note_parts, NoteKind,
};
use crate::docx_fidelity::package::validate_package_fidelity;
use crate::docx_fidelity::source::parse_source_paragraph;
use crate::docx_fidelity::validate::{validate_document_preservation, validate_text_edit_allowed};

#[test]
fn companion_body_edit_preserves_fields_bookmarks_notes_and_parts() -> Result<(), String> {
    let before_fields = snapshot_fields(COMPANION_DOC, "word/document.xml")?;
    let before_bookmarks = snapshot_bookmarks(COMPANION_DOC, "word/document.xml")?;
    let before_notes = note_references_in_part(COMPANION_DOC, "word/document.xml")?;
    let before_fingerprint = fingerprint_document(COMPANION_DOC);
    let model = model_from(COMPANION_DOC);
    let edited: Vec<String> = model
        .iter()
        .map(|text| match text.as_str() {
            "1. Clause TERM-12 applies." => "1. Clause TERM-18 applies.".to_string(),
            "Table note anchor " => "Table edited note anchor ".to_string(),
            "Unrelated paragraph text." => "Unrelated paragraph revised.".to_string(),
            other => other.to_string(),
        })
        .collect();
    let original = package(&companion_parts())?;
    let outcome = crate::docx_patch::patch_docx(&original, &edited)
        .map_err(|error| error.code().to_string())?;
    let patched = outcome
        .bytes
        .clone()
        .ok_or_else(|| format!("refused: {}", outcome.report.warning_codes()))?;
    assert!(outcome.report.warnings.is_empty());
    assert_eq!(outcome.report.unsupported_display.len(), 7);
    validate_package_fidelity(&original, &patched).map_err(|errors| errors.join("; "))?;

    let after_xml = document_xml(&patched)?;
    assert!(
        model_from(&after_xml)
            .iter()
            .any(|text| text == "1. Clause TERM-18 applies."),
        "edited clause missing from patched document: {after_xml}"
    );
    assert!(after_xml.contains("Table edited note anchor "));
    assert_eq!(snapshot_fields(&after_xml, "word/document.xml")?, before_fields);
    let after_bookmarks = snapshot_bookmarks(&after_xml, "word/document.xml")?;
    assert_eq!(after_bookmarks.len(), before_bookmarks.len());
    let term = after_bookmarks
        .iter()
        .find(|bookmark| bookmark.name == "Term")
        .ok_or_else(|| "Term bookmark missing after edit".to_string())?;
    assert_eq!(term.span_text, "TERM-18");
    for old in &before_bookmarks {
        let new = after_bookmarks
            .iter()
            .find(|bookmark| bookmark.id == old.id)
            .ok_or_else(|| format!("bookmark {} missing", old.id))?;
        assert_eq!(new.ownership(), old.ownership());
    }
    let after_notes = note_references_in_part(&after_xml, "word/document.xml")?;
    assert_eq!(after_notes.len(), before_notes.len());
    for (old, new) in before_notes.iter().zip(after_notes.iter()) {
        assert_eq!(new.kind, old.kind);
        assert_eq!(new.id, old.id);
        assert_eq!(new.story_part, old.story_part);
        assert_eq!(new.paragraph, old.paragraph);
        assert_eq!(new.tag, old.tag);
    }
    let old_footnote = before_notes
        .iter()
        .find(|note| note.kind == NoteKind::Footnote)
        .ok_or_else(|| "footnote reference missing".to_string())?;
    let new_footnote = after_notes
        .iter()
        .find(|note| note.kind == NoteKind::Footnote)
        .ok_or_else(|| "footnote reference missing after edit".to_string())?;
    assert_eq!(new_footnote.offset, old_footnote.offset + 7);
    let after_fingerprint = fingerprint_document(&after_xml);
    assert_eq!(after_fingerprint.note_references, before_fingerprint.note_references);
    assert_eq!(after_fingerprint.hyperlink_anchors, before_fingerprint.hyperlink_anchors);
    assert_eq!(after_fingerprint.protected_runs, before_fingerprint.protected_runs);
    assert_eq!(after_fingerprint.field_instructions, before_fingerprint.field_instructions);
    assert_eq!(after_xml.matches("TERM-STALE-00").count(), 1);
    assert_eq!(part_bytes(&patched, "word/footnotes.xml")?.as_slice(), COMPANION_FOOTNOTES.as_bytes());
    assert_eq!(part_bytes(&patched, "word/endnotes.xml")?.as_slice(), COMPANION_ENDNOTES.as_bytes());
    assert_eq!(part_bytes(&patched, "word/header1.xml")?.as_slice(), COMPANION_HEADER.as_bytes());
    assert_eq!(part_bytes(&patched, "word/footer1.xml")?.as_slice(), COMPANION_FOOTER.as_bytes());
    Ok(())
}

#[test]
fn large_seed_retains_178_markers_36_bookmarks_and_footnote_target() -> Result<(), String> {
    let before = fingerprint_document(LARGE_DOC);
    assert_eq!(before.field_markers.len(), 178);
    assert_eq!(before.field_structures.len(), 60);
    assert_eq!(LARGE_DOC.matches("<w:bookmarkStart").count(), 36);
    assert_eq!(before.bookmarks.len(), 36);
    assert_eq!(before.bookmark_markers.len(), 72);
    assert_eq!(before.note_references.len(), 1);
    assert_eq!(LARGE_DOC.matches("<w:tbl>").count(), 6);
    assert_eq!(LARGE_DOC.matches("<w:numPr>").count(), 10);
    let mut note_parts = BTreeMap::new();
    note_parts.insert(
        "word/footnotes.xml".to_string(),
        LARGE_FOOTNOTES.as_bytes().to_vec(),
    );
    let links = resolve_note_links(LARGE_DOC, Some(LARGE_RELS), &note_parts)
        .map_err(|errors| errors.join("; "))?;
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].kind, NoteKind::Footnote);
    assert_eq!(links[0].id, "42");
    assert_eq!(links[0].note_part, "word/footnotes.xml");

    let model = model_from(LARGE_DOC);
    let edited: Vec<String> = model
        .iter()
        .map(|text| {
            if text == "Ordinary editable paragraph alpha beta gamma" {
                "Ordinary edited paragraph alpha beta gamma".to_string()
            } else {
                text.clone()
            }
        })
        .collect();
    let original = package(&large_parts(LARGE_DOC))?;
    let outcome = crate::docx_patch::patch_docx(&original, &edited)
        .map_err(|error| error.code().to_string())?;
    let patched = outcome
        .bytes
        .clone()
        .ok_or_else(|| format!("refused: {}", outcome.report.warning_codes()))?;
    assert!(outcome.report.warnings.is_empty());
    assert_eq!(outcome.report.unsupported_display.len(), 60);
    validate_package_fidelity(&original, &patched).map_err(|errors| errors.join("; "))?;
    let after_xml = document_xml(&patched)?;
    assert!(
        model_from(&after_xml)
            .iter()
            .any(|text| text == "Ordinary edited paragraph alpha beta gamma"),
        "edited paragraph missing from patched document: {after_xml}"
    );
    let after = fingerprint_document(&after_xml);
    assert_eq!(after.field_markers, before.field_markers);
    assert_eq!(after.field_structures, before.field_structures);
    assert_eq!(after.bookmarks, before.bookmarks);
    assert_eq!(after.note_references, before.note_references);
    assert_eq!(after_xml.matches("<w:bookmarkStart").count(), 36);
    assert_eq!(part_bytes(&patched, "word/footnotes.xml")?.as_slice(), LARGE_FOOTNOTES.as_bytes());

    let changed_target = after_xml.replacen(
        "<w:footnoteReference w:id=\"42\"/>",
        "<w:footnoteReference w:id=\"43\"/>",
        1,
    );
    let bad = fingerprint_document(&changed_target);
    assert_eq!(bad.field_markers.len(), 178);
    assert_eq!(bad.bookmarks.len(), 36);
    assert_eq!(bad.note_references.len(), 1);
    let preservation_error = validate_document_preservation(&after_xml, &changed_target)
        .err()
        .ok_or_else(|| "changed footnote target with same counts must fail".to_string())?;
    assert!(preservation_error.contains("note reference"), "{preservation_error}");
    let mut bad_parts = note_parts.clone();
    bad_parts.insert(
        "word/document.xml".to_string(),
        changed_target.as_bytes().to_vec(),
    );
    let note_errors = validate_note_parts(&changed_target, Some(LARGE_RELS), &bad_parts)
        .err()
        .ok_or_else(|| "missing footnote target must fail".to_string())?;
    assert!(
        note_errors.iter().any(|error| error.contains("has no real note")),
        "errors: {note_errors:?}"
    );
    Ok(())
}

#[test]
fn negative_copies_fail_for_separator_retarget_and_spanning_edits() -> Result<(), String> {
    let deleted_separator = COMPANION_DOC.replace(
        "<w:r><w:fldChar w:fldCharType=\"separate\" w:rsidR=\"00REF1SEP\"/></w:r>",
        "",
    );
    assert_ne!(deleted_separator, COMPANION_DOC);
    let separator_error = snapshot_fields(&deleted_separator, "word/document.xml")
        .err()
        .ok_or_else(|| "deleted separator must fail".to_string())?;
    assert!(
        separator_error.contains("field result text appears before the separator"),
        "{separator_error}"
    );
    assert!(
        validate_document_preservation(COMPANION_DOC, &deleted_separator).is_err(),
        "deleted separator must fail preservation"
    );

    let begin = COMPANION_DOC
        .find("00REF1BEGIN")
        .ok_or_else(|| "REF1 begin marker missing".to_string())?;
    let separate = COMPANION_DOC
        .find("00REF1SEP")
        .ok_or_else(|| "REF1 separator missing".to_string())?;
    let retargeted = format!(
        "{}{}{}",
        &COMPANION_DOC[..begin],
        COMPANION_DOC[begin..separate].replace(">Term <", ">Other<"),
        &COMPANION_DOC[separate..]
    );
    assert_ne!(retargeted, COMPANION_DOC);
    let before_fp = fingerprint_document(COMPANION_DOC);
    let after_fp = fingerprint_document(&retargeted);
    assert_eq!(before_fp.field_markers.len(), after_fp.field_markers.len());
    assert_eq!(before_fp.bookmarks, after_fp.bookmarks);
    assert_eq!(before_fp.note_references, after_fp.note_references);
    assert!(after_fp.field_structure_error.is_none());
    let retarget_error = validate_document_preservation(COMPANION_DOC, &retargeted)
        .err()
        .ok_or_else(|| "retargeted REF must fail preservation".to_string())?;
    assert!(
        retarget_error.contains("field instruction")
            || retarget_error.contains("field structure"),
        "{retarget_error}"
    );

    let spans = crate::docx_patch::scan_paragraphs(COMPANION_DOC);
    let field_paragraph = spans
        .iter()
        .find(|span| {
            parse_source_paragraph(COMPANION_DOC, span.start, span.end).display_text
                == "See TERM-12 and go to term"
        })
        .ok_or_else(|| "field paragraph missing".to_string())?;
    let old_text = "See TERM-12 and go to term";
    assert!(validate_text_edit_allowed(
        COMPANION_DOC,
        field_paragraph.start,
        field_paragraph.end,
        old_text,
        old_text
    )
    .is_ok());
    let crossing = validate_text_edit_allowed(
        COMPANION_DOC,
        field_paragraph.start,
        field_paragraph.end,
        old_text,
        "SeXTERM-99 and go to term",
    )
    .err()
    .ok_or_else(|| "edit crossing field boundary must fail".to_string())?;
    assert!(crossing.contains("edit crosses") && crossing.contains("fldChar"), "{crossing}");
    let result_edit = validate_text_edit_allowed(
        COMPANION_DOC,
        field_paragraph.start,
        field_paragraph.end,
        old_text,
        "See TERM-99 and go to term",
    )
    .err()
    .ok_or_else(|| "field result edit must fail".to_string())?;
    assert!(
        result_edit.contains("edit intersects a tracked revision or field result"),
        "{result_edit}"
    );
    let clause_paragraph = spans
        .iter()
        .find(|span| {
            parse_source_paragraph(COMPANION_DOC, span.start, span.end).display_text
                == "1. Clause TERM-12 applies."
        })
        .ok_or_else(|| "clause paragraph missing".to_string())?;
    let bookmark_crossing = validate_text_edit_allowed(
        COMPANION_DOC,
        clause_paragraph.start,
        clause_paragraph.end,
        "1. Clause TERM-12 applies.",
        "1. ClausETERM-99 applies.",
    )
    .err()
    .ok_or_else(|| "edit crossing bookmark boundary must fail".to_string())?;
    assert!(bookmark_crossing.contains("bookmarkStart"), "{bookmark_crossing}");

    let model = model_from(COMPANION_DOC);
    let crossing_model: Vec<String> = model
        .iter()
        .map(|text| {
            if text == old_text {
                "SeXTERM-99 and go to term".to_string()
            } else {
                text.clone()
            }
        })
        .collect();
    let (patched, report) = crate::docx_patch::patch_document_xml(COMPANION_DOC, &crossing_model);
    assert!(patched.is_none());
    assert_eq!(report.warning_codes(), "docx_preservation_conflict");
    assert_eq!(report.unsupported_display.len(), 7);
    Ok(())
}
