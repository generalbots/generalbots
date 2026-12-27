//! Offline checks for #4248: formatting-only edits and significant spaces
//! must survive an imported paragraph patch, an unrepresentable edit must be
//! refused instead of silently reported as preserved, and #4247 must reject a
//! pristine-after-edit or space-normalized exporter round trip.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{unique_temp_dir, zip_stored, ZipBuildEntry};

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
    let format = [
        read("botserver/crates/botdocs/src/docx_fidelity/format.rs"),
        read("botserver/crates/botdocs/src/docx_fidelity/format_rpr.rs"),
        read("botserver/crates/botdocs/src/docx_fidelity/format_helpers.rs"),
    ]
    .join("\n");
    for marker in [
        "fn modified_rpr(\n    original_rpr: Option<&str>,\n    source: CharStyle,\n    target: CharStyle,\n) -> Result<String, ()> {",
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
    let fields = read("botserver/crates/botdocs/src/docx_fidelity/fields_toggle.rs");
    assert!(fields.contains("pub(crate) fn parse_rpr_properties(rpr: &str) -> (CharStyle, bool)"));
    assert!(fields.contains("\"w:u\" => style.underline = toggle_on(tag.body)"));
    let source_parse = read("botserver/crates/botdocs/src/docx_fidelity/source_parse.rs");
    assert!(source_parse.contains("use crate::docx_fidelity::fields::complex_field_depth_before;"));
    let source_run = read("botserver/crates/botdocs/src/docx_fidelity/source_run.rs");
    assert!(
        source_run.contains("use crate::docx_fidelity::fields::{")
            && source_run.contains("parse_rpr_properties"),
        "source run parser must import parse_rpr_properties"
    );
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

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn title_paragraph(text: &str, underlined: bool) -> String {
    let underline = if underlined {
        r#"<w:u w:val="single"/>"#
    } else {
        ""
    };
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val="48"/>{underline}<w:lang w:val="en"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#
    )
}

fn comparator_docx(body: &str) -> Vec<u8> {
    let document = format!(
        r#"<w:document xmlns:w="{W_NS}"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    let content_types = format!(r#"<Types xmlns="{CT_NS}"/>"#);
    let root_rels = format!(
        r#"<Relationships xmlns="{PKG_REL_NS}"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let entries = vec![
        ZipBuildEntry {
            name: "[Content_Types].xml".to_string(),
            data: content_types.into_bytes(),
        },
        ZipBuildEntry {
            name: "_rels/.rels".to_string(),
            data: root_rels.into_bytes(),
        },
        ZipBuildEntry {
            name: "word/document.xml".to_string(),
            data: document.into_bytes(),
        },
    ];
    zip_stored(&entries, 0o644u32 << 16)
}

fn write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|error| panic!("mkdir {}: {error}", parent.display()));
    }
    fs::write(path, bytes)
        .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

#[test]
fn fidelity_comparator_rejects_pristine_after_edit_and_normalized_spaces() {
    let tmp = unique_temp_dir(&std::env::temp_dir(), "vibe4248-").expect("temporary directory");
    let original = tmp.join("original");
    let roundtrip = tmp.join("roundtrip");

    // The expected edited package underlines the title, but the exporter
    // returns the pristine un-underlined input after the edit.
    write_bytes(
        &original.join("format-only.docx"),
        &comparator_docx(&title_paragraph("Fee review", true)),
    );
    write_bytes(
        &roundtrip.join("format-only.docx"),
        &comparator_docx(&title_paragraph("Fee review", false)),
    );

    // The expected text keeps two spaces, but the exporter silently
    // normalizes them to one.
    write_bytes(
        &original.join("spaces.docx"),
        &comparator_docx(&title_paragraph("Fee  review", false)),
    );
    write_bytes(
        &roundtrip.join("spaces.docx"),
        &comparator_docx(&title_paragraph("Fee review", false)),
    );

    let report_path = tmp.join("comparison.json");
    let output = Command::new(env!("CARGO_BIN_EXE_office-fidelity"))
        .args([
            "--original",
            original.to_str().expect("original path"),
            "--roundtrip",
            roundtrip.to_str().expect("roundtrip path"),
            "--threshold",
            "1",
            "--json",
            report_path.to_str().expect("report path"),
        ])
        .output()
        .unwrap_or_else(|error| panic!("run office-fidelity: {error}"));
    assert!(
        !output.status.success(),
        "a pristine or space-normalized round trip must fail #4247: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report_text = fs::read_to_string(&report_path).expect("comparison report");
    let report: Value = serde_json::from_str(&report_text).expect("valid comparison JSON");
    assert_eq!(report["summary"]["passed"], Value::Bool(false));
    assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(2));
    let files = report["files"].as_array().expect("files report");
    assert_eq!(files.len(), 2);
    for file in files {
        assert_eq!(file["semantic_ok"], Value::Bool(false), "{file}");
        let deltas = file["deltas"].as_array().expect("semantic deltas");
        assert!(
            deltas.iter().any(|delta| {
                delta["category"] == "xml_part" && delta["path"] == "word/document.xml"
            }),
            "missing document XML delta: {deltas:?}"
        );
    }
}
