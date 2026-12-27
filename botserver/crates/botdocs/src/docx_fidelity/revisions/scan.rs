//! Read-only scanner for pending text revisions in one story part (#4830).

use botooxml::text_revision::{MarkedRun, RevisionKind, RevisionMark};

use crate::docx_fidelity::fields::{complex_field_depth_before, parse_rpr_properties};
use crate::docx_patch::ParagraphSpan;
use crate::math_omml_scan::{next_tag, tag_attr};
use crate::storage_core::decode_html_entities;

use super::{PendingRevision, RevisionError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionSpan {
    pub revision_id: String,
    pub kind: RevisionKind,
    pub author: String,
    pub date: String,
    pub start: usize,
    pub content_start: usize,
    pub close_start: usize,
    pub end: usize,
    pub markup_start: usize,
    pub markup_end: usize,
    pub contains_field: bool,
    pub unsupported: bool,
}

#[derive(Debug, Clone)]
pub struct ParagraphRevisionData {
    pub runs: Vec<MarkedRun>,
    pub markup_text: String,
    pub revision_spans: Vec<RevisionSpan>,
    pending: Vec<PendingRevision>,
}

impl ParagraphRevisionData {
    pub fn pending(&self, part: &str) -> Vec<PendingRevision> {
        self.pending
            .iter()
            .map(|item| {
                let mut item = item.clone();
                item.part = part.to_string();
                item
            })
            .collect()
    }
}

struct ActiveRevision {
    kind: RevisionKind,
    revision_id: String,
    author: String,
    date: String,
    start: usize,
    content_start: usize,
    markup_start: usize,
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    contains_field: bool,
    unsupported: bool,
}

struct RunScan {
    end: usize,
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    hidden: bool,
    has_field: bool,
    field_begin: usize,
    field_end: usize,
    special: bool,
    unsupported: bool,
}

fn local_name(tag_local: &str) -> &str {
    tag_local
}

/// Rejects documents containing tracked moves anywhere in the part.
pub fn scan_part_moves(xml: &str) -> Result<(), RevisionError> {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if matches!(local_name(tag.local), "moveFrom" | "moveTo") && !tag.closing {
            return Err(RevisionError::UnsupportedMove);
        }
        if matches!(
            local_name(tag.local),
            "moveFromRangeStart" | "moveToRangeStart"
        ) {
            return Err(RevisionError::UnsupportedMove);
        }
    }
    Ok(())
}

fn matching_close(xml: &str, from: usize, limit: usize, local: &str) -> Option<(usize, usize)> {
    let mut depth = 1usize;
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= limit {
            break;
        }
        pos = tag.end;
        if tag.local != local {
            continue;
        }
        if tag.closing {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some((tag.start, tag.end));
            }
        } else if tag.opening {
            depth += 1;
        }
    }
    None
}

fn parse_run(xml: &str, start: usize, limit: usize) -> Result<RunScan, RevisionError> {
    let Some(open) = next_tag(xml, start) else {
        return Err(RevisionError::UnsupportedMarkup);
    };
    let mut scan = RunScan {
        end: open.end,
        text: String::new(),
        bold: false,
        italic: false,
        underline: false,
        hidden: false,
        has_field: false,
        field_begin: 0,
        field_end: 0,
        special: false,
        unsupported: false,
    };
    let mut rpr: Option<String> = None;
    let mut pos = open.end;
    let mut closed = false;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= limit {
            break;
        }
        pos = tag.end;
        if tag.local == "r" && tag.closing {
            scan.end = tag.end;
            closed = true;
            break;
        }
        if tag.local == "rPr" && !tag.closing && !tag.self_closing {
            let Some((_, close_end)) = matching_close(xml, tag.end, limit, "rPr") else {
                break;
            };
            rpr = Some(xml[tag.start..close_end].to_string());
            pos = close_end;
            continue;
        }
        if tag.local == "fldChar" && !tag.closing {
            scan.has_field = true;
            scan.special = true;
            match tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                "begin" => scan.field_begin += 1,
                "end" => scan.field_end += 1,
                _ => {}
            }
            continue;
        }
        if matches!(tag.local, "instrText" | "delInstrText") && !tag.closing {
            scan.has_field = true;
            scan.special = true;
            continue;
        }
        if matches!(
            tag.local,
            "drawing" | "pict" | "object" | "footnoteReference" | "endnoteReference"
                | "commentReference" | "bookmarkStart" | "bookmarkEnd"
        ) && !tag.closing
        {
            scan.special = true;
            continue;
        }
        if matches!(tag.local, "tab" | "br") && !tag.closing {
            if tag.local == "br" {
                let page = tag_attr(tag.body, "w:type")
                    .map(|value| value.eq_ignore_ascii_case("page"))
                    .unwrap_or(false);
                if page {
                    continue;
                }
                scan.text.push('\n');
            } else {
                scan.text.push_str("\u{00A0}\u{00A0}\u{00A0}\u{00A0}");
            }
            scan.special = true;
            continue;
        }
        if tag.local == "lastRenderedPageBreak" {
            continue;
        }
        if matches!(tag.local, "t" | "delText" | "instrText" | "delInstrText")
            && !tag.closing
            && !tag.self_closing
        {
            let close_tag = format!("</w:{}>", tag.local);
            let Some(close) = xml[tag.end..limit].find(&close_tag) else {
                break;
            };
            let raw = &xml[tag.end..tag.end + close];
            if tag.local == "t" || tag.local == "delText" {
                scan.text.push_str(&decode_html_entities(raw));
            }
            pos = tag.end + close + close_tag.len();
            continue;
        }
        if matches!(tag.local, "ins" | "del" | "moveFrom" | "moveTo") && !tag.closing {
            scan.unsupported = true;
        }
    }
    if !closed {
        return Err(RevisionError::UnsupportedMarkup);
    }
    let (style, hidden) = rpr
        .as_deref()
        .map(parse_rpr_properties)
        .unwrap_or_default();
    scan.bold = style.bold;
    scan.italic = style.italic;
    scan.underline = style.underline;
    scan.hidden = hidden;
    Ok(scan)
}

fn nested_ranges(spans: &[ParagraphSpan], index: usize) -> Vec<(usize, usize)> {
    let span = &spans[index];
    spans
        .iter()
        .filter(|other| {
            other.depth > span.depth
                && other.start >= span.start
                && other.end <= span.end
        })
        .map(|other| (other.start, other.end))
        .collect()
}

/// Scans one paragraph into ordered marked runs and pending revision metadata.
pub fn scan_paragraph_revisions(
    xml: &str,
    spans: &[ParagraphSpan],
    index: usize,
) -> Result<ParagraphRevisionData, RevisionError> {
    let span = &spans[index];
    let nested = nested_ranges(spans, index);
    let mut runs: Vec<MarkedRun> = Vec::new();
    let mut pending: Vec<PendingRevision> = Vec::new();
    let mut revision_spans: Vec<RevisionSpan> = Vec::new();
    let mut active: Option<ActiveRevision> = None;
    let mut simple_depth = 0usize;
    let mut complex_depth = complex_field_depth_before(xml, span.start);
    let mut markup_len = 0usize;
    let mut pos = span.start;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= span.end || tag.end > span.end {
            break;
        }
        if let Some((_, end)) = nested
            .iter()
            .find(|(start, end)| tag.start >= *start && tag.start < *end)
        {
            pos = *end;
            continue;
        }
        pos = tag.end;
        let local = tag.local;
        if local == "pPr" && !tag.closing && !tag.self_closing {
            if let Some((_, close_end)) = matching_close(xml, tag.end, span.end, "pPr") {
                pos = close_end;
            }
            continue;
        }
        if matches!(local, "moveFrom" | "moveTo") && !tag.closing {
            return Err(RevisionError::UnsupportedMove);
        }
        if matches!(local, "ins" | "del") {
            if tag.closing {
                let Some(current) = active.take() else {
                    return Err(RevisionError::UnsupportedMarkup);
                };
                let expected = match current.kind {
                    RevisionKind::Insert => "ins",
                    RevisionKind::Delete => "del",
                };
                if local != expected {
                    return Err(RevisionError::OverlappingRevision);
                }
                revision_spans.push(RevisionSpan {
                    revision_id: current.revision_id.clone(),
                    kind: current.kind,
                    author: current.author.clone(),
                    date: current.date.clone(),
                    start: current.start,
                    content_start: current.content_start,
                    close_start: tag.start,
                    end: tag.end,
                    markup_start: current.markup_start,
                    markup_end: markup_len,
                    contains_field: current.contains_field,
                    unsupported: current.unsupported,
                });
                pending.push(PendingRevision {
                    part: String::new(),
                    paragraph: index,
                    revision_id: current.revision_id,
                    kind: current.kind,
                    author: current.author,
                    date: current.date,
                    text: current.text,
                    bold: current.bold,
                    italic: current.italic,
                    underline: current.underline,
                    markup_start: current.markup_start,
                    markup_end: markup_len,
                });
            } else if !tag.self_closing {
                if active.is_some() {
                    return Err(RevisionError::OverlappingRevision);
                }
                let revision_id = tag_attr(tag.body, "w:id").unwrap_or("").to_string();
                if revision_id.is_empty() {
                    return Err(RevisionError::UnsupportedMarkup);
                }
                let author = tag_attr(tag.body, "w:author")
                    .map(decode_html_entities)
                    .unwrap_or_default();
                let date = tag_attr(tag.body, "w:date")
                    .map(decode_html_entities)
                    .unwrap_or_default();
                active = Some(ActiveRevision {
                    kind: if local == "ins" {
                        RevisionKind::Insert
                    } else {
                        RevisionKind::Delete
                    },
                    revision_id,
                    author,
                    date,
                    start: tag.start,
                    content_start: tag.end,
                    markup_start: markup_len,
                    text: String::new(),
                    bold: false,
                    italic: false,
                    underline: false,
                    contains_field: false,
                    unsupported: false,
                });
            }
            continue;
        }
        if local == "fldSimple" {
            if tag.closing {
                simple_depth = simple_depth.saturating_sub(1);
            } else if !tag.self_closing {
                simple_depth += 1;
            }
            continue;
        }
        if local == "r" && !tag.closing && !tag.self_closing {
            let run = parse_run(xml, tag.start, span.end)?;
            pos = run.end;
            let field_before = complex_depth > 0 || simple_depth > 0;
            complex_depth = complex_depth
                .saturating_add(run.field_begin)
                .saturating_sub(run.field_end);
            let protected = field_before
                || simple_depth > 0
                || run.has_field
                || run.hidden
                || run.special;
            let text = run.text;
            if let Some(current) = active.as_mut() {
                current.contains_field |= protected || field_before || complex_depth > 0;
                current.unsupported |= run.unsupported;
                if current.text.is_empty() {
                    current.bold = run.bold;
                    current.italic = run.italic;
                    current.underline = run.underline;
                }
                current.text.push_str(&text);
                if !text.is_empty() {
                    markup_len += text.len();
                    runs.push(MarkedRun {
                        text,
                        bold: run.bold,
                        italic: run.italic,
                        underline: run.underline,
                        protected,
                        mark: Some(RevisionMark {
                            kind: current.kind,
                            id: current.revision_id.clone(),
                        }),
                    });
                }
            } else if !text.is_empty() {
                markup_len += text.len();
                runs.push(MarkedRun {
                    text,
                    bold: run.bold,
                    italic: run.italic,
                    underline: run.underline,
                    protected,
                    mark: None,
                });
            }
            continue;
        }
    }
    if active.is_some() {
        return Err(RevisionError::OverlappingRevision);
    }
    let markup_text = runs.iter().map(|run| run.text.as_str()).collect::<String>();
    Ok(ParagraphRevisionData {
        runs,
        markup_text,
        revision_spans,
        pending,
    })
}
