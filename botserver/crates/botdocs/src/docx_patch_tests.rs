//! #3263 — the paragraph contract: untouched paragraphs keep every byte, a
//! changed paragraph is re-emitted at run level, and anything unsafe is
//! refused with a typed warning instead of being regenerated.

use super::*;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml""#
);

fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NAMESPACES}><w:body>{body}<w:sectPr/></w:body></w:document>"#
    )
}

fn package(xml: &str) -> Result<Vec<u8>, String> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in [
        ("[Content_Types].xml", "<Types/>"),
        ("word/styles.xml", "<w:styles/>"),
        (DOCUMENT_PART, xml),
    ] {
        writer
            .start_file(name, options)
            .map_err(|error| format!("start {name}: {error}"))?;
        writer
            .write_all(content.as_bytes())
            .map_err(|error| format!("write {name}: {error}"))?;
    }
    let cursor = writer.finish().map_err(|error| format!("finish: {error}"))?;
    Ok(cursor.into_inner())
}

fn fragments(xml: &str) -> Vec<String> {
    let spans = scan_paragraphs(xml);
    spans
        .iter()
        .map(|span| xml[span.start..span.end].to_string())
        .collect()
}

fn model(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_string()).collect()
}

/// Two styled runs in the middle paragraph: the bold `20%` must survive the
/// edit of the number around it.
const FORMATTED: &str = concat!(
    r#"<w:p w:rsidR="00A1"><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
    r#"<w:r><w:t xml:space="preserve">Revenue grew </w:t></w:r>"#,
    r#"<w:r><w:rPr><w:b/></w:rPr><w:t>20%</w:t></w:r>"#,
    r#"<w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve"> in Q3</w:t></w:r></w:p>"#
);

fn formatted_document() -> (String, Vec<String>) {
    let body = format!(
        "{}{FORMATTED}{}",
        "<w:p><w:r><w:t>Intro</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>Outro</w:t></w:r></w:p>"
    );
    let xml = document(&body);
    let model = model(&["Intro", "Revenue grew 20% in Q3", "Outro"]);
    (xml, model)
}

#[test]
fn untouched_paragraphs_keep_their_bytes() -> Result<(), String> {
    let (xml, model) = formatted_document();
    let (patched, report) = patch_document_xml(&xml, &model);
    let patched = patched.ok_or("an unchanged text list must not be refused")?;

    assert_eq!(patched, xml, "an untouched save must splice nothing");
    assert_eq!(report.preserved, 3);
    assert_eq!(report.re_emitted, 0);
    assert!(!report.is_refused(), "no warnings for a clean patch");
    Ok(())
}

#[test]
fn single_edited_paragraph_changes_only_that_paragraph() -> Result<(), String> {
    let (xml, _) = formatted_document();
    let before = fragments(&xml);
    let model = model(&["Intro", "Revenue grew 21% in Q3", "Outro"]);

    let (patched, report) = patch_document_xml(&xml, &model);
    let patched = patched.ok_or("a single edited paragraph must patch")?;
    let after = fragments(&patched);

    assert_eq!(after.len(), before.len(), "the paragraph list must not change");
    assert_eq!(after[0], before[0], "paragraph 1 is untouched");
    assert_eq!(after[2], before[2], "paragraph 3 is untouched");
    assert_ne!(after[1], before[1], "the edited paragraph must change");

    assert!(
        after[1].contains(r#"<w:rPr><w:b/></w:rPr><w:t>21%</w:t>"#),
        "the bold run must keep its rPr and receive the new number: {}",
        after[1]
    );
    assert!(
        after[1].contains(r#"<w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#),
        "paragraph properties must survive"
    );
    assert!(
        after[1].contains(r#"<w:t xml:space="preserve"> in Q3</w:t>"#),
        "the unchanged suffix keeps its italic run"
    );
    assert!(
        after[1].contains(r#"<w:t xml:space="preserve">Revenue grew </w:t>"#),
        "the unchanged prefix keeps its plain run"
    );

    assert_eq!(report.preserved, 2);
    assert_eq!(report.re_emitted, 1);
    Ok(())
}

#[test]
fn whitespace_only_model_change_is_not_rewritten() -> Result<(), String> {
    let (xml, _) = formatted_document();
    let model = model(&["Intro", "  Revenue   grew 20% in Q3 ", "Outro"]);

    let (patched, report) = patch_document_xml(&xml, &model);
    let patched = patched.ok_or("a whitespace-only change must patch cleanly")?;

    assert_eq!(patched, xml, "reformatted whitespace must not rewrite a run");
    assert_eq!(report.preserved, 3);
    assert_eq!(report.re_emitted, 0);
    Ok(())
}

#[test]
fn style_only_edit_returns_the_untouched_package() -> Result<(), String> {
    let (xml, model) = formatted_document();
    let original = package(&xml)?;

    let outcome = patch_docx(&original, &model).map_err(|error| error.code().to_string())?;
    assert!(outcome.patched());
    assert_eq!(
        outcome.bytes.ok_or("a preserved package must come back")?,
        original,
        "with no text change the package must be byte-identical"
    );
    assert_eq!(outcome.report.re_emitted, 0);
    Ok(())
}

#[test]
fn paragraph_count_drift_is_refused_with_a_warning() -> Result<(), String> {
    let (xml, _) = formatted_document();
    let model = model(&["Intro", "Outro"]);

    let (patched, report) = patch_document_xml(&xml, &model);
    assert!(patched.is_none(), "drift must never be patched positionally");
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::ParagraphCountDrift {
            source: 3,
            model: 2
        }]
    );
    assert_eq!(report.warning_codes(), "paragraph_count_drift");
    assert!(report.summary().contains("0 paragraph(s) preserved"));
    Ok(())
}

#[test]
fn a_dirty_paragraph_without_a_text_run_is_refused() -> Result<(), String> {
    // Text that the import model sees but no `w:t` run can carry: writing here
    // would mean guessing, so the patch is refused instead.
    let xml = document(r#"<w:p><w:r><m:t>equation-only</m:t></w:r></w:p>"#);
    let (patched, report) = patch_document_xml(&xml, &model(&["changed"]));

    assert!(patched.is_none());
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::UnpatchableParagraph { paragraph: 0 }]
    );
    Ok(())
}

/// A body paragraph that hosts a textbox must not swallow the textbox text,
/// and the body paragraph after it must not shift by an index.
#[test]
fn textbox_paragraphs_are_indexed_separately() -> Result<(), String> {
    let hosted = concat!(
        r#"<w:p w:rsidR="00B2"><w:r><w:t>Host text</w:t></w:r><w:r>"#,
        r#"<mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wps:txbx>"#,
        r#"<w:txbxContent><w:p><w:r><w:t>Choice note</w:t></w:r></w:p></w:txbxContent>"#,
        r#"</wps:txbx></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape><v:textbox>"#,
        r#"<w:txbxContent><w:p><w:r><w:t>Fallback note</w:t></w:r></w:p></w:txbxContent>"#,
        r#"</v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent>"#,
        r#"</w:r></w:p>"#
    );
    let body = format!("<w:p><w:r><w:t>First</w:t></w:r></w:p>{hosted}<w:p><w:r><w:t>Last</w:t></w:r></w:p>");
    let xml = document(&body);
    let before = fragments(&xml);
    assert_eq!(before.len(), 5, "three body + two textbox paragraphs");

    let model = model(&[
        "First",
        "Host text",
        "Choice note",
        "Fallback note",
        "Last edited",
    ]);
    let (patched, report) = patch_document_xml(&xml, &model);
    let patched = patched.ok_or("the body paragraph must patch")?;
    let after = fragments(&patched);

    assert_eq!(after.len(), before.len());
    for index in 0..4 {
        assert_eq!(
            after[index], before[index],
            "paragraph {index} is untouched, textbox content included"
        );
    }
    assert_ne!(after[4], before[4], "the last body paragraph is edited");
    assert!(after[1].contains("Host text"));
    assert_eq!(report.preserved, 4);
    assert_eq!(report.re_emitted, 1);
    Ok(())
}

#[test]
fn comment_bookmark_field_and_revision_anchors_survive() -> Result<(), String> {
    let paragraph = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Body"/></w:pPr>"#,
        r#"<w:bookmarkStart w:id="7" w:name="mark"/><w:commentRangeStart w:id="1"/>"#,
        r#"<w:r><w:t>Old claim</w:t></w:r><w:commentRangeEnd w:id="1"/>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:commentReference w:id="1"/></w:r>"#,
        r#"<w:bookmarkEnd w:id="7"/>"#,
        r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t>3</w:t></w:r></w:fldSimple>"#,
        r#"<w:ins w:id="9" w:author="Ana"><w:r><w:t>added</w:t></w:r></w:ins></w:p>"#
    );
    let xml = document(paragraph);
    // The model text is the paragraph's visible runs: "Old claim3added".
    let (patched, report) = patch_document_xml(&xml, &model(&["New claim3added"]));
    let patched = patched.ok_or("the anchor paragraph must patch")?;

    for anchor in [
        r#"<w:bookmarkStart w:id="7" w:name="mark"/>"#,
        r#"<w:bookmarkEnd w:id="7"/>"#,
        r#"<w:commentRangeStart w:id="1"/>"#,
        r#"<w:commentRangeEnd w:id="1"/>"#,
        r#"<w:commentReference w:id="1"/>"#,
        r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t>3</w:t></w:r></w:fldSimple>"#,
        r#"<w:ins w:id="9" w:author="Ana">"#,
        r#"<w:pStyle w:val="Body"/>"#,
    ] {
        assert!(patched.contains(anchor), "anchor lost: {anchor}\n{patched}");
    }
    assert!(patched.contains("New claim"));
    assert!(!patched.contains("Old claim"));
    assert_eq!(report.re_emitted, 1);
    Ok(())
}

#[test]
fn hyperlink_wrapper_and_its_run_survive() -> Result<(), String> {
    let paragraph = concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Read </w:t></w:r>"#,
        r#"<w:hyperlink r:id="rId4"><w:r><w:rPr><w:u w:val="single"/></w:rPr>"#,
        r#"<w:t>the report</w:t></w:r></w:hyperlink></w:p>"#
    );
    let xml = document(paragraph);
    let (patched, _) = patch_document_xml(&xml, &model(&["Read the annual report"]));
    let patched = patched.ok_or("the hyperlink paragraph must patch")?;

    assert!(
        patched.contains(r#"<w:hyperlink r:id="rId4">"#),
        "the hyperlink wrapper must stay: {patched}"
    );
    assert!(
        patched.contains(r#"<w:rPr><w:u w:val="single"/></w:rPr>"#),
        "the link run keeps its underline: {patched}"
    );
    Ok(())
}

/// #2457 — the real Word resume (styled runs, tables, sections): editing one
/// paragraph must leave every other paragraph fragment byte-identical.
#[test]
fn real_resume_edit_changes_exactly_one_paragraph() -> Result<(), String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../../bottest/tests/fixtures/office-fidelity/Alex_Rivera_Resume_Futuristic.docx",
    );
    let Ok(original) = std::fs::read(&path) else {
        return Ok(());
    };
    let xml = read_document_part(&original).map_err(|error| error.code().to_string())?;
    let parsed = crate::ooxml::load_docx_preserving(&original)
        .map_err(|error| format!("fixture parses: {error}"))?;
    let html = crate::storage_core::paragraphs_inner_html_to_html(
        &parsed
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.html.clone())
            .collect::<Vec<_>>(),
    );
    let mut model = crate::storage_core::html_to_paragraphs(&html);
    let edited = 4.min(model.len().saturating_sub(1));
    let Some(target) = model.get_mut(edited) else {
        return Ok(());
    };
    *target = format!("{target} edited");

    let before = fragments(&xml);
    let (patched, report) = patch_document_xml(&xml, &model);
    let patched = patched.ok_or_else(|| {
        format!(
            "the real resume must patch, warnings: {}",
            report.warning_codes()
        )
    })?;
    let after = fragments(&patched);

    let changed: Vec<usize> = before
        .iter()
        .enumerate()
        .filter(|(index, fragment)| after.get(*index) != Some(*fragment))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        changed.len(),
        1,
        "exactly one paragraph may change, changed: {changed:?}"
    );
    assert_eq!(report.preserved, model.len() - 1);
    assert_eq!(report.re_emitted, 1);
    Ok(())
}

#[test]
fn page_break_paragraph_is_preserved_and_does_not_block_other_edits() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:r><w:t>Intro</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:lang w:val="pt-BR"/></w:rPr><w:t xml:space="preserve">Before page </w:t></w:r>"#,
        r#"<w:r><w:rPr><w:lang w:val="pt-BR"/></w:rPr><w:br w:type="page"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>After</w:t></w:r></w:p>"#
    ));
    let page_break = r#"<w:r><w:rPr><w:lang w:val="pt-BR"/></w:rPr><w:br w:type="page"/></w:r>"#;

    let same_html = r#"<p>Intro</p><p>Before page </p><div class="gb-doc-page-break"></div><p>After</p>"#;
    let same_model = crate::storage_core::html_to_paragraphs(same_html);
    let (same_xml, same_report) =
        patch_document_xml_with_content(&xml, &same_model, Some(same_html));
    let same_xml = same_xml.ok_or_else(|| {
        format!(
            "unchanged page-break paragraph refused: {}",
            same_report.warning_codes()
        )
    })?;
    assert_eq!(same_xml, xml, "an untouched page break must not rewrite anything");
    assert_eq!(same_report.preserved, 3);
    assert_eq!(same_report.warnings, Vec::new());

    let edited_html = r#"<p>Intro</p><p>Before page edited </p><div class="gb-doc-page-break"></div><p>After</p>"#;
    let edited_model = crate::storage_core::html_to_paragraphs(edited_html);
    let (edited_xml, edited_report) =
        patch_document_xml_with_content(&xml, &edited_model, Some(edited_html));
    let edited_xml = edited_xml.ok_or_else(|| {
        format!(
            "edit beside page break refused: {}",
            edited_report.warning_codes()
        )
    })?;
    assert_eq!(edited_report.warnings, Vec::new());
    assert_eq!(edited_report.re_emitted, 1);
    assert_eq!(edited_xml.matches(page_break).count(), 1, "{edited_xml}");
    assert!(
        edited_xml.contains(
            r#"<w:r><w:rPr><w:lang w:val="pt-BR"/></w:rPr><w:t xml:space="preserve">Before page edited </w:t></w:r>"#
        ),
        "the edited text keeps its run properties: {edited_xml}"
    );
    assert!(edited_xml.contains("<w:t>Intro</w:t>"), "{edited_xml}");
    assert!(edited_xml.contains("<w:t>After</w:t>"), "{edited_xml}");
    Ok(())
}

#[test]
fn plain_bold_run_escapes_once_and_keeps_hyperlink_bytes() -> Result<(), String> {
    let link = r#"<w:hyperlink r:id="rId4"><w:r><w:t>Link</w:t></w:r></w:hyperlink>"#;
    let xml = document(&format!(
        concat!(
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
            r#"<w:r><w:rPr><w:b/></w:rPr><w:t>Tax</w:t></w:r>{}</w:p>"#
        ),
        link
    ));
    let original = package(&xml)?;
    let outcome = patch_docx(&original, &model(&["Fee & VATLink"]))
        .map_err(|error| error.code().to_string())?;
    let patched = outcome
        .bytes
        .ok_or_else(|| outcome.report.warning_codes())?;
    let after = read_document_part(&patched).map_err(|error| error.code().to_string())?;
    assert!(after.contains(r#"<w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#));
    assert!(after.contains(r#"<w:r><w:rPr><w:b/></w:rPr><w:t>Fee &amp; VAT</w:t></w:r>"#));
    assert!(!after.contains("&amp;amp;"), "ampersand must be escaped once: {after}");
    assert!(after.contains(link), "adjacent hyperlink must stay byte-identical: {after}");
    let span = scan_paragraphs(&after).into_iter().next().ok_or("paragraph")?;
    let source = crate::docx_fidelity::parse_source_paragraph(&after, span.start, span.end);
    assert_eq!(source.display_text, "Fee & VATLink");
    Ok(())
}

#[test]
fn plain_replacement_refuses_structural_chars_and_boundary_crossings() -> Result<(), String> {
    let cases = [
        ("field", r#"<w:p><w:r><w:t>Pre</w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t>Post</w:t></w:r></w:p>"#, "PXst"),
        ("revision", r#"<w:p><w:r><w:t>base</w:t></w:r><w:ins w:id="1" w:author="A"><w:r><w:t>ins</w:t></w:r></w:ins><w:r><w:t>tail</w:t></w:r></w:p>"#, "changed"),
        ("tab", r#"<w:p><w:r><w:t>Left</w:t><w:tab/><w:t>Right</w:t></w:r></w:p>"#, "XX"),
        ("break", r#"<w:p><w:r><w:t>One</w:t><w:br/><w:t>Two</w:t></w:r></w:p>"#, "XX"),
        ("hyperlink", r#"<w:p><w:r><w:t>AB</w:t></w:r><w:hyperlink r:id="rId4"><w:r><w:t>CD</w:t></w:r></w:hyperlink></w:p>"#, "AXYD"),
        ("runs", r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>AB</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>CD</w:t></w:r></w:p>"#, "AXYD"),
        ("line", r#"<w:p><w:r><w:t>Tax</w:t></w:r></w:p>"#, "Fee\nVAT"),
        ("carriage return", r#"<w:p><w:r><w:t>Tax</w:t></w:r></w:p>"#, "Fee\rVAT"),
        ("tab new", r#"<w:p><w:r><w:t>Tax</w:t></w:r></w:p>"#, "Fee\tVAT"),
    ];
    for (label, body, replacement) in cases {
        let xml = document(body);
        let original = package(&xml)?;
        let outcome = patch_docx(&original, &model(&[replacement]))
            .map_err(|error| error.code().to_string())?;
        assert!(outcome.bytes.is_none() && outcome.report.is_refused(), "{label} must refuse");
        let (patched, _) = patch_document_xml(&xml, &model(&[replacement]));
        assert!(patched.is_none(), "{label} must leave the source unchanged");
    }
    Ok(())
}
