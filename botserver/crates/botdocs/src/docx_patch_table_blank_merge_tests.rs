//! Horizontal/vertical merge blank-cell geometry and typed-refusal tests.

use super::super::*;
use super::{blank_cell_package, NS};
use crate::docx_fidelity::validate_package_fidelity;

fn gridspan_blank_cell_document() -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document {NS}><w:body>"#,
            r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/>"#,
            r#"<w:tblW w:w="6000" w:type="dxa"/><w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:right w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"</w:tblBorders></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/>"#,
            r#"<w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/>"#,
            r#"<w:gridSpan w:val="2"/>"#,
            r#"<w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/>"#,
            r#"<w:tcBorders><w:bottom w:val="single" w:sz="8" w:space="0" w:color="445566"/></w:tcBorders>"#,
            r#"</w:tcPr><w:p><w:pPr><w:pStyle w:val="CellQuote"/></w:pPr></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Sibling right</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Bottom left</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/>"#,
            r#"<w:gridSpan w:val="2"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Bottom wide</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"</w:tbl>"#,
            r#"<w:p><w:r><w:t>After</w:t></w:r></w:p>"#,
            r#"</w:body></w:document>"#
        ),
        NS = NS
    )
}

#[test]
fn blank_cell_in_horizontal_gridspan_roundtrips_and_keeps_table_xml() -> Result<(), String> {
    let xml = gridspan_blank_cell_document();
    let original = blank_cell_package(&xml)?;
    let baseline = crate::storage_docx::convert_docx_to_html(&original)?;
    assert!(
        baseline.contains(r#"colspan="2""#),
        "gridSpan imported as colspan: {baseline}"
    );
    assert!(
        baseline.contains(r#"data-grid-span="2""#),
        "gridSpan metadata present: {baseline}"
    );
    assert_eq!(
        baseline.matches("<p><br></p>").count(),
        1,
        "fixture has one blank cell paragraph: {baseline}"
    );

    let typed_html = baseline.replace("<p><br></p>", "<p>Wide typed</p>");
    assert_ne!(typed_html, baseline);
    let typed_model = crate::storage_core::html_to_paragraphs(&typed_html);
    let typed = patch_docx_with_content(&original, &typed_model, &typed_html)
        .map_err(|error| error.code().to_string())?;
    let typed_bytes = typed
        .bytes
        .ok_or_else(|| format!("gridSpan blank-to-text refused: {}", typed.report.warning_codes()))?;
    assert!(typed.report.warnings.is_empty());
    assert_eq!(typed.report.re_emitted, 1);
    validate_package_fidelity(&original, &typed_bytes).map_err(|errors| errors.join("; "))?;

    let typed_xml = crate::ooxml::main_document_xml(&typed_bytes)?;
    assert!(
        typed_xml.contains(
            r#"<w:p><w:pPr><w:pStyle w:val="CellQuote"/></w:pPr><w:r><w:t>Wide typed</w:t></w:r></w:p>"#
        ),
        "typed text inserted in merged cell paragraph: {typed_xml}"
    );
    assert_eq!(
        typed_xml.matches(r#"<w:gridSpan w:val="2"/>"#).count(),
        2,
        "both horizontal merges stay intact: {typed_xml}"
    );
    assert_eq!(
        typed_xml.matches("<w:tr>").count(),
        xml.matches("<w:tr>").count()
    );
    assert_eq!(
        typed_xml.matches("<w:tc>").count(),
        xml.matches("<w:tc>").count()
    );
    assert_eq!(
        typed_xml.matches("<w:p").count(),
        xml.matches("<w:p").count()
    );
    for preserved in [
        r#"<w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/>"#,
        r#"<w:tcBorders><w:bottom w:val="single" w:sz="8" w:space="0" w:color="445566"/></w:tcBorders>"#,
        r#"<w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/>"#,
        r#"<w:tblStyle w:val="TableGrid"/>"#,
        r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Sibling right</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Bottom wide</w:t></w:r></w:p></w:tc>"#,
    ] {
        assert!(typed_xml.contains(preserved), "lost {preserved}: {typed_xml}");
    }

    let reopened = crate::storage_docx::convert_docx_to_html(&typed_bytes)?;
    assert!(reopened.contains("Wide typed"), "reopen sees merged cell edit: {reopened}");
    assert!(reopened.contains(r#"colspan="2""#), "reopen keeps gridSpan: {reopened}");
    let cleared_html = reopened.replace("<p>Wide typed</p>", "<p><br></p>");
    let cleared_model = crate::storage_core::html_to_paragraphs(&cleared_html);
    let cleared = patch_docx_with_content(&typed_bytes, &cleared_model, &cleared_html)
        .map_err(|error| error.code().to_string())?;
    let cleared_bytes = cleared
        .bytes
        .ok_or_else(|| format!("gridSpan text-to-blank refused: {}", cleared.report.warning_codes()))?;
    assert!(cleared.report.warnings.is_empty());
    assert_eq!(cleared.report.re_emitted, 1);
    let cleared_xml = crate::ooxml::main_document_xml(&cleared_bytes)?;
    assert!(!cleared_xml.contains("Wide typed"), "typed text cleared: {cleared_xml}");
    assert_eq!(
        cleared_xml.matches(r#"<w:gridSpan w:val="2"/>"#).count(),
        2,
        "horizontal merges survive clear: {cleared_xml}"
    );
    assert!(
        cleared_xml.contains(
            r#"<w:p><w:pPr><w:pStyle w:val="CellQuote"/></w:pPr></w:p>"#
        ),
        "blank paragraph style survives clear: {cleared_xml}"
    );
    assert!(cleared_xml.contains("Bottom wide"), "sibling merged cell untouched");
    assert!(cleared_xml.contains("Sibling right"), "sibling cell untouched");
    let blank_again = crate::storage_docx::convert_docx_to_html(&cleared_bytes)?;
    assert!(blank_again.contains("<p><br></p>"), "{blank_again}");
    assert!(blank_again.contains(r#"colspan="2""#), "{blank_again}");
    Ok(())
}

#[test]
fn blank_cell_edit_refuses_merge_shape_mismatch_and_unpaired_vmerge() -> Result<(), String> {
    let gridspan_xml = format!(
        concat!(
            r#"<w:document {NS}><w:body><w:tbl><w:tblGrid>"#,
            r#"<w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/>"#,
            r#"</w:tblGrid><w:tr>"#,
            r#"<w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:tcPr/><w:p><w:r><w:t>Sibling</w:t></w:r></w:p></w:tc>"#,
            r#"</w:tr></w:tbl></w:body></w:document>"#
        ),
        NS = NS
    );
    let baseline = "<p>Before</p><table><tbody><tr><td><p><br></p></td><td><p>Sibling</p></td></tr></tbody></table><p>After</p>";
    let actual = "<p>Before</p><table><tbody><tr><td><p>Typed</p></td><td><p>Sibling</p></td></tr></tbody></table><p>After</p>";
    let error = super::super::tables::plan_table_edits(&gridspan_xml, actual, Some(baseline))
        .err()
        .ok_or("gridSpan shape mismatch must refuse")?;
    assert_eq!(error, DocxPatchWarning::TableStructureChange { table: 0 });

    let orphan_vmerge_xml = format!(
        concat!(
            r#"<w:document {NS}><w:body><w:tbl><w:tblGrid>"#,
            r#"<w:gridCol w:w="3000"/><w:gridCol w:w="3000"/>"#,
            r#"</w:tblGrid><w:tr>"#,
            r#"<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:tcPr/><w:p/></w:tc>"#,
            r#"</w:tr></w:tbl></w:body></w:document>"#
        ),
        NS = NS
    );
    let orphan_baseline = "<p>Before</p><table><tbody><tr><td><p><br></p></td><td><p><br></p></td></tr></tbody></table><p>After</p>";
    let orphan_actual = "<p>Before</p><table><tbody><tr><td><p>Typed</p></td><td><p><br></p></td></tr></tbody></table><p>After</p>";
    let error = super::super::tables::plan_table_edits(
        &orphan_vmerge_xml,
        orphan_actual,
        Some(orphan_baseline),
    )
    .err()
    .ok_or("unpaired vMerge cell mapping must refuse")?;
    assert_eq!(error, DocxPatchWarning::TableStructureChange { table: 0 });

    let restart_xml = format!(
        concat!(
            r#"<w:document {NS}><w:body><w:tbl><w:tblGrid>"#,
            r#"<w:gridCol w:w="3000"/>"#,
            r#"</w:tblGrid><w:tr>"#,
            r#"<w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p/></w:tc>"#,
            r#"</w:tr></w:tbl></w:body></w:document>"#
        ),
        NS = NS
    );
    let restart_baseline = "<p>Before</p><table><tbody><tr><td><p><br></p></td></tr></tbody></table><p>After</p>";
    let restart_actual = "<p>Before</p><table><tbody><tr><td><p>Typed</p></td></tr></tbody></table><p>After</p>";
    let error = super::super::tables::plan_table_edits(&restart_xml, restart_actual, Some(restart_baseline))
        .err()
        .ok_or("vMerge restart shape mismatch must refuse")?;
    assert_eq!(error, DocxPatchWarning::TableStructureChange { table: 0 });
    Ok(())
}

fn vmerge_blank_cell_document() -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document {NS}><w:body>"#,
            r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/>"#,
            r#"<w:tblW w:w="6000" w:type="dxa"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/>"#,
            r#"<w:vMerge w:val="restart"/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Top sibling</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/>"#,
            r#"<w:vMerge/></w:tcPr><w:p/></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Bottom sibling</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"</w:tbl>"#,
            r#"<w:p><w:r><w:t>After</w:t></w:r></w:p>"#,
            r#"</w:body></w:document>"#
        ),
        NS = NS
    )
}

#[test]
fn vertical_merge_blank_cell_edit_is_typed_refusal_and_package_untouched() -> Result<(), String> {
    let original = blank_cell_package(&vmerge_blank_cell_document())?;
    let baseline = crate::storage_docx::convert_docx_to_html(&original)?;
    assert!(
        baseline.contains(r#"data-vmerge="restart""#),
        "vMerge imported: {baseline}"
    );
    assert_eq!(
        baseline.matches("<p><br></p>").count(),
        1,
        "only the visible restart cell is blank: {baseline}"
    );
    let actual = baseline.replace("<p><br></p>", "<p>Typed in merge</p>");
    let model = crate::storage_core::html_to_paragraphs(&actual);
    let outcome = patch_docx_with_content(&original, &model, &actual)
        .map_err(|error| error.code().to_string())?;
    assert!(
        outcome.bytes.is_none(),
        "vertical merge blank-cell edit must not rewrite the package"
    );
    assert_eq!(
        outcome.report.warnings,
        vec![DocxPatchWarning::TableStructureChange { table: 0 }]
    );
    let reopened = crate::storage_docx::convert_docx_to_html(&original)?;
    assert_eq!(reopened, baseline, "original package table XML stayed byte-exact");
    Ok(())
}
