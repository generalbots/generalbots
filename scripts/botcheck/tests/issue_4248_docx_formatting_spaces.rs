//! Offline contract checks for #4248: formatting-only edits and significant
//! spaces must survive an imported paragraph patch, and an unrepresentable
//! edit must be refused instead of silently reported as preserved.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("botdocs source file")
}

#[test]
fn rich_html_patch_carries_formatting_and_exact_text() {
    let patch = read("botserver/crates/botdocs/src/docx_patch/mod.rs");
    assert!(patch.contains("content_html.map(crate::docx_fidelity::parse_editor_paragraphs)"));
    assert!(patch.contains("source.display_text == rich.text && source.styles == rich.styles"));
    assert!(patch.contains("crate::docx_fidelity::patch_rich_paragraph(xml, &source, rich)"));
    assert!(
        patch.contains("RichPatchResult::Splices(found) if !found.is_empty()"),
        "empty splices must not count as a represented edit"
    );
    assert!(
        patch.contains("source.runs.is_empty() || source.has_special_tokens")
            && patch.contains("UnpatchableParagraph { paragraph: slot }"),
        "formatting/spacing deltas the plain patch cannot express must refuse"
    );
    assert!(
        !patch.contains("new_text = rich.text.as_str();"),
        "rich formatting must never fall back to the normalised plain-path preserve"
    );

    let source = read("botserver/crates/botdocs/src/storage_docx_source.rs");
    let save_back = read("botserver/crates/botdocs/src/storage_save_back/write.rs");
    for text in [source.as_str(), save_back.as_str()] {
        assert!(text.contains("patch_docx_with_content("));
        assert!(text.contains("html_to_paragraphs("));
    }
    assert!(source.contains("&paragraphs,"));
    assert!(source.contains("content,"));
    assert!(save_back.contains("request.content,"));
}

#[test]
fn rich_parser_keeps_marks_css_marks_and_nbsp() {
    let rich = read("botserver/crates/botdocs/src/docx_fidelity/rich.rs");
    assert!(rich.contains(r#"text.replace("&nbsp;", "\u{00A0}")"#));
    for tag in [r#""b" | "strong""#, r#""i" | "em""#, r#""u""#] {
        assert!(rich.contains(tag), "rich parser must keep {tag}");
    }
    for marker in [
        "fn apply_inline_css(style: &mut CharStyle, tag: &str)",
        "tag_attribute(tag, \"style\")",
        "\"font-weight\"",
        "\"font-style\"",
        "\"text-decoration\" | \"text-decoration-line\"",
        "value.contains(\"underline\")",
    ] {
        assert!(rich.contains(marker), "CSS formatting marker missing: {marker}");
    }
}

#[test]
fn rich_patch_preserves_rpr_and_requires_xml_space() {
    let format = read("botserver/crates/botdocs/src/docx_fidelity/format.rs");
    for marker in [
        "fn modified_rpr(original_rpr: Option<&str>, source: CharStyle, target: CharStyle) -> String",
        "fn insert_rpr_property(rpr: &str, name: &str, addition: &str) -> String",
        "fn rpr_rank(name: &str) -> u8",
        "\"w:lang\" => 36",
        "remove_local_tag(&rpr, \"w:u\")",
        "content.contains('\\u{00A0}')",
        "content.contains(\"  \")",
        "xml:space=\\\"preserve\\\"",
    ] {
        assert!(format.contains(marker), "format fidelity marker missing: {marker}");
    }
    assert!(
        !format.contains("normalise("),
        "the rich patcher must diff exact text bytes, not normalised whitespace"
    );
    let runs = read("botserver/crates/botdocs/src/docx_patch/runs.rs");
    assert!(runs.contains("content.contains('\\u{00A0}')"));
    assert!(runs.contains("content.contains(\"  \")"));
    let fields = read("botserver/crates/botdocs/src/docx_fidelity/fields.rs");
    assert!(fields.contains("pub(crate) fn parse_rpr_properties(rpr: &str) -> (CharStyle, bool)"));
    assert!(fields.contains("\"w:u\" => style.underline = toggle_on(tag.body)"));
    let source = read("botserver/crates/botdocs/src/docx_fidelity/source.rs");
    assert!(source.contains("use crate::docx_fidelity::fields::{complex_field_depth_before, parse_rpr_properties};"));
}

#[test]
fn fallback_paragraph_import_keeps_run_emphasis() {
    let scan = read("botserver/crates/botdocs/src/math_omml_scan.rs");
    for marker in [
        "fn wrap(text: String, format: RunFormat) -> String",
        "format!(\"<strong>{out}</strong>\")",
        "format!(\"<em>{out}</em>\")",
        "format!(\"<u>{out}</u>\")",
        "\"w:b\" => format.bold = on_off(tag.body)",
        "\"w:u\" => format.underline = underline_on(tag.body)",
        "Piece::Text(wrap(escape_html(&text), format))",
    ] {
        assert!(scan.contains(marker), "fallback import marker missing: {marker}");
    }
    let ooxml = read("botserver/crates/botdocs/src/ooxml.rs");
    assert!(ooxml.contains("crate::math_omml::paragraph_inline_html(&own)"));
    assert!(ooxml.contains("paragraphs_inner_html_to_html"));
}
