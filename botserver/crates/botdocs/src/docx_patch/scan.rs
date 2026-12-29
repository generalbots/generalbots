//! Paragraph scanning for `word/document.xml` (#3263).
//!
//! Split from the patch engine so the reader stays small: this module only
//! answers "which paragraphs does the document have, in what order, and what is
//! each one's own text". It never mutates anything.

use crate::math_omml_scan::next_tag;
use crate::storage_core::{decode_html_entities, strip_html};

/// One `<w:p>` span of `word/document.xml`. `depth` is the textbox nesting
/// level: 0 for a body paragraph, 1 for a paragraph inside a textbox, and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ParagraphSpan {
    pub start: usize,
    pub end: usize,
    pub depth: usize,
}

/// Every paragraph of a document part, in document order (the order their
/// opening tag appears), nested textbox paragraphs included.
pub(crate) fn scan_paragraphs(xml: &str) -> Vec<ParagraphSpan> {
    let mut spans = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    // #4833 — WordprocessingML bodies use the `w:` prefix. Locate only the
    // paragraph tags instead of parsing every `<w:r>/<w:t>/<w:rPr>` tag in a
    // long document. Comments/CDATA or non-`w:` paragraph parts take the
    // general tag walk below.
    if xml.contains("<w:p") && !xml.contains("<!--") && !xml.contains("<![CDATA[") {
        let mut pos = 0usize;
        while pos < xml.len() {
            let next_open = xml[pos..].find("<w:p").map(|rel| pos + rel);
            let next_close = xml[pos..].find("</w:p").map(|rel| pos + rel);
            let Some(start) = (match (next_open, next_close) {
                (Some(open), Some(close)) => Some(open.min(close)),
                (Some(open), None) => Some(open),
                (None, Some(close)) => Some(close),
                (None, None) => None,
            }) else {
                break;
            };
            let rest = &xml[start..];
            let is_close = rest.starts_with("</w:p");
            let prefix_len = if is_close { 5 } else { 4 };
            let boundary_ok = rest
                .as_bytes()
                .get(prefix_len)
                .is_some_and(|byte| *byte == b'>' || *byte == b'/' || byte.is_ascii_whitespace());
            if !boundary_ok {
                pos = start + 1;
                continue;
            }
            let Some(rel_end) = rest.find('>') else {
                break;
            };
            let end = start + rel_end + 1;
            if is_close {
                if let Some(paragraph_start) = stack.pop() {
                    spans.push(ParagraphSpan {
                        start: paragraph_start,
                        end,
                        depth: stack.len(),
                    });
                }
            } else {
                let self_closing = rest[..rel_end].trim_end().ends_with('/');
                if self_closing {
                    spans.push(ParagraphSpan {
                        start,
                        end,
                        depth: stack.len(),
                    });
                } else {
                    stack.push(start);
                }
            }
            pos = end;
        }
        spans.sort_by_key(|span| span.start);
        return spans;
    }
    let mut pos = 0;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if qualified_name(tag.body) != "w:p" {
            continue;
        }
        if tag.self_closing {
            spans.push(ParagraphSpan {
                start: tag.start,
                end: tag.end,
                depth: stack.len(),
            });
        } else if tag.opening {
            stack.push(tag.start);
        } else if tag.closing {
            if let Some(start) = stack.pop() {
                spans.push(ParagraphSpan {
                    start,
                    end: tag.end,
                    depth: stack.len(),
                });
            }
        }
    }
    spans.sort_by_key(|span| span.start);
    spans
}

/// The paragraph's own XML with its nested (textbox) paragraphs removed. The
/// returned string is a copy only when the paragraph actually nests another.
pub(crate) fn own_content(xml: &str, spans: &[ParagraphSpan], index: usize) -> String {
    own_fragment(xml, spans, index).into_owned()
}

/// #4833 — borrow the paragraph slice when it has no nested textbox
/// paragraphs, avoiding one String allocation per paragraph on every save.
pub(crate) fn own_fragment<'a>(
    xml: &'a str,
    spans: &[ParagraphSpan],
    index: usize,
) -> std::borrow::Cow<'a, str> {
    use std::borrow::Cow;
    let span = &spans[index];
    if descendants(spans, index).is_empty() {
        return Cow::Borrowed(&xml[span.start..span.end]);
    }
    let mut content = String::with_capacity(span.end - span.start);
    let mut cursor = span.start;
    for child in descendants(spans, index) {
        if child.depth != span.depth + 1 {
            continue;
        }
        content.push_str(&xml[cursor..child.start]);
        cursor = child.end;
    }
    content.push_str(&xml[cursor..span.end]);
    Cow::Owned(content)
}

/// Every paragraph nested inside `spans[index]`, in document order.
pub(crate) fn descendants<'a>(spans: &'a [ParagraphSpan], index: usize) -> &'a [ParagraphSpan] {
    let depth = spans[index].depth;
    let mut end = index + 1;
    while end < spans.len() && spans[end].depth > depth {
        end += 1;
    }
    &spans[index + 1..end]
}

/// The paragraph text as the editor model sees it: the inline HTML the importer
/// produces for this paragraph, with equations removed exactly like
/// `html_to_paragraphs` removes their mark. This is the alignment key — it also
/// sees text that has no `w:t` run (a namespace prefix this patcher refuses, an
/// `m:t` outside an equation), which is what makes those paragraphs report
/// [`super::DocxPatchWarning::UnpatchableParagraph`] instead of being skipped.
pub(crate) fn paragraph_model_text(xml: &str, spans: &[ParagraphSpan], index: usize) -> String {
    let own = own_fragment(xml, spans, index);
    // #4833 — the common generated paragraph is a plain `<w:p><w:r><w:t>` with
    // no special tokens. Reading its text directly avoids converting the XML
    // to inline HTML and stripping it back for every untouched paragraph.
    if let Some(text) = plain_paragraph_text(&own) {
        return text;
    }
    let inline = crate::math_omml::paragraph_inline_html(&own);
    let (clean, _) = crate::math_omml::extract_equation_spans(&inline);
    // The editor holds a `w:br` as a newline in the paragraph text; the
    // alignment key collapses it to whitespace so an untouched paragraph with
    // a line break is still counted as unchanged (#3811).
    decode_html_entities(&strip_html(&clean.replace("<br>", " ")))
}

/// Text of a paragraph containing only the plain WordprocessingML paragraph,
/// run, text and empty property tags. Returns `None` for any other markup so
/// callers fall back to the full inline-HTML conversion.
pub(crate) fn plain_paragraph_text(paragraph_xml: &str) -> Option<String> {
    let mut text = String::new();
    let mut pos = 0usize;
    while pos < paragraph_xml.len() {
        let rel = paragraph_xml[pos..].find('<')?;
        let lt = pos + rel;
        let rest = &paragraph_xml[lt..];
        let end_rel = rest.find('>')?;
        let end = lt + end_rel + 1;
        let tag = &paragraph_xml[lt..end];
        let body = tag
            .trim_start_matches('<')
            .trim_end_matches('>')
            .trim_end_matches('/');
        let closing = body.starts_with('/');
        let content = if closing { &body[1..] } else { body };
        let name = content
            .split(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        let local = name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name);
        if closing && local == "t" {
            let raw = &paragraph_xml[pos..lt];
            text.push_str(&decode_html_entities(raw));
            pos = end;
            continue;
        }
        match local {
            "p" | "r" | "pPr" | "rPr" => {}
            "t" => {
                // Opening text tag: text runs until the next closing tag.
                pos = end;
                continue;
            }
            _ => return None,
        }
        // Text between tags is ignored unless it is inside <w:t>.
        pos = end;
    }
    Some(text)
}

/// Collapses whitespace so an editor reformatting alone never counts as a text
/// change. Used only for the decision, never for the text that is written.
pub(crate) fn normalise(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Qualified tag name of a tag body (`w:p`, `w:r`, …); `""` when the body is
/// empty. The prefix is kept so `w:t` never matches `m:t` or `a:t`.
pub(crate) fn qualified_name(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|c: char| c.is_whitespace() || c == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}
