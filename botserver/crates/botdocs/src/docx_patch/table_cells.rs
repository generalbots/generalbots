//! One plain paragraph blank-cell edits for DOCX tables (#4679 / D03).
//!
//! Narrow, explicit support: a target physical cell must contain exactly one
//! direct plain paragraph and no nested table/unsupported direct child.
//! Horizontal `<w:gridSpan>` cells are supported only when the re-imported
//! HTML shape matches their span; fields, bookmarks, tracked changes, content
//! controls, multiple paragraphs and any vertical-merge cell are refused
//! instead of being rewritten by guesswork.

use super::runs::Splice;
use super::table_xml::{VMerge, XmlCell};
use crate::docx_fidelity::rich::CharStyle;
use crate::docx_fidelity::{parse_editor_paragraphs, parse_source_paragraph};
use crate::math_omml_scan::next_tag;
use crate::storage_core::html_to_paragraphs;

pub(super) enum CellTextEdit {
    BlankToText { paragraph_start: usize },
    TextToBlank {
        paragraph_start: usize,
        splices: Vec<Splice>,
    },
}

pub(super) fn plan_cell_text_edit(
    xml: &str,
    cell: &XmlCell,
    actual_inner: &str,
    expected_inner: &str,
    blank_to_text: bool,
) -> Result<CellTextEdit, ()> {
    if cell.continuation || cell.v_merge != VMerge::None || cell.grid_span == 0 {
        return Err(());
    }
    let (paragraph_start, paragraph_end) = cell_direct_paragraph(xml, cell)?;
    if blank_to_text {
        validate_html_cell(expected_inner, false)?;
        validate_html_cell(actual_inner, true)?;
        if blank_paragraph_site(xml, paragraph_start, paragraph_end).is_none() {
            return Err(());
        }
        Ok(CellTextEdit::BlankToText { paragraph_start })
    } else {
        validate_html_cell(expected_inner, true)?;
        validate_html_cell(actual_inner, false)?;
        let splices = clear_paragraph_splices(xml, paragraph_start, paragraph_end)?;
        Ok(CellTextEdit::TextToBlank {
            paragraph_start,
            splices,
        })
    }
}

/// Inserts the minimal plain run into a validated empty table-cell paragraph.
pub(super) fn blank_paragraph_splice(
    xml: &str,
    span_start: usize,
    span_end: usize,
    text: &str,
) -> Option<Splice> {
    if text.is_empty() || text.contains('\n') || text.contains('\t') {
        return None;
    }
    let run = minimal_run(text);
    match blank_paragraph_site(xml, span_start, span_end)? {
        BlankParagraphSite::SelfClosing {
            open_start,
            open_end,
        } => {
            let raw = &xml[open_start..open_end];
            let cut = raw.rfind("/>")?;
            let head = raw[..cut].trim_end();
            Some(Splice {
                start: open_start,
                end: open_end,
                replacement: format!("{head}>{run}</w:p>"),
            })
        }
        BlankParagraphSite::Normal { close_start } => Some(Splice {
            start: close_start,
            end: close_start,
            replacement: run,
        }),
    }
}

fn cell_direct_paragraph(xml: &str, cell: &XmlCell) -> Result<(usize, usize), ()> {
    if cell.close_start < cell.open_end || cell.close_start > xml.len() {
        return Err(());
    }
    let end = cell.close_start;
    let mut paragraphs = Vec::new();
    let mut pos = cell.open_end;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= end {
            break;
        }
        if let Some((start, tcpr_end)) = cell.tcpr {
            if tag.start >= start && tag.start < tcpr_end {
                pos = tcpr_end.max(tag.end);
                continue;
            }
        }
        if tag.closing || tag.local != "p" {
            return Err(());
        }
        if tag.self_closing {
            paragraphs.push((tag.start, tag.end));
            pos = tag.end;
            continue;
        }
        let mut depth = 1usize;
        let mut scan = tag.end;
        let mut close_end = None;
        while let Some(inner) = next_tag(xml, scan) {
            if inner.start >= end {
                break;
            }
            scan = inner.end;
            if inner.local == "p" {
                if inner.closing {
                    depth -= 1;
                    if depth == 0 {
                        close_end = Some(inner.end);
                        break;
                    }
                } else if !inner.self_closing {
                    depth += 1;
                }
            }
        }
        let close_end = close_end.ok_or(())?;
        paragraphs.push((tag.start, close_end));
        pos = close_end;
        if paragraphs.len() > 1 {
            return Err(());
        }
    }
    if paragraphs.len() != 1 {
        return Err(());
    }
    let paragraph = paragraphs[0];
    if paragraph_has_nested_table(xml, paragraph.0, paragraph.1) {
        return Err(());
    }
    Ok(paragraph)
}

fn paragraph_has_nested_table(xml: &str, start: usize, end: usize) -> bool {
    let mut pos = start;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= end {
            break;
        }
        pos = tag.end;
        if !tag.closing && matches!(tag.local, "tbl" | "txbxContent") {
            return true;
        }
    }
    false
}

enum BlankParagraphSite {
    SelfClosing { open_start: usize, open_end: usize },
    Normal { close_start: usize },
}

fn blank_paragraph_site(
    xml: &str,
    span_start: usize,
    span_end: usize,
) -> Option<BlankParagraphSite> {
    let open = next_tag(xml, span_start)?;
    if open.start != span_start || open.closing || open.local != "p" {
        return None;
    }
    if open.self_closing {
        if open.end != span_end {
            return None;
        }
        return Some(BlankParagraphSite::SelfClosing {
            open_start: open.start,
            open_end: open.end,
        });
    }
    let mut pos = open.end;
    let mut ppr_seen = false;
    while let Some(inner) = next_tag(xml, pos) {
        if inner.start >= span_end {
            return None;
        }
        if inner.local == "p" && inner.closing {
            if inner.end != span_end {
                return None;
            }
            return Some(BlankParagraphSite::Normal {
                close_start: inner.start,
            });
        }
        if inner.local == "pPr" && !inner.closing {
            if ppr_seen {
                return None;
            }
            ppr_seen = true;
            if inner.self_closing {
                pos = inner.end;
                continue;
            }
            let mut depth = 1usize;
            let mut scan = inner.end;
            let mut closed = false;
            while let Some(deep) = next_tag(xml, scan) {
                if deep.start >= span_end {
                    return None;
                }
                scan = deep.end;
                if deep.local == "pPr" {
                    if deep.closing {
                        depth -= 1;
                        if depth == 0 {
                            pos = deep.end;
                            closed = true;
                            break;
                        }
                    } else if !deep.self_closing {
                        depth += 1;
                    }
                }
            }
            if !closed {
                return None;
            }
            continue;
        }
        return None;
    }
    None
}

fn clear_paragraph_splices(xml: &str, start: usize, end: usize) -> Result<Vec<Splice>, ()> {
    if paragraph_has_nested_table(xml, start, end) {
        return Err(());
    }
    let source = parse_source_paragraph(xml, start, end);
    if source.display_text.is_empty()
        || !source.markers.is_empty()
        || source.has_special_tokens
        || source.has_unknown_revision_markup
        || source.runs.is_empty()
    {
        return Err(());
    }
    let mut splices = Vec::new();
    for run in &source.runs {
        if run.protected
            || run.hidden
            || !run.simple
            || run.rpr_error.is_some()
            || run.text_spans.is_empty()
        {
            return Err(());
        }
        if run.text_spans.iter().any(|span| !span.text.is_empty()) {
            splices.push(Splice {
                start: run.run_start,
                end: run.run_end,
                replacement: String::new(),
            });
        }
    }
    if splices.is_empty() {
        return Err(());
    }
    Ok(splices)
}

fn validate_html_cell(inner: &str, want_text: bool) -> Result<(), ()> {
    let blocks = count_html_blocks(inner)?;
    let texts = html_to_paragraphs(inner);
    if want_text {
        if blocks != 1 || texts.len() != 1 || texts[0].trim().is_empty() {
            return Err(());
        }
        let rich = parse_editor_paragraphs(inner);
        if rich.len() != 1 || rich[0].text.as_str() != texts[0].as_str() {
            return Err(());
        }
        if rich[0]
            .styles
            .iter()
            .any(|style| *style != CharStyle::default())
        {
            return Err(());
        }
        if rich[0].text.contains('\n') || rich[0].text.contains('\t') {
            return Err(());
        }
    } else if blocks > 1 || !texts.is_empty() {
        return Err(());
    }
    Ok(())
}

fn count_html_blocks(html: &str) -> Result<usize, ()> {
    let mut blocks = 0usize;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(html, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        let local = tag.local.to_ascii_lowercase();
        if local == "table" {
            return Err(());
        }
        if matches!(
            local.as_str(),
            "p" | "div"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "li"
                | "blockquote"
                | "pre"
        ) {
            blocks += 1;
        }
    }
    Ok(blocks)
}

fn minimal_run(text: &str) -> String {
    let preserve = needs_preserve(text);
    let escaped = escape_xml(text);
    if preserve {
        format!("<w:r><w:t xml:space=\"preserve\">{escaped}</w:t></w:r>")
    } else {
        format!("<w:r><w:t>{escaped}</w:t></w:r>")
    }
}

fn needs_preserve(content: &str) -> bool {
    content.starts_with(char::is_whitespace)
        || content.ends_with(char::is_whitespace)
        || content.contains('\u{00A0}')
        || content.contains("  ")
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_paragraph_site_accepts_only_authored_pPr_and_refuses_other_children() {
        let plain = "<w:p/>";
        assert!(matches!(
            blank_paragraph_site(plain, 0, plain.len()),
            Some(BlankParagraphSite::SelfClosing { .. })
        ));
        let styled = "<w:p><w:pPr><w:pStyle w:val=\"Quote\"/></w:pPr></w:p>";
        assert!(matches!(
            blank_paragraph_site(styled, 0, styled.len()),
            Some(BlankParagraphSite::Normal { .. })
        ));
        let with_run = "<w:p><w:r><w:t>x</w:t></w:r></w:p>";
        assert!(blank_paragraph_site(with_run, 0, with_run.len()).is_none());
        let with_bookmark = "<w:p><w:bookmarkStart w:id=\"1\"/></w:p>";
        assert!(blank_paragraph_site(with_bookmark, 0, with_bookmark.len()).is_none());
        let with_nested_table = "<w:p><w:tbl/></w:p>";
        assert!(blank_paragraph_site(with_nested_table, 0, with_nested_table.len()).is_none());
    }

    #[test]
    fn html_cell_summary_requires_one_plain_paragraph_and_no_nested_table() {
        assert!(validate_html_cell("<p>Typed</p>", true).is_ok());
        assert!(validate_html_cell("<p><br></p>", false).is_ok());
        assert!(validate_html_cell("", false).is_ok());
        assert!(validate_html_cell("<p>One</p><p>Two</p>", true).is_err());
        assert!(validate_html_cell("<p>One</p><p><br></p>", true).is_err());
        assert!(validate_html_cell("<p><strong>Bold</strong></p>", true).is_err());
        assert!(validate_html_cell(
            "<p>One</p><table><tr><td><p>Nested</p></td></tr></table>",
            true
        )
        .is_err());
    }
}
