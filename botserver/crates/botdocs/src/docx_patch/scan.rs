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
    let span = &spans[index];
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
    content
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
    let own = own_content(xml, spans, index);
    let inline = crate::math_omml::paragraph_inline_html(&own);
    let (clean, _) = crate::math_omml::extract_equation_spans(&inline);
    // The editor holds a `w:br` as a newline in the paragraph text; the
    // alignment key collapses it to whitespace so an untouched paragraph with
    // a line break is still counted as unchanged (#3811).
    decode_html_entities(&strip_html(&clean.replace("<br>", " ")))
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
