//! Behavioral regressions for #4256 patching, Final view and package fidelity.

use std::io::Cursor;

use super::*;
use super::review_test_support::*;
use crate::docx_fidelity::package::validate_package_fidelity;
use crate::docx_fidelity::source::parse_source_paragraph;

#[test]
fn final_view_excludes_deleted_ghost_text_and_no_edit_keeps_original_bytes() -> Result<(), String> {
    let body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Visible </w:t></w:r>"#,
        r#"<w:del w:id="1" w:author="Reviewer One" w:date="2026-01-02T03:04:05Z"><w:r><w:delText>ghost </w:delText></w:r></w:del>"#,
        r#"<w:ins w:id="2" w:author="Reviewer Two" w:date="2026-01-02T03:04:05Z"><w:r><w:t>added</w:t></w:r></w:ins></w:p>"#
    );
    let xml = document(body);
    let spans = crate::docx_patch::scan_paragraphs(&xml);
    let source = parse_source_paragraph(&xml, spans[0].start, spans[0].end);
    assert_eq!(source.display_text, "Visible added");
    let original = base_zip(&xml)?;
    let outcome = crate::docx_patch::patch_docx(&original, &["Visible added".to_string()])
        .map_err(|error| error.code().to_string())?;
    assert!(outcome.patched());
    assert_eq!(outcome.bytes.as_deref(), Some(original.as_slice()));
    assert_eq!(outcome.report.preserved, 1);
    assert_eq!(outcome.report.re_emitted, 0);

    let mut buffer = Cursor::new(Vec::new());
    docx_rs::Docx::new()
        .add_paragraph(docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text("seed")))
        .build()
        .pack(&mut buffer)
        .map_err(|error| format!("pack base: {error}"))?;
    let base_bytes = buffer.into_inner();
    let converted = crate::package_zip::rewrite_package(
        &base_bytes,
        &[crate::docx_patch::DOCUMENT_PART],
        |name, _content| {
            if name == crate::docx_patch::DOCUMENT_PART {
                Ok(Some(xml.as_bytes().to_vec()))
            } else {
                Ok(None)
            }
        },
    )
    .map_err(|error| format!("rewrite package: {error}"))?;
    let html = crate::storage_docx::convert_docx_to_html(&converted)?;
    assert!(html.contains("Visible added"), "final view HTML: {html}");
    assert!(!html.contains("ghost"), "deleted ghost text leaked into Final view: {html}");
    Ok(())
}

#[test]
fn untracked_token_edit_preserves_revision_metadata_and_field_delimiters() -> Result<(), String> {
    let body = concat!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>old</w:t></w:r><w:commentRangeEnd w:id="0"/>"#,
        r#"<w:r><w:commentReference w:id="0"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> alpha </w:t></w:r>"#,
        r#"<w:ins w:id="5" w:author="Rev Author" w:date="2026-02-03T04:05:06Z"><w:r><w:t>inserted</w:t></w:r></w:ins>"#,
        r#"<w:del w:id="6" w:author="Rev Author" w:date="2026-02-03T04:05:06Z"><w:r><w:delText>deleted ghost</w:delText></w:r></w:del>"#,
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:t>1</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#
    );
    let xml = document(body);
    let spans = crate::docx_patch::scan_paragraphs(&xml);
    let source = parse_source_paragraph(&xml, spans[0].start, spans[0].end);
    assert_eq!(source.display_text, "old alpha inserted1");
    let original = single_comment_zip(&xml)?;
    let model = vec![source.display_text.replace("alpha", "omega")];
    let outcome = crate::docx_patch::patch_docx(&original, &model)
        .map_err(|error| error.code().to_string())?;
    assert!(outcome.patched(), "refused: {}", outcome.report.warning_codes());
    let bytes = outcome.bytes.ok_or("patched package expected")?;
    let patched_xml = crate::ooxml::main_document_xml(&bytes)?;
    for expected in [
        r#"<w:ins w:id="5" w:author="Rev Author" w:date="2026-02-03T04:05:06Z">"#,
        r#"<w:del w:id="6" w:author="Rev Author" w:date="2026-02-03T04:05:06Z">"#,
        r#"<w:delText>deleted ghost</w:delText>"#,
        r#"<w:fldChar w:fldCharType="begin"/>"#,
        r#"<w:fldChar w:fldCharType="separate"/>"#,
        r#"<w:fldChar w:fldCharType="end"/>"#,
        "omega",
    ] {
        assert!(patched_xml.contains(expected), "missing {expected} in {patched_xml}");
    }
    assert!(!patched_xml.contains(" alpha "), "untracked token not edited: {patched_xml}");
    validate_review_pairing(&patched_xml)?;
    Ok(())
}

#[test]
fn insertion_around_comment_anchor_stays_outside_the_anchor() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>clause</w:t></w:r>"#,
        r#"<w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#
    ));
    let original = single_comment_zip(&xml)?;
    for edited in ["[EDIT] clause", "clause[EDIT] "] {
        let outcome = crate::docx_patch::patch_docx_with_content(
            &original,
            &[edited.to_string()],
            &format!("<p>{edited}</p>"),
        )
        .map_err(|error| error.code().to_string())?;
        assert!(outcome.patched(), "edit {edited:?} refused: {}", outcome.report.warning_codes());
        let bytes = outcome.bytes.ok_or("patched bytes")?;
        let patched_xml = crate::ooxml::main_document_xml(&bytes)?;
        let spans = crate::docx_patch::scan_paragraphs(&patched_xml);
        let source = parse_source_paragraph(&patched_xml, spans[0].start, spans[0].end);
        assert_eq!(source.display_text, edited);
        let start = source
            .markers
            .iter()
            .find(|marker| marker.name.ends_with("commentRangeStart"))
            .ok_or("missing comment start")?;
        let end = source
            .markers
            .iter()
            .find(|marker| marker.name.ends_with("commentRangeEnd"))
            .ok_or("missing comment end")?;
        let anchored = &source.display_text[start.offset..end.offset];
        assert_eq!(anchored, "clause", "anchor swallowed inserted text: {patched_xml}");
        assert_eq!(
            source
                .markers
                .iter()
                .filter(|marker| marker.name.ends_with("commentReference"))
                .count(),
            1
        );
    }
    Ok(())
}

#[test]
fn selection_crossing_tracked_revision_is_refused_and_keeps_original() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">base </w:t></w:r>"#,
        r#"<w:ins w:id="5" w:author="Rev Author" w:date="2026-02-03T04:05:06Z"><w:r><w:t>inserted</w:t></w:r></w:ins>"#,
        r#"<w:r><w:t xml:space="preserve"> tail</w:t></w:r></w:p>"#
    ));
    let original = base_zip(&xml)?;
    let outcome = crate::docx_patch::patch_docx(&original, &["base changed tail".to_string()])
        .map_err(|error| error.code().to_string())?;
    assert!(!outcome.patched(), "crossing a tracked revision must be refused");
    assert_eq!(outcome.bytes, None);
    assert!(outcome.report.is_refused());
    assert!(outcome.report.warning_codes().contains("docx_preservation_conflict"));
    let detail = outcome
        .report
        .warnings
        .iter()
        .find_map(|warning| match warning {
            crate::docx_patch::DocxPatchWarning::PreservationConflict { detail } => {
                Some(detail.clone())
            }
            _ => None,
        })
        .ok_or("missing PreservationConflict warning")?;
    assert!(
        detail.contains("tracked revision") || detail.contains("crosses"),
        "unexpected warning: {detail}"
    );
    Ok(())
}

#[test]
fn moved_comment_and_accepted_insertion_fail_package_fidelity() -> Result<(), String> {
    let before_body = concat!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>same</w:t></w:r><w:commentRangeEnd w:id="0"/>"#,
        r#"<w:r><w:commentReference w:id="0"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> same same</w:t></w:r></w:p>"#
    );
    let after_body = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">same </w:t></w:r>"#,
        r#"<w:commentRangeStart w:id="0"/><w:r><w:t>same</w:t></w:r><w:commentRangeEnd w:id="0"/>"#,
        r#"<w:r><w:commentReference w:id="0"/></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> same</w:t></w:r></w:p>"#
    );
    let before_doc = document(before_body);
    let after_doc = document(after_body);
    let before_spans = crate::docx_patch::scan_paragraphs(&before_doc);
    let after_spans = crate::docx_patch::scan_paragraphs(&after_doc);
    let before_text = parse_source_paragraph(&before_doc, before_spans[0].start, before_spans[0].end);
    let after_text = parse_source_paragraph(&after_doc, after_spans[0].start, after_spans[0].end);
    assert_eq!(before_text.display_text, after_text.display_text);
    let before_zip = single_comment_zip(&before_doc)?;
    let after_zip = single_comment_zip(&after_doc)?;
    let errors = validate_package_fidelity(&before_zip, &after_zip)
        .err()
        .ok_or("moving a comment by one repeated token must fail")?;
    assert!(
        errors
            .iter()
            .any(|error| error.contains("commentRangeStart") || error.contains("moved")),
        "unexpected comment move errors: {errors:?}"
    );

    let insertion_before = document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Clause </w:t></w:r>"#,
        r#"<w:ins w:id="9" w:author="Reviewer Two" w:date="2026-02-01T00:00:00Z"><w:r><w:t>inserted</w:t></w:r></w:ins>"#,
        r#"<w:r><w:t xml:space="preserve"> tail</w:t></w:r></w:p>"#
    ));
    let insertion_after = document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Clause </w:t></w:r>"#,
        r#"<w:r><w:t>inserted</w:t></w:r>"#,
        r#"<w:r><w:t xml:space="preserve"> tail</w:t></w:r></w:p>"#
    ));
    let before_spans = crate::docx_patch::scan_paragraphs(&insertion_before);
    let after_spans = crate::docx_patch::scan_paragraphs(&insertion_after);
    let before_final = parse_source_paragraph(
        &insertion_before,
        before_spans[0].start,
        before_spans[0].end,
    );
    let after_final = parse_source_paragraph(&insertion_after, after_spans[0].start, after_spans[0].end);
    assert_eq!(before_final.display_text, after_final.display_text);
    let errors = validate_package_fidelity(
        &base_zip(&insertion_before)?,
        &base_zip(&insertion_after)?,
    )
    .err()
    .ok_or("accepted insertion with identical Final text must fail")?;
    assert!(
        errors
            .iter()
            .any(|error| error.contains("tracked revision changed")),
        "unexpected accepted insertion errors: {errors:?}"
    );
    let drifted_before = single_comment_zip_with_author(&before_doc, "Author One")?;
    let drifted_after = single_comment_zip_with_author(&before_doc, "Author Drift")?;
    let errors = validate_package_fidelity(&drifted_before, &drifted_after)
        .err()
        .ok_or("comment author drift must fail")?;
    assert!(
        errors.iter().any(|error| error.contains("word/comments.xml")),
        "unexpected author drift errors: {errors:?}"
    );
    let deleted_before = document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Clause </w:t></w:r>"#,
        r#"<w:del w:id="4" w:author="Reviewer One" w:date="2026-02-01T00:00:00Z"><w:r><w:delText>old </w:delText></w:r></w:del></w:p>"#
    ));
    let deleted_after = document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Clause </w:t></w:r>"#,
        r#"<w:del w:id="4" w:author="Reviewer One" w:date="2026-02-01T00:00:00Z"><w:r><w:delText>newer </w:delText></w:r></w:del></w:p>"#
    ));
    let errors = validate_package_fidelity(&base_zip(&deleted_before)?, &base_zip(&deleted_after)?)
        .err()
        .ok_or("altered deleted text must fail")?;
    assert!(
        errors.iter().any(|error| error.contains("tracked revision changed")),
        "unexpected altered deletion errors: {errors:?}"
    );
    Ok(())
}

