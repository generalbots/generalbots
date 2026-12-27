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

/// Character properties with italic/underline inheritance and explicit offs.
const STYLES_EXTENDED: &str = concat!(
    r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:docDefaults><w:rPrDefault><w:rPr>"#,
    r#"<w:b w:val="0"/><w:i w:val="0"/><w:u w:val="none"/>"#,
    r#"</w:rPr></w:rPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="paragraph" w:styleId="HeadingEm"><w:rPr>"#,
    r#"<w:i/><w:u w:val="single"/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="BaseEm"><w:rPr>"#,
    r#"<w:i/><w:u w:val="single"/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="EmChar">"#,
    r#"<w:basedOn w:val="BaseEm"/></w:style>"#,
    r#"<w:style w:type="character" w:styleId="EmOffChar">"#,
    r#"<w:basedOn w:val="BaseEm"/><w:rPr><w:i w:val="0"/>"#,
    r#"<w:u w:val="none"/></w:rPr></w:style>"#,
    r#"</w:styles>"#
);

#[test]
fn style_table_resolves_italic_and_underline_inheritance() {
    let table = StyleTable::from_xml(STYLES_EXTENDED);
    assert_eq!(table.style_italic("HeadingEm"), Some(true));
    assert_eq!(table.style_underline("HeadingEm"), Some(true));
    assert_eq!(table.style_italic("EmChar"), Some(true));
    assert_eq!(table.style_underline("EmChar"), Some(true));
    assert_eq!(table.style_italic("EmOffChar"), Some(false));
    assert_eq!(table.style_underline("EmOffChar"), Some(false));
    assert_eq!(table.style_italic("MissingStyle"), None);
    assert_eq!(table.style_underline("MissingStyle"), None);
    assert!(!table.resolve_italic(None, None), "docDefaults disables italic");
    assert!(
        !table.resolve_underline(None, None),
        "docDefaults disables underline"
    );
    assert!(table.resolve_italic(Some("HeadingEm"), None));
    assert!(table.resolve_underline(Some("HeadingEm"), None));
    assert!(table.resolve_italic(None, Some("EmChar")));
    assert!(table.resolve_underline(None, Some("EmChar")));
    assert!(!table.resolve_italic(Some("HeadingEm"), Some("EmOffChar")));
    assert!(!table.resolve_underline(Some("HeadingEm"), Some("EmOffChar")));
}

#[test]
fn source_parser_distinguishes_italic_and_underline_states() -> Result<(), String> {
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="HeadingEm"/></w:pPr>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="EmChar"/><w:rFonts w:ascii="Calibri"/><w:sz w:val="24"/></w:rPr>"#,
        r#"<w:t>inherited</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="EmChar"/><w:i w:val="0"/><w:u w:val="none"/></w:rPr>"#,
        r#"<w:t>off</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:i/><w:u w:val="single"/></w:rPr><w:t>on</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="EmOffChar"/></w:rPr><w:t>styleoff</w:t></w:r>"#,
        r#"</w:p>"#
    );
    let xml = format!(r#"<w:document {W_NS}><w:body>{body}</w:body></w:document>"#);
    let table = StyleTable::from_xml(STYLES_EXTENDED);
    let spans = crate::docx_patch::scan_paragraphs(&xml);
    let span = spans.first().ok_or("paragraph span")?;
    let source = parse_source_paragraph_with_styles(&xml, span.start, span.end, &table);
    let runs = &source.runs;
    assert_eq!(runs.len(), 4);

    assert_eq!(runs[0].italic_state, ToggleState::Missing);
    assert_eq!(runs[0].underline_state, ToggleState::Missing);
    assert!(runs[0].style.italic && runs[0].style.underline);
    assert_eq!(runs[1].italic_state, ToggleState::Off);
    assert_eq!(runs[1].underline_state, ToggleState::Off);
    assert!(!runs[1].style.italic && !runs[1].style.underline);
    assert_eq!(runs[2].italic_state, ToggleState::On);
    assert_eq!(runs[2].underline_state, ToggleState::On);
    assert!(runs[2].style.italic && runs[2].style.underline);
    assert_eq!(runs[3].italic_state, ToggleState::Missing);
    assert_eq!(runs[3].underline_state, ToggleState::Missing);
    assert!(!runs[3].style.italic && !runs[3].style.underline);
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
