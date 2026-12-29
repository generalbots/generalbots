//! Source paragraph model for fidelity-aware DOCX patching (#4248/#4256/#4257).
//!
//! Parses one `<w:p>` span into the text runs that the editor model sees,
//! their effective inline style signature, and the position of every review,
//! field and note anchor relative to that text. Nothing here mutates XML.

use crate::docx_fidelity::fields::ToggleState;
use crate::docx_fidelity::rich::CharStyle;
use crate::docx_fidelity::styles::StyleTable;

#[path = "source_parse.rs"]
mod source_parse;

use source_parse::parse_source_paragraph_inner;

#[path = "source_run.rs"]
mod source_run;

#[derive(Debug, Clone)]
pub struct TextSpan {
    pub open_start: usize,
    pub open_end: usize,
    pub text_start: usize,
    pub text_end: usize,
    pub text: String,
    pub has_preserve: bool,
}

#[derive(Debug, Clone)]
pub enum RunToken {
    Text(usize),
    Literal(String),
}

#[derive(Debug, Clone)]
pub struct SourceRun {
    pub run_start: usize,
    pub run_end: usize,
    pub open_tag: String,
    pub rpr: Option<String>,
    pub style: CharStyle,
    /// Explicit `<w:b>` state of this run: missing, explicit on or explicit off.
    pub bold_state: ToggleState,
    /// Explicit `<w:i>` state of this run: missing, explicit on or explicit off.
    pub italic_state: ToggleState,
    /// Explicit `<w:u>` state of this run: missing, explicit on or explicit off.
    pub underline_state: ToggleState,
    /// Conflicting/unknown run properties that make a formatting patch unsafe.
    pub rpr_error: Option<String>,
    pub protected: bool,
    pub hidden: bool,
    pub simple: bool,
    pub text_spans: Vec<TextSpan>,
    pub tokens: Vec<RunToken>,
    pub display_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    pub name: String,
    pub offset: usize,
    pub tag: String,
    pub xml_start: usize,
    pub xml_end: usize,
}

#[derive(Debug, Clone, Default)]
pub struct SourceParagraph {
    pub display_text: String,
    pub styles: Vec<CharStyle>,
    pub runs: Vec<SourceRun>,
    pub markers: Vec<Marker>,
    pub has_special_tokens: bool,
    /// Revision-history markup outside the supported review anchors.
    pub has_unknown_revision_markup: bool,
}

/// Parses the paragraph occupying `xml[start..end]` (the full `<w:p>` span).
pub fn parse_source_paragraph(xml: &str, start: usize, end: usize) -> SourceParagraph {
    let depth = crate::docx_fidelity::fields::complex_field_depth_before(xml, start);
    parse_source_paragraph_inner(xml, start, end, None, depth)
}

/// Parses one paragraph with a precomputed complex-field depth (#4833).
pub fn parse_source_paragraph_with_depth(
    xml: &str,
    start: usize,
    end: usize,
    complex_field_depth: usize,
) -> SourceParagraph {
    parse_source_paragraph_inner(xml, start, end, None, complex_field_depth)
}

/// Parses one paragraph with `word/styles.xml` bold/italic/underline
/// inheritance resolved.
pub fn parse_source_paragraph_with_styles(
    xml: &str,
    start: usize,
    end: usize,
    styles: &StyleTable,
) -> SourceParagraph {
    let depth = crate::docx_fidelity::fields::complex_field_depth_before(xml, start);
    parse_source_paragraph_inner(xml, start, end, Some(styles), depth)
}

/// Parses one paragraph with styles and a precomputed complex-field depth.
pub fn parse_source_paragraph_with_styles_depth(
    xml: &str,
    start: usize,
    end: usize,
    styles: &StyleTable,
    complex_field_depth: usize,
) -> SourceParagraph {
    parse_source_paragraph_inner(xml, start, end, Some(styles), complex_field_depth)
}

/// Whether a run is a protected review/field/note region.
pub fn is_review_marker(name: &str) -> bool {
    let local = name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name);
    matches!(
        local,
        "bookmarkStart"
            | "bookmarkEnd"
            | "commentRangeStart"
            | "commentRangeEnd"
            | "commentReference"
            | "footnoteReference"
            | "endnoteReference"
            | "fldChar"
    )
}
