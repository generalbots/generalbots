//! D04 — style inheritance and explicit toggle-state parsing.

use super::*;
use crate::docx_fidelity::fields::ToggleState;
use crate::docx_fidelity::source::parse_source_paragraph_with_styles;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

const STYLES: &str = concat!(
    r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:docDefaults><w:rPrDefault><w:rPr><w:b w:val="0"/></w:rPr></w:rPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/>"#,
    r#"<w:rPr><w:b/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="BaseBold"><w:rPr><w:b/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="BoldChar">"#,
    r#"<w:basedOn w:val="BaseBold"/></w:style>"#,
    r#"<w:style w:type="character" w:styleId="UnboldChar">"#,
    r#"<w:basedOn w:val="BaseBold"/><w:rPr><w:b w:val="0"/></w:rPr></w:style>"#,
    r#"</w:styles>"#
);

#[test]
fn style_table_resolves_default_paragraph_character_and_based_on() {
    let table = StyleTable::from_xml(STYLES);
    assert_eq!(table.style_bold("Heading1"), Some(true));
    assert_eq!(table.style_bold("BaseBold"), Some(true));
    assert_eq!(table.style_bold("BoldChar"), Some(true));
    assert_eq!(table.style_bold("UnboldChar"), Some(false));
    assert_eq!(table.style_bold("MissingStyle"), None);
    assert!(!table.resolve_bold(None, None), "docDefaults disables bold");
    assert!(table.resolve_bold(Some("Heading1"), None));
    assert!(table.resolve_bold(None, Some("BoldChar")));
    assert!(!table.resolve_bold(Some("Heading1"), Some("UnboldChar")));
}

#[test]
fn source_parser_distinguishes_missing_inherited_explicit_on_and_off() -> Result<(), String> {
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="BoldChar"/><w:rFonts w:ascii="Calibri"/><w:sz w:val="24"/><w:lang w:val="en-US"/></w:rPr>"#,
        r#"<w:t>inherited</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="BoldChar"/><w:b w:val="0"/></w:rPr>"#,
        r#"<w:t>off</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:b/></w:rPr><w:t>on</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="UnboldChar"/></w:rPr><w:t>styleoff</w:t></w:r>"#,
        r#"</w:p>"#
    );
    let xml = format!(r#"<w:document {W_NS}><w:body>{body}</w:body></w:document>"#);
    let table = StyleTable::from_xml(STYLES);
    let spans = crate::docx_patch::scan_paragraphs(&xml);
    let span = spans.first().ok_or("paragraph span")?;
    let source = parse_source_paragraph_with_styles(&xml, span.start, span.end, &table);
    let runs = &source.runs;
    assert_eq!(runs.len(), 4);

    assert_eq!(runs[0].bold_state, ToggleState::Missing);
    assert!(runs[0].style.bold, "missing b inherits Heading1/BoldChar");
    assert_eq!(runs[1].bold_state, ToggleState::Off);
    assert!(!runs[1].style.bold, "explicit off overrides BoldChar");
    assert_eq!(runs[2].bold_state, ToggleState::On);
    assert!(runs[2].style.bold);
    assert_eq!(runs[3].bold_state, ToggleState::Missing);
    assert!(!runs[3].style.bold, "UnboldChar overrides paragraph style");
    Ok(())
}

#[test]
fn style_table_rejects_based_on_cycles_without_looping() {
    let xml = concat!(
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="character" w:styleId="A"><w:basedOn w:val="B"/>"#,
        r#"<w:rPr><w:b/></w:rPr></w:style>"#,
        r#"<w:style w:type="character" w:styleId="B"><w:basedOn w:val="A"/></w:style>"#,
        r#"</w:styles>"#
    );
    let table = StyleTable::from_xml(xml);
    assert_eq!(table.style_bold("A"), Some(true));
}
