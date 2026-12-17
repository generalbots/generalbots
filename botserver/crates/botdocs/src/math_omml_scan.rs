//! #3195 — OMML/HTML scanning for the math block model.
//!
//! Split from `math_omml` to keep every module small. The scanner is string
//! based on purpose: `word/document.xml` slices are large and `quick-xml` is
//! only needed to unescape text, while the exact source slice must be kept so
//! an unknown construct can be written back verbatim.

use std::borrow::Cow;

use quick_xml::escape::unescape;

use crate::math_omml::{MathBlock, MathKind, EQ_CLASS, KIND_ATTR, MATH_MARK, OMML_ATTR, TEX_ATTR};
use crate::storage_core::{decode_html_entities, escape_html};

/// A tag found by the scanner. `body` is the text between `<` and `>`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tag<'a> {
    pub local: &'a str,
    pub body: &'a str,
    pub opening: bool,
    pub closing: bool,
    pub self_closing: bool,
    pub start: usize,
    pub end: usize,
}

/// Finds the next markup tag, skipping comments, CDATA and processing
/// instructions. Attribute quotes are honoured, so a `m:val=">"` does not end
/// the tag early.
pub(crate) fn next_tag<'a>(xml: &'a str, from: usize) -> Option<Tag<'a>> {
    let bytes = xml.as_bytes();
    let mut pos = from;
    while pos < bytes.len() {
        let rel = xml[pos..].find('<')?;
        let start = pos + rel;
        if xml[start..].starts_with("<!--") {
            let rel_end = xml[start + 4..].find("-->")?;
            pos = start + 4 + rel_end + 3;
            continue;
        }
        if xml[start..].starts_with("<![CDATA[") {
            let rel_end = xml[start + 9..].find("]]>")?;
            pos = start + 9 + rel_end + 3;
            continue;
        }
        if xml[start..].starts_with("<?") || xml[start..].starts_with("<!") {
            let rel_end = xml[start..].find('>')?;
            pos = start + rel_end + 1;
            continue;
        }
        let mut index = start + 1;
        let mut quote = 0u8;
        while index < bytes.len() {
            let byte = bytes[index];
            if quote == 0 {
                if byte == b'"' || byte == b'\'' {
                    quote = byte;
                } else if byte == b'>' {
                    break;
                }
            } else if byte == quote {
                quote = 0;
            }
            index += 1;
        }
        if index >= bytes.len() {
            return None;
        }
        let end = index + 1;
        let body = &xml[start + 1..index];
        let closing = body.starts_with('/');
        let content = if closing { &body[1..] } else { body };
        let name = content
            .split(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        let local = match name.rsplit_once(':') {
            Some((_, local)) => local,
            None => name,
        };
        let self_closing = !closing && content.trim_end().ends_with('/');
        if local.is_empty() {
            pos = end;
            continue;
        }
        return Some(Tag {
            local,
            body,
            opening: !closing && !self_closing,
            closing,
            self_closing,
            start,
            end,
        });
    }
    None
}

/// Reads `name="value"` (or single quoted) from a tag body.
pub(crate) fn tag_attr<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let mut pos = 0usize;
    while let Some(rel) = body[pos..].find(name) {
        let absolute = pos + rel;
        let boundary = match body[..absolute].chars().next_back() {
            None => true,
            Some(ch) => ch.is_whitespace(),
        };
        let after = &body[absolute + name.len()..];
        if boundary {
            if let Some(rest) = after.strip_prefix('=') {
                if let Some(quote @ ('"' | '\'')) = rest.chars().next() {
                    let value = &rest[1..];
                    if let Some(end) = value.find(quote) {
                        return Some(&value[..end]);
                    }
                }
            }
        }
        pos = absolute + name.len();
    }
    None
}

/// Whether a `span` tag body carries the editor equation class.
pub(crate) fn is_equation_tag(body: &str) -> bool {
    tag_attr(body, "class")
        .map(|value| value.split_whitespace().any(|class| class == EQ_CLASS))
        .unwrap_or(false)
}

/// Closing tag matching the element opened at `from`.
fn matching_close<'a>(xml: &'a str, from: usize, local: &str) -> Option<Tag<'a>> {
    let mut depth = 1usize;
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.local == local {
            if tag.closing {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(tag);
                }
            } else if tag.opening {
                depth += 1;
            }
        }
        pos = tag.end;
    }
    None
}

/// An `m:oMath`/`m:oMathPara` element found in a fragment.
pub(crate) struct FoundMath<'a> {
    pub start: usize,
    pub end: usize,
    pub inner: &'a str,
    pub kind: MathKind,
}

fn found_math(xml: &str) -> Vec<FoundMath<'_>> {
    let mut found = Vec::new();
    let mut pos = 0;
    let mut deleted_depth = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.local == "del" || tag.local == "moveFrom" {
            if tag.closing {
                deleted_depth = deleted_depth.saturating_sub(1);
            } else if !tag.self_closing {
                deleted_depth += 1;
            }
            pos = tag.end;
            continue;
        }
        if deleted_depth > 0 {
            pos = tag.end;
            continue;
        }
        let kind = match tag.local {
            "oMathPara" => MathKind::Display,
            "oMath" => MathKind::Inline,
            _ => {
                pos = tag.end;
                continue;
            }
        };
        if !tag.opening {
            pos = tag.end;
            continue;
        }
        let Some(close) = matching_close(xml, tag.end, tag.local) else {
            pos = tag.end;
            continue;
        };
        found.push(FoundMath {
            start: tag.start,
            end: close.end,
            inner: &xml[tag.end..close.start],
            kind,
        });
        pos = close.end;
    }
    found
}

/// Every equation in a `word/document.xml`, in document order.
pub fn parse_document_math(document_xml: &str) -> Vec<MathBlock> {
    found_math(document_xml)
        .into_iter()
        .map(|math| MathBlock::from_omml(math.inner, math.kind))
        .collect()
}

/// Equations grouped by top-level body paragraph. Table cells are deliberately
/// excluded: this feeds the docx-rs fallback, which rebuilds tables separately.
pub fn document_paragraph_math(document_xml: &str) -> Vec<Vec<MathBlock>> {
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut body_depth: Option<usize> = None;
    let mut pos = 0;
    while let Some(tag) = next_tag(document_xml, pos) {
        if tag.closing {
            depth = depth.saturating_sub(1);
            if tag.local == "body" {
                break;
            }
            pos = tag.end;
            continue;
        }
        if tag.self_closing {
            pos = tag.end;
            continue;
        }
        if tag.local == "p" && body_depth == Some(depth) {
            let Some(close) = matching_close(document_xml, tag.end, "p") else {
                pos = tag.end;
                continue;
            };
            let blocks = found_math(&document_xml[tag.start..close.end])
                .into_iter()
                .map(|math| MathBlock::from_omml(math.inner, math.kind))
                .collect();
            result.push(blocks);
            pos = close.end;
            continue;
        }
        depth += 1;
        if tag.local == "body" && body_depth.is_none() {
            body_depth = Some(depth);
        }
        pos = tag.end;
    }
    result
}

/// `<w:br/>` is a line break inside one paragraph. It has no `w:t` text, so the
/// importer used to concatenate the words around it ("one" + "two") and the
/// line break disappeared when the file was opened for editing (#3811).
fn is_word_line_break(tag: &Tag) -> bool {
    if tag.closing || tag.local != "br" {
        return false;
    }
    tag.body
        .split(|c: char| c.is_whitespace() || c == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
        == "w:br"
}

/// Converts one `w:p` fragment into inline HTML: its `w:t` text plus a
/// `span.docs-eq` at each equation's position. Run emphasis is preserved with
/// the same `<strong>`/`<em>`/`<u>` wrappers as the full importer so the
/// fallback path can still express formatting-only edits (#4248). A `w:br`
/// becomes `<br>` so the break survives the import.
pub fn paragraph_inline_html(paragraph_xml: &str) -> String {
    #[derive(Clone, Copy, Default)]
    struct RunFormat {
        bold: bool,
        italic: bool,
        underline: bool,
    }

    fn on_off(body: &str) -> bool {
        match tag_attr(body, "w:val") {
            Some(value) => !matches!(
                value.to_ascii_lowercase().as_str(),
                "0" | "false" | "off"
            ),
            None => true,
        }
    }

    fn underline_on(body: &str) -> bool {
        match tag_attr(body, "w:val") {
            Some(value) => !matches!(
                value.to_ascii_lowercase().as_str(),
                "none" | "0" | "false" | "off"
            ),
            None => true,
        }
    }

    fn qualified(body: &str) -> &str {
        let content = body.strip_prefix('/').unwrap_or(body);
        content
            .split(|c: char| c.is_whitespace() || c == '/')
            .find(|part| !part.is_empty())
            .unwrap_or("")
    }

    fn wrap(text: String, format: RunFormat) -> String {
        let mut out = text;
        if format.bold {
            out = format!("<strong>{out}</strong>");
        }
        if format.italic {
            out = format!("<em>{out}</em>");
        }
        if format.underline {
            out = format!("<u>{out}</u>");
        }
        out
    }

    enum Piece {
        Text(String),
        Math(MathBlock),
    }
    let mut pieces: Vec<(usize, usize, Piece)> = Vec::new();
    let mut pos = 0;
    let mut format = RunFormat::default();
    let mut in_run = false;
    let mut rpr_depth = 0usize;
    let mut deleted_depth = 0usize;
    while let Some(tag) = next_tag(paragraph_xml, pos) {
        let name = qualified(tag.body);
        // #4256 — deletions and moved-from revisions are mutually exclusive
        // with the Final view; their ghost text must never flatten into the
        // visible paragraph model.
        if name == "w:del" || name == "w:moveFrom" {
            if tag.closing {
                deleted_depth = deleted_depth.saturating_sub(1);
            } else if !tag.self_closing {
                deleted_depth += 1;
            }
            pos = tag.end;
            continue;
        }
        if deleted_depth > 0 {
            pos = tag.end;
            continue;
        }
        if name == "w:r" {
            if tag.closing {
                in_run = false;
                rpr_depth = 0;
                format = RunFormat::default();
            } else if !tag.self_closing {
                in_run = true;
                rpr_depth = 0;
                format = RunFormat::default();
            }
        } else if name == "w:rPr" {
            if tag.closing {
                rpr_depth = rpr_depth.saturating_sub(1);
            } else if !tag.self_closing {
                rpr_depth += 1;
            }
        } else if in_run && rpr_depth > 0 && !tag.closing {
            match name {
                "w:b" => format.bold = on_off(tag.body),
                "w:i" => format.italic = on_off(tag.body),
                "w:u" => format.underline = underline_on(tag.body),
                _ => {}
            }
        }
        if tag.local == "t" && tag.opening {
            if let Some(close) = matching_close(paragraph_xml, tag.end, "t") {
                let raw = &paragraph_xml[tag.end..close.start];
                let text = match unescape(raw) {
                    Ok(value) => value.into_owned(),
                    Err(_) => Cow::Borrowed(raw).into_owned(),
                };
                if !text.is_empty() {
                    pieces.push((
                        tag.start,
                        close.end,
                        Piece::Text(wrap(escape_html(&text), format)),
                    ));
                }
                pos = close.end;
                continue;
            }
        }
        if is_word_line_break(&tag) {
            pieces.push((tag.start, tag.end, Piece::Text(wrap("<br>".to_string(), format))));
            pos = tag.end;
            continue;
        }
        pos = tag.end;
    }
    for math in found_math(paragraph_xml) {
        let block = MathBlock::from_omml(math.inner, math.kind);
        pieces.push((math.start, math.end, Piece::Math(block)));
    }
    pieces.sort_by_key(|(start, _, _)| *start);

    let mut html = String::new();
    let mut cursor = 0usize;
    for (start, end, piece) in pieces {
        if start < cursor {
            continue;
        }
        match piece {
            Piece::Text(text) => html.push_str(&text),
            Piece::Math(block) => html.push_str(&block.span_html()),
        }
        cursor = end;
    }
    html
}

/// Finds the `<math>...</math>` fragment inside an equation span.
fn math_fragment(inner: &str) -> Option<&str> {
    let mut pos = 0;
    while let Some(tag) = next_tag(inner, pos) {
        if tag.local.eq_ignore_ascii_case("math") && tag.opening {
            let close = matching_close(inner, tag.end, tag.local)?;
            return Some(&inner[tag.start..close.end]);
        }
        pos = tag.end;
    }
    None
}

/// Rebuilds a [`MathBlock`] from an editor equation span.
///
/// Order of preference: the raw OMML attribute (imported equations, exact
/// round-trip), then the MathML the editor rendered, then the LaTeX source.
pub fn block_from_span(tag_body: &str, inner: &str) -> Option<MathBlock> {
    let kind = tag_attr(tag_body, KIND_ATTR)
        .map(MathKind::from_str)
        .unwrap_or(MathKind::Inline);
    let latex = tag_attr(tag_body, TEX_ATTR).map(decode_html_entities);
    if let Some(raw) = tag_attr(tag_body, OMML_ATTR) {
        let mut block = MathBlock::from_omml(&decode_html_entities(raw), kind);
        if block.latex.is_none() {
            block.latex = latex;
        }
        return Some(block);
    }
    if let Some(fragment) = math_fragment(inner) {
        if let Some(mut block) = crate::math_omml_mathml::block_from_mathml(fragment, kind) {
            if block.latex.is_none() {
                block.latex = latex;
            }
            return Some(block);
        }
    }
    latex.map(|source| MathBlock::from_text(&source, kind))
}

/// Replaces every equation span in editor HTML with [`MATH_MARK`] and returns
/// the equation blocks in document order. The remaining HTML is byte-identical
/// apart from the spans, so the existing paragraph scanner keeps working.
pub fn extract_equation_spans(html: &str) -> (String, Vec<MathBlock>) {
    let mut clean = String::with_capacity(html.len());
    let mut blocks = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(html, pos) {
        clean.push_str(&html[pos..tag.start]);
        let candidate = !tag.closing
            && tag.opening
            && tag.local.eq_ignore_ascii_case("span")
            && is_equation_tag(tag.body);
        if !candidate {
            clean.push_str(&html[tag.start..tag.end]);
            pos = tag.end;
            continue;
        }
        let mut depth = 1usize;
        let mut scan = tag.end;
        let mut close = None;
        while let Some(inner_tag) = next_tag(html, scan) {
            if inner_tag.local.eq_ignore_ascii_case("span") {
                if inner_tag.closing {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        close = Some(inner_tag);
                        break;
                    }
                } else if inner_tag.opening {
                    depth += 1;
                }
            }
            scan = inner_tag.end;
        }
        let Some(close) = close else {
            clean.push_str(&html[tag.start..tag.end]);
            pos = tag.end;
            continue;
        };
        if let Some(block) = block_from_span(tag.body, &html[tag.end..close.start]) {
            clean.push(MATH_MARK);
            blocks.push(block);
        }
        pos = close.end;
    }
    clean.push_str(&html[pos..]);
    (clean, blocks)
}

