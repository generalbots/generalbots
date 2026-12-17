//! Source paragraph model for fidelity-aware DOCX patching (#4248/#4256/#4257).
//!
//! Parses one `<w:p>` span into the text runs that the editor model sees,
//! their effective inline style signature, and the position of every review,
//! field and note anchor relative to that text. Nothing here mutates XML.

use crate::docx_fidelity::rich::CharStyle;
use crate::math_omml_scan::{next_tag, tag_attr};
use crate::storage_core::decode_html_entities;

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
}

fn qualified(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

fn is_qualified(body: &str, expected: &str) -> bool {
    qualified(body) == expected
}

fn marker_name(tag_body: &str) -> Option<String> {
    let name = qualified(tag_body);
    let local = name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name);
    match local {
        "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd"
        | "commentReference" | "footnoteReference" | "endnoteReference" | "fldChar"
        | "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd"
        | "customXmlInsRangeStart" | "customXmlInsRangeEnd" | "customXmlDelRangeStart"
        | "customXmlDelRangeEnd" | "customXmlMoveFromRangeStart" | "customXmlMoveFromRangeEnd"
        | "customXmlMoveToRangeStart" | "customXmlMoveToRangeEnd"
        | "drawing" | "pict" | "object" => {
            Some(name.to_string())
        }
        _ => None,
    }
}

pub(crate) fn toggle_on(tag_body: &str) -> bool {
    match tag_attr(tag_body, "w:val") {
        Some(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        ),
        None => true,
    }
}

pub(crate) fn parse_rpr_properties(rpr: &str) -> (CharStyle, bool) {
    let mut style = CharStyle::default();
    let mut hidden = false;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        let name = qualified(tag.body);
        if name == "w:rPr" {
            continue;
        }
        match name {
            "w:b" => style.bold = toggle_on(tag.body),
            "w:i" => style.italic = toggle_on(tag.body),
            "w:u" => style.underline = toggle_on(tag.body),
            "w:vanish" | "w:webHidden" | "w:specVanish" => hidden |= toggle_on(tag.body),
            _ => {}
        }
    }
    (style, hidden)
}

struct RunBuilder {
    start: usize,
    open_end: usize,
    open_tag: String,
    rpr: Option<String>,
    protected: bool,
    has_other_children: bool,
    text_spans: Vec<TextSpan>,
    tokens: Vec<RunToken>,
}

impl RunBuilder {
    fn finish(self, xml: &str, close_start: usize, close_end: usize) -> SourceRun {
        let display_text = tokens_text(&self.tokens, &self.text_spans);
        let (style, hidden) = self
            .rpr
            .as_deref()
            .map(parse_rpr_properties)
            .unwrap_or_default();
        let has_special = self
            .tokens
            .iter()
            .any(|token| matches!(token, RunToken::Literal(_)));
        let simple = !self.has_other_children
            && !has_special
            && !self.text_spans.is_empty()
            && self.open_end <= close_start
            && self.start < close_end
            && self.open_tag.starts_with("<w:r");
        let _ = xml;
        SourceRun {
            run_start: self.start,
            run_end: close_end,
            open_tag: self.open_tag,
            rpr: self.rpr,
            style,
            protected: self.protected || hidden,
            hidden,
            simple,
            text_spans: self.text_spans,
            tokens: self.tokens,
            display_text,
        }
    }
}

fn tokens_text(tokens: &[RunToken], spans: &[TextSpan]) -> String {
    let mut out = String::new();
    for token in tokens {
        match token {
            RunToken::Text(index) => {
                if let Some(span) = spans.get(*index) {
                    out.push_str(&span.text);
                }
            }
            RunToken::Literal(text) => out.push_str(text),
        }
    }
    out
}

/// Complex field nesting depth at the start of `xml[..until]`.
///
/// A Word complex field can open in one paragraph and close in another (TOC
/// fields do this). Scanning the prefix keeps a paragraph's field result marked
/// protected even when its `begin` lives in an earlier paragraph.
pub(crate) fn complex_field_depth_before(xml: &str, until: usize) -> usize {
    let mut depth = 0usize;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= until {
            break;
        }
        pos = tag.end;
        if qualified(tag.body) == "w:fldChar" && !tag.closing {
            match tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                "begin" => depth += 1,
                "end" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    depth
}

/// Parses the paragraph occupying `xml[start..end]` (the full `<w:p>` span).
pub fn parse_source_paragraph(xml: &str, start: usize, end: usize) -> SourceParagraph {
    let mut runs: Vec<SourceRun> = Vec::new();
    let mut markers: Vec<Marker> = Vec::new();
    let mut current: Option<RunBuilder> = None;
    let mut revision_depth = 0usize;
    let mut deleted_depth = 0usize;
    let mut fld_simple_depth = 0usize;
    let mut complex_field_depth = complex_field_depth_before(xml, start);
    let mut textbox_depth = 0usize;
    let mut display_len = 0usize;
    let mut has_special_tokens = false;
    let mut pos = start;

    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= end {
            break;
        }
        pos = tag.end;
        let name = qualified(tag.body);

        if name == "w:txbxContent" {
            if tag.closing {
                textbox_depth = textbox_depth.saturating_sub(1);
            } else if !tag.self_closing {
                textbox_depth += 1;
            }
            continue;
        }
        if textbox_depth > 0 {
            continue;
        }

        if let Some(marker) = marker_name(tag.body) {
            if !tag.closing {
                let local = marker
                    .rsplit_once(':')
                    .map(|(_, local)| local)
                    .unwrap_or(marker.as_str());
                markers.push(Marker {
                    name: marker,
                    offset: display_len,
                    tag: xml[tag.start..tag.end].to_string(),
                    xml_start: tag.start,
                    xml_end: tag.end,
                });
                if matches!(
                    local,
                    "footnoteReference" | "endnoteReference" | "commentReference"
                ) {
                    if let Some(run) = current.as_mut() {
                        run.protected = true;
                    }
                }
            }
        }

        if name == "w:ins" || name == "w:del" || name == "w:moveFrom" || name == "w:moveTo" {
            let deleted = name == "w:del" || name == "w:moveFrom";
            // #4256 — the opening and closing wrapper offsets let structural
            // validation refuse an edit that crosses a zero-width deletion or
            // a tracked insertion boundary.
            markers.push(Marker {
                name: name.to_string(),
                offset: display_len,
                tag: xml[tag.start..tag.end].to_string(),
                xml_start: tag.start,
                xml_end: tag.end,
            });
            if tag.closing {
                revision_depth = revision_depth.saturating_sub(1);
                if deleted {
                    deleted_depth = deleted_depth.saturating_sub(1);
                }
            } else if !tag.self_closing {
                revision_depth += 1;
                if deleted {
                    deleted_depth += 1;
                }
            }
            continue;
        }
        if deleted_depth > 0 {
            // Deleted/moved-from text and its runs are not part of the Final
            // view and must never enter `display_text` or editor offsets.
            continue;
        }
        if name == "w:fldSimple" {
            if tag.closing {
                fld_simple_depth = fld_simple_depth.saturating_sub(1);
            } else if !tag.self_closing {
                fld_simple_depth += 1;
            }
            continue;
        }
        if name == "w:fldChar" && !tag.closing {
            let kind = tag_attr(tag.body, "w:fldCharType").unwrap_or("");
            match kind {
                "begin" => complex_field_depth += 1,
                "end" => complex_field_depth = complex_field_depth.saturating_sub(1),
                _ => {}
            }
            if let Some(run) = current.as_mut() {
                run.protected = true;
            }
            continue;
        }
        if name == "w:r" {
            if tag.closing {
                if let Some(builder) = current.take() {
                    let run = builder.finish(xml, tag.start, tag.end);
                    if !run.display_text.is_empty() || !run.text_spans.is_empty() {
                        has_special_tokens |= run
                            .tokens
                            .iter()
                            .any(|token| matches!(token, RunToken::Literal(_)));
                        runs.push(run);
                    }
                }
            } else if !tag.self_closing && current.is_none() {
                current = Some(RunBuilder {
                    start: tag.start,
                    open_end: tag.end,
                    open_tag: xml[tag.start..tag.end].to_string(),
                    rpr: None,
                    protected: revision_depth > 0
                        || fld_simple_depth > 0
                        || complex_field_depth > 0,
                    has_other_children: false,
                    text_spans: Vec::new(),
                    tokens: Vec::new(),
                });
            }
            continue;
        }
        let Some(run) = current.as_mut() else {
            continue;
        };
        if !run.protected
            && (revision_depth > 0 || fld_simple_depth > 0 || complex_field_depth > 0)
        {
            run.protected = true;
        }

        if name == "w:rPr" && !tag.closing {
            let mut scan = tag.end;
            let mut close = None;
            while let Some(inner) = next_tag(xml, scan) {
                if inner.start >= end {
                    break;
                }
                scan = inner.end;
                if inner.closing && is_qualified(inner.body, "w:rPr") {
                    close = Some(inner);
                    break;
                }
            }
            if let Some(inner) = close {
                run.rpr = Some(xml[tag.start..inner.end].to_string());
                pos = inner.end;
            }
            continue;
        }

        if name == "w:t" && !tag.closing && !tag.self_closing {
            let Some(relative) = xml[tag.end..end].find("</w:t>") else {
                continue;
            };
            let close_start = tag.end + relative;
            let close_end = close_start + "</w:t>".len();
            let raw = &xml[tag.end..close_start];
            let text = decode_html_entities(raw);
            let has_preserve = tag.body.contains("xml:space");
            let span_index = run.text_spans.len();
            display_len += text.len();
            run.text_spans.push(TextSpan {
                open_start: tag.start,
                open_end: tag.end,
                text_start: tag.end,
                text_end: close_start,
                text,
                has_preserve,
            });
            run.tokens.push(RunToken::Text(span_index));
            pos = close_end;
            continue;
        }

        if name == "w:br" && !tag.closing {
            run.has_other_children = true;
            run.tokens.push(RunToken::Literal("\n".to_string()));
            display_len += 1;
            has_special_tokens = true;
            continue;
        }
        if name == "w:tab" && !tag.closing {
            run.has_other_children = true;
            let spaces = "\u{00A0}\u{00A0}\u{00A0}\u{00A0}";
            run.tokens.push(RunToken::Literal(spaces.to_string()));
            display_len += spaces.len();
            has_special_tokens = true;
            continue;
        }
        if name == "w:lastRenderedPageBreak" {
            continue;
        }
        if (name == "w:instrText" || name == "w:delInstrText") && !tag.closing {
            // Field instructions are opaque: they stay out of the editor text
            // and their run boundary is protected verbatim.
            run.protected = true;
            run.has_other_children = true;
            continue;
        }
        if name != "w:rPr" && name != "w:t" {
            if tag.closing || tag.opening || tag.self_closing {
                run.has_other_children = true;
            }
        }
    }

    let mut display_text = String::new();
    let mut styles: Vec<CharStyle> = Vec::new();
    for run in &runs {
        display_text.push_str(&run.display_text);
        for _ in run.display_text.chars() {
            styles.push(run.style);
        }
    }

    SourceParagraph {
        display_text,
        styles,
        runs,
        markers,
        has_special_tokens,
    }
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
