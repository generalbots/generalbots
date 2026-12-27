//! #3195 — export round-trip expectations: build a DOCX, read it back.

use super::*;
use crate::math_omml::{document_paragraph_math, parse_document_math, MathKind, MathNode, MATH_MARK, MATH_NS};
use crate::storage_core::escape_html;

const FRACTION_OMML: &str = concat!(
    r#"<m:r><m:t>E</m:t></m:r><m:r><m:t>=</m:t></m:r>"#,
    r#"<m:f><m:num><m:r><m:t>m</m:t></m:r></m:num>"#,
    r#"<m:den><m:r><m:t>2</m:t></m:r></m:den></m:f>"#,
);

const UNKNOWN_OMML: &str = r#"<m:borderBox><m:e><m:r><m:t>x</m:t></m:r></m:e></m:borderBox>"#;

fn span(kind: &str, omml: &str, tex: &str) -> String {
    format!(
        r#"<span class="docs-eq docs-eq-{kind}" contenteditable="false" role="math" data-docs-eq-kind="{kind}" data-docs-eq-omml="{}" data-docs-eq-tex="{}">x</span>"#,
        escape_html(omml),
        escape_html(tex)
    )
}

#[test]
fn export_writes_omml_into_docx() {
    let html = format!("<p>Area: {} units</p>", span("inline", FRACTION_OMML, "E=m/2"));
    let bytes = crate::storage_docx::convert_html_to_docx("Physics", &html).expect("export");
    let xml = document_xml_of(&bytes).expect("document part");

    assert!(
        xml.contains(&format!(r#"xmlns:m="{MATH_NS}""#)),
        "Word needs the math namespace declared"
    );
    assert!(xml.contains("<m:oMath>"), "equation element is written");
    assert!(!xml.contains(PLACEHOLDER_OPEN), "no placeholder leaks");

    let blocks = parse_document_math(&xml);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].kind, MathKind::Inline);
    assert_eq!(
        blocks[0].omml, FRACTION_OMML,
        "import → export must not rewrite the payload"
    );
    assert!(matches!(blocks[0].nodes[2], MathNode::Fraction { .. }));

    let imported = crate::ooxml::load_docx_preserving(&bytes).expect("package parses");
    assert!(
        imported
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.html.contains("docs-eq")),
        "the ordered importer keeps the equation in its paragraph"
    );
    let text = imported
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Area:"), "prose around the equation survives");
}

#[test]
fn display_equation_exports_as_omathpara() {
    let html = format!("<p>{}</p>", span("display", FRACTION_OMML, "E=m/2"));
    let bytes = crate::storage_docx::convert_html_to_docx("Physics", &html).expect("export");
    let xml = document_xml_of(&bytes).expect("document part");

    assert!(xml.contains("<m:oMathPara><m:oMath>"));
    let blocks = parse_document_math(&xml);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].kind, MathKind::Display);
}

#[test]
fn unknown_construct_survives_export() {
    let html = format!("<p>{}</p>", span("inline", UNKNOWN_OMML, "x"));
    let bytes = crate::storage_docx::convert_html_to_docx("Physics", &html).expect("export");
    let xml = document_xml_of(&bytes).expect("document part");

    let blocks = parse_document_math(&xml);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].omml, UNKNOWN_OMML);
    let raw = blocks[0].nodes.iter().find_map(|node| match node {
        MathNode::Raw { omml } => Some(omml.as_str()),
        _ => None,
    });
    assert_eq!(raw, Some(UNKNOWN_OMML), "unknown construct kept verbatim");
}

#[test]
fn document_mixing_math_with_paragraphs_and_tables_round_trips() {
    let html = format!(
        concat!(
            "<h1>Formulas</h1>",
            "<p>Area: {first} units</p>",
            "<table><tr><td>Cell {second}</td><td>plain</td></tr></table>",
            "<p>{third}</p>",
        ),
        first = span("inline", FRACTION_OMML, "E=m/2"),
        second = span("inline", UNKNOWN_OMML, "x"),
        third = span("display", FRACTION_OMML, "E=m/2"),
    );
    let bytes = crate::storage_docx::convert_html_to_docx("Mixed", &html).expect("export");
    let xml = document_xml_of(&bytes).expect("document part");

    for expected in ["Formulas", "Area:", "Cell", "plain"] {
        assert!(xml.contains(expected), "text `{expected}` must survive");
    }
    let blocks = parse_document_math(&xml);
    let kinds: Vec<MathKind> = blocks.iter().map(|block| block.kind).collect();
    assert_eq!(
        kinds,
        vec![MathKind::Inline, MathKind::Inline, MathKind::Display],
        "equations keep document order across paragraphs and table cells"
    );
    let grouped: usize = document_paragraph_math(&xml)
        .iter()
        .map(|group| group.len())
        .sum();
    assert_eq!(
        grouped, 2,
        "top-level paragraph grouping carries both body equations; table-cell math stays with its table"
    );
}

#[test]
fn unplaced_equation_is_appended_instead_of_dropped() {
    let source = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>text</w:t></w:r></w:p></w:body></w:document>"#;
    let blocks = vec![crate::math_omml::MathBlock::from_omml(
        FRACTION_OMML,
        MathKind::Inline,
    )];
    let patched = inject_math_markup(source, &blocks);

    assert!(patched.contains("<m:oMath>"));
    assert!(patched.contains(r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#));
    let body_end = patched.find("</w:body>").unwrap_or(patched.len());
    let math = patched.find("<m:oMath>").unwrap_or(usize::MAX);
    assert!(math < body_end, "the equation is inside the body");
    assert_eq!(parse_document_math(&patched).len(), 1);
}

#[test]
fn placeholder_text_splits_around_equations() {
    let text = format!("a{MATH_MARK}b{MATH_MARK}");
    let parts = split_math_text(&text);
    assert_eq!(
        parts,
        vec![
            MathTextPart::Text("a"),
            MathTextPart::Math,
            MathTextPart::Text("b"),
            MathTextPart::Math,
        ]
    );
    assert_eq!(placeholder(7), "[[GB-EQ-7]]");
}
