//! #3195 — OMML import/model expectations.

use super::*;

const INLINE_OMML: &str = concat!(
    r#"<m:r><m:t>E</m:t></m:r>"#,
    r#"<m:r><m:t>=</m:t></m:r>"#,
    r#"<m:f><m:num><m:r><m:t>m</m:t></m:r>"#,
    r#"<m:sSup><m:e><m:r><m:t>c</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:num>"#,
    r#"<m:den><m:r><m:t>2</m:t></m:r></m:den></m:f>"#,
);

const DISPLAY_OMML: &str = r#"<m:oMath><m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>i</m:t></m:r></m:e></m:nary></m:oMath>"#;

const UNKNOWN_OMML: &str = r#"<m:borderBox><m:e><m:r><m:t>x</m:t></m:r></m:e></m:borderBox>"#;

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#,
);

fn document_xml(body: &str) -> String {
    format!(r#"<?xml version="1.0"?><w:document {NAMESPACES}><w:body>{body}</w:body></w:document>"#)
}

fn mixed_document() -> String {
    document_xml(&format!(
        concat!(
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
            r#"<w:r><w:t>Formulas</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>Area: </w:t></w:r><m:oMath>{inline_math}</m:oMath>"#,
            r#"<w:r><w:t> units</w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell </w:t></w:r>"#,
            r#"<m:oMath>{inline_math}</m:oMath></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:p><m:oMathPara>{display_math}</m:oMathPara></w:p>"#,
        ),
        inline_math = INLINE_OMML,
        display_math = DISPLAY_OMML
    ))
}

#[test]
fn import_keeps_inline_equation_run() {
    let paragraph = format!(
        r#"<w:p><w:r><w:t>Area: </w:t></w:r><m:oMath>{INLINE_OMML}</m:oMath><w:r><w:t> units</w:t></w:r></w:p>"#
    );
    let html = paragraph_inline_html(&paragraph);

    assert!(html.starts_with("Area: "), "text before the equation: {html}");
    assert!(html.contains(r#"class="docs-eq docs-eq-inline""#));
    assert!(html.contains(&format!(r#"{OMML_ATTR}=""#)), "raw OMML is kept");
    assert!(html.contains("&lt;m:f&gt;"), "OMML attribute is escaped HTML");
    assert!(html.contains("<mfrac>"), "the editor gets MathML");
    assert!(html.trim_end().ends_with(" units"), "text after the equation");

    let (clean, blocks) = extract_equation_spans(&html);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].kind, MathKind::Inline);
    assert_eq!(blocks[0].omml, INLINE_OMML);
    assert!(matches!(blocks[0].nodes[2], MathNode::Fraction { .. }));
    assert!(blocks[0]
        .latex
        .as_deref()
        .unwrap_or_default()
        .contains("\\frac"));
    assert!(clean.contains(MATH_MARK));
    assert!(!clean.contains("mfrac"), "MathML never leaks into text");
}

#[test]
fn omml_round_trip_is_byte_identical() {
    let block = MathBlock::from_omml(INLINE_OMML, MathKind::Inline);
    let exported = block.to_docx_xml();
    assert_eq!(
        exported,
        format!("<m:oMath>{INLINE_OMML}</m:oMath>"),
        "the export wrapper must not rewrite the payload"
    );

    let reparsed = parse_document_math(&exported);
    assert_eq!(reparsed.len(), 1);
    assert_eq!(reparsed[0].omml, block.omml);
    assert_eq!(reparsed[0].nodes, block.nodes);
    assert_eq!(reparsed[0].kind, MathKind::Inline);
}

#[test]
fn display_equation_uses_omathpara() {
    let block = MathBlock::from_omml(
        &DISPLAY_OMML
            .replace("<m:oMath>", "")
            .replace("</m:oMath>", ""),
        MathKind::Display,
    );
    assert!(matches!(block.nodes[0], MathNode::Nary { .. }));
    assert!(block.to_docx_xml().starts_with("<m:oMathPara><m:oMath>"));
    assert!(block.to_docx_xml().ends_with("</m:oMath></m:oMathPara>"));
}

#[test]
fn unknown_construct_is_preserved_raw() {
    let block = MathBlock::from_omml(UNKNOWN_OMML, MathKind::Inline);
    let raw = block.nodes.iter().find_map(|node| match node {
        MathNode::Raw { omml } => Some(omml.as_str()),
        _ => None,
    });
    assert_eq!(raw, Some(UNKNOWN_OMML));
    assert!(block.latex.is_none(), "unsupported constructs have no LaTeX");
    assert!(block.to_docx_xml().contains("<m:borderBox>"));
}

#[test]
fn document_mixing_math_with_paragraphs_and_tables() {
    let xml = mixed_document();

    let blocks = parse_document_math(&xml);
    assert_eq!(blocks.len(), 3, "paragraph, table cell and display equation");
    assert_eq!(blocks[0].kind, MathKind::Inline);
    assert_eq!(blocks[1].kind, MathKind::Inline);
    assert_eq!(blocks[2].kind, MathKind::Display);

    let by_paragraph = document_paragraph_math(&xml);
    assert_eq!(by_paragraph.len(), 3, "table-cell math is not paragraph math");
    assert!(by_paragraph[0].is_empty(), "heading has no equation");
    assert_eq!(by_paragraph[1].len(), 1);
    assert_eq!(by_paragraph[2].len(), 1);
    assert_eq!(by_paragraph[2][0].kind, MathKind::Display);

    let cell = r#"<w:p><w:r><w:t>Cell </w:t></w:r><m:oMath>E=mc</m:oMath></w:p>"#;
    assert!(paragraph_inline_html(cell).contains("docs-eq"));
}

#[test]
fn editor_mathml_exports_as_omml() {
    let tag = r#"<span class="docs-eq" data-docs-eq-kind="inline" data-docs-eq-tex="\frac{a}{b}">"#;
    let inner = r#"<math><mfrac><mi>a</mi><mi>b</mi></mfrac></math></span>"#;
    let block = block_from_span(tag, inner).expect("span converts");
    assert_eq!(block.kind, MathKind::Inline);
    assert!(block.omml.contains("<m:f>"));
    assert_eq!(
        block.latex.as_deref(),
        Some("\\frac{a}{b}"),
        "the editor source is preferred over the reconstruction"
    );

    let reparsed = MathBlock::from_omml(&block.omml, MathKind::Inline);
    assert!(matches!(reparsed.nodes[0], MathNode::Fraction { .. }));
    assert_eq!(reparsed.plain_text(), "a/b");
}

#[test]
fn latex_only_span_falls_back_to_a_text_run() {
    let tag = r#"<span class="docs-eq" data-docs-eq-tex="\sqrt{x}">"#;
    let block = block_from_span(tag, "").expect("span converts");
    assert!(block.omml.contains("<m:t"));
    assert!(block.omml.contains("\\sqrt{x}"));
    assert_eq!(block.latex.as_deref(), Some("\\sqrt{x}"));
}

#[test]
fn math_block_carries_full_power_formula() {
    let block = MathBlock::from_omml(INLINE_OMML, MathKind::Inline);
    assert_eq!(block.plain_text(), "E=mc2/2");
    assert!(block.to_mathml().starts_with("<math"));
    assert!(block.to_mathml().contains("<mfrac>"));
    let html = block.span_html();
    assert!(html.contains(r#"role="math""#));
    assert!(html.contains(r#"data-docs-eq-kind="inline""#));
}

#[test]
fn paragraph_without_math_is_unchanged_html() {
    let paragraph = r#"<w:p><w:r><w:t>Plain &amp; simple</w:t></w:r></w:p>"#;
    assert_eq!(paragraph_inline_html(paragraph), "Plain &amp; simple");
}

/// The patch-save path rewrites text runs of a preserved package: equation
/// markup must not be re-emitted as literal text next to the surviving OMML.
#[test]
fn patch_paragraphs_exclude_equation_text() {
    let span = MathBlock::from_omml(INLINE_OMML, MathKind::Inline).span_html();
    let html = format!("<p>Area: {span} units</p>");
    let paragraphs = crate::storage_core::html_to_paragraphs(&html);

    assert_eq!(paragraphs.len(), 1);
    assert!(paragraphs[0].contains("Area:"));
    assert!(paragraphs[0].contains("units"));
    assert!(
        !paragraphs[0].contains(MATH_MARK),
        "the equation mark never reaches a w:t run"
    );
    assert!(
        !paragraphs[0].contains("mfrac"),
        "the MathML body is not paragraph text"
    );

    let math_only = format!("<p>{span}</p>");
    assert!(
        crate::storage_core::html_to_paragraphs(&math_only).is_empty(),
        "a math-only paragraph has no w:t run to patch"
    );
}
