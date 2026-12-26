//! Behavioral tests for #4257/#4683 field snapshots: opaque instructions,
//! cached results, switches, locks, nesting and malformed markup.

use super::*;
use crate::docx_fidelity::validate::validate_document_preservation;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn document(body: &str) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document {NS}><w:body>{body}</w:body></w:document>"#)
}

fn complex_fixture() -> String {
    document(concat!(
        r#"<w:p><w:r><w:t>See </w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="begin" w:fldLock="1" w:dirty="1"/></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> IF </w:instrText></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve">Term = 1 </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve">NO </w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> REF </w:instrText></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve">Term </w:instrText></w:r>"#,
        r#"<w:r><w:instrText>\h</w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:t>TERM-12</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        r#"<w:r><w:t>.</w:t></w:r></w:p>"#,
        r#"<w:p><w:fldSimple w:instr=" REF Simple \h " w:fldLock="1" w:dirty="0">"#,
        r#"<w:r><w:t>SIMPLE</w:t></w:r></w:fldSimple></w:p>"#,
    ))
}

#[test]
fn complex_nested_and_simple_fields_keep_instructions_results_locks_and_switches(
) -> Result<(), String> {
    let fields = snapshot_fields(&complex_fixture(), "word/document.xml")?;
    assert_eq!(fields.len(), 3, "IF, nested REF and simple REF are all snapshotted");

    let outer = fields
        .iter()
        .find(|field| field.structure.field_type == "IF")
        .ok_or_else(|| "outer IF field missing".to_string())?;
    assert_eq!(outer.structure.kind, FieldKind::Complex);
    assert_eq!(outer.structure.instruction, " IF Term = 1 ");
    assert_eq!(outer.structure.nesting_depth, 0);
    assert_eq!(outer.structure.result_text, "NO TERM-12");
    assert!(outer.structure.locked);
    assert!(outer.structure.dirty);
    assert!(outer.structure.has_separate);
    assert!(outer.separate.is_some());

    let nested = fields
        .iter()
        .find(|field| field.structure.nesting_depth == 1)
        .ok_or_else(|| "nested REF field missing".to_string())?;
    assert_eq!(nested.structure.field_type, "REF");
    assert_eq!(
        nested.structure.instruction_runs,
        vec![" REF ".to_string(), "Term ".to_string(), "\\h".to_string()],
        "split instruction runs keep their exact text and order"
    );
    assert_eq!(nested.structure.switches, vec!["\\h".to_string()]);
    assert_eq!(nested.structure.result_text, "TERM-12");
    assert!(!nested.structure.locked);

    let simple = fields
        .iter()
        .find(|field| field.structure.kind == FieldKind::Simple)
        .ok_or_else(|| "simple field missing".to_string())?;
    assert_eq!(simple.structure.field_type, "REF");
    assert_eq!(simple.structure.instruction, " REF Simple \\h ");
    assert_eq!(simple.structure.switches, vec!["\\h".to_string()]);
    assert_eq!(simple.structure.result_text, "SIMPLE");
    assert!(simple.structure.locked);
    assert!(!simple.structure.dirty, "w:dirty=\"0\" is not dirty");
    assert!(simple.structure.has_separate);
    assert_eq!(simple.structure.nesting_depth, 0);
    Ok(())
}

#[test]
fn foreign_namespace_text_is_not_field_result_text() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText> REF Term </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:t>TERM-12</w:t></w:r>"#,
        r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">"#,
        r#"<m:r><m:t>x</m:t></m:r></m:oMath>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
    ));
    let fields = snapshot_fields(&xml, "word/document.xml")?;
    assert_eq!(fields.len(), 1);
    assert_eq!(
        fields[0].structure.result_text, "TERM-12",
        "m:t math text must not be flattened into the field result"
    );
    Ok(())
}

#[test]
fn ordinary_text_edit_preserves_fields_while_instruction_change_fails_even_when_counts_match(
) -> Result<(), String> {
    let before = complex_fixture();
    let edited = before.replace("<w:t>See </w:t>", "<w:t>Review </w:t>");
    assert_ne!(before, edited);
    let before_structures = field_structures_in_part(&before, "word/document.xml")?;
    assert_eq!(
        field_structures_in_part(&edited, "word/document.xml")?,
        before_structures,
        "editing text outside fields leaves field identities unchanged"
    );
    validate_document_preservation(&before, &edited)?;

    let retargeted = before.replace(">Term <", ">Other<");
    assert_ne!(before, retargeted);
    let before_fields = snapshot_fields(&before, "word/document.xml")?;
    let after_fields = snapshot_fields(&retargeted, "word/document.xml")?;
    assert_eq!(before_fields.len(), after_fields.len());
    assert_eq!(
        before.matches("<w:fldChar").count(),
        retargeted.matches("<w:fldChar").count(),
        "field marker count is identical"
    );
    assert_ne!(
        field_structures_in_part(&retargeted, "word/document.xml")?,
        before_structures
    );
    let error = validate_document_preservation(&before, &retargeted)
        .err()
        .ok_or_else(|| "retargeted field instruction must fail preservation".to_string())?;
    assert!(
        error.contains("field instruction") || error.contains("field structure"),
        "unexpected preservation error: {error}"
    );

    let changed_simple = before.replace(" REF Simple \\h ", " REF Simple2 \\h ");
    assert_ne!(before, changed_simple);
    let simple_error = validate_document_preservation(&before, &changed_simple)
        .err()
        .ok_or_else(|| "changed simple field instruction must fail preservation".to_string())?;
    assert!(
        simple_error.contains("simple field")
            || simple_error.contains("field structure")
            || simple_error.contains("field instruction"),
        "unexpected simple-field error: {simple_error}"
    );
    Ok(())
}

fn expect_field_error(xml: &str) -> Result<String, String> {
    match snapshot_fields(xml, "word/document.xml") {
        Ok(_) => Err("malformed field markup was accepted".to_string()),
        Err(error) => Ok(error),
    }
}

#[test]
fn malformed_field_markup_is_rejected() -> Result<(), String> {
    let stray_simple_end = document(r#"<w:p></w:fldSimple></w:p>"#);
    assert!(expect_field_error(&stray_simple_end)?
        .contains("simple field end without a matching start"));

    let unclosed_simple = document(r#"<w:p><w:fldSimple w:instr="REF X"><w:r><w:t>X</w:t></w:r></w:p>"#);
    assert!(expect_field_error(&unclosed_simple)?.contains("unclosed simple field"));

    let result_before_separator = document(concat!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText> REF Term </w:instrText></w:r>"#,
        r#"<w:r><w:t>EARLY</w:t></w:r></w:p>"#,
    ));
    assert!(expect_field_error(&result_before_separator)?
        .contains("field result text appears before the separator"));

    let duplicate_separator = document(concat!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
    ));
    assert!(expect_field_error(&duplicate_separator)?
        .contains("duplicate field separator in one field"));

    let end_without_begin = document(r#"<w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#);
    assert!(expect_field_error(&end_without_begin)?
        .contains("field end without a matching begin"));

    let separator_without_begin =
        document(r#"<w:p><w:r><w:fldChar w:fldCharType="separate"/></w:r></w:p>"#);
    assert!(expect_field_error(&separator_without_begin)?
        .contains("field separator without a matching begin"));

    let instruction_after_separator = document(concat!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:instrText> REF Term </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
    ));
    assert!(expect_field_error(&instruction_after_separator)?
        .contains("field instruction appears after its separator"));

    let instruction_outside_field =
        document(r#"<w:p><w:r><w:instrText> REF Term </w:instrText></w:r></w:p>"#);
    assert!(expect_field_error(&instruction_outside_field)?
        .contains("field instruction outside a complex field"));

    let unsupported = document(
        r#"<w:p><w:r><w:fldChar w:fldCharType="bogus"/></w:r></w:p>"#,
    );
    assert!(expect_field_error(&unsupported)?.contains("unsupported field character type 'bogus'"));

    let unclosed_complex = document(concat!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText> REF Term </w:instrText></w:r></w:p>"#,
    ));
    assert!(expect_field_error(&unclosed_complex)?.contains("unclosed complex field"));

    let unclosed_result_text = document(concat!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText> REF Term </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:t>BROKEN</w:r></w:p>"#,
    ));
    assert!(expect_field_error(&unclosed_result_text)?.contains("unclosed field result text"));
    Ok(())
}

#[test]
fn complex_field_depth_before_counts_only_prior_fld_chars() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText> TOC </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:t>One</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Body</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
    ));
    let second_paragraph = xml
        .find("<w:p><w:r><w:t>Body")
        .ok_or_else(|| "second paragraph missing".to_string())?;
    assert_eq!(complex_field_depth_before(&xml, second_paragraph), 1);
    assert_eq!(complex_field_depth_before(&xml, 0), 0);
    Ok(())
}

#[test]
fn bookmark_numbering_and_note_reference_changes_fail_even_when_counts_match(
) -> Result<(), String> {
    let before = document(concat!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#,
        r#"<w:bookmarkStart w:id="7" w:name="Term"/><w:r><w:t>Marked</w:t></w:r>"#,
        r#"<w:bookmarkEnd w:id="7"/><w:r><w:footnoteReference w:id="2"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Plain</w:t></w:r></w:p>"#,
    ));
    validate_document_preservation(&before, &before)?;

    let lost_bookmark_end = before.replace(r#"<w:bookmarkEnd w:id="7"/>"#, "");
    assert_ne!(before, lost_bookmark_end);
    assert_eq!(
        before.matches("<w:bookmarkStart").count(),
        lost_bookmark_end.matches("<w:bookmarkStart").count()
    );
    let bookmark_error = validate_document_preservation(&before, &lost_bookmark_end)
        .err()
        .ok_or_else(|| "lost bookmark end must fail preservation".to_string())?;
    assert!(bookmark_error.contains("bookmark"), "{bookmark_error}");

    let renumbered = before.replace(r#"<w:numId w:val="1"/>"#, r#"<w:numId w:val="2"/>"#);
    assert_ne!(before, renumbered);
    assert_eq!(
        before.matches("<w:numPr>").count(),
        renumbered.matches("<w:numPr>").count()
    );
    let numbering_error = validate_document_preservation(&before, &renumbered)
        .err()
        .ok_or_else(|| "changed numbering relationship must fail preservation".to_string())?;
    assert!(
        numbering_error.contains("numbering reference") || numbering_error.contains("numbering"),
        "{numbering_error}"
    );

    let retargeted_note = before.replace(
        r#"<w:footnoteReference w:id="2"/>"#,
        r#"<w:footnoteReference w:id="3"/>"#,
    );
    assert_ne!(before, retargeted_note);
    assert_eq!(
        before.matches("<w:footnoteReference").count(),
        retargeted_note.matches("<w:footnoteReference").count()
    );
    let note_error = validate_document_preservation(&before, &retargeted_note)
        .err()
        .ok_or_else(|| "changed note reference must fail preservation".to_string())?;
    assert!(note_error.contains("note reference"), "{note_error}");
    Ok(())
}
