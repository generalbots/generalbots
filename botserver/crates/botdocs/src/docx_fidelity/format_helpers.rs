//! Run-splicing helpers for `patch_rich_paragraph` (#4248/#4256).
//!
//! Kept in a sibling module so paragraph diff orchestration, run helpers and
//! `rPr` mutation stay readable under the 450-line file cap.

use crate::docx_fidelity::rich::{CharStyle, RichParagraph};
use crate::docx_fidelity::FidelitySplice;
use crate::docx_fidelity::source::{is_review_marker, SourceParagraph, SourceRun};
use crate::math_omml_scan::next_tag;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InsertionSide {
    Default,
    BeforeMarker,
    AfterMarker,
    Ambiguous,
}

pub(super) fn marker_local(name: &str) -> &str {
    name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name)
}

fn qualified_tag(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

/// Bounds of the `<w:r>` containing `marker_start`, when the marker sits inside
/// a run (a note reference or field character) rather than directly in `<w:p>`.
pub(super) fn enclosing_run_bounds(xml: &str, marker_start: usize) -> Option<(usize, usize)> {
    let mut stack: Vec<usize> = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start > marker_start {
            break;
        }
        pos = tag.end;
        if qualified_tag(tag.body) != "w:r" {
            continue;
        }
        if tag.closing {
            if let Some(start) = stack.pop() {
                if start <= marker_start && marker_start <= tag.end {
                    return Some((start, tag.end));
                }
            }
        } else if !tag.self_closing {
            stack.push(tag.start);
        }
    }
    let start = *stack.last()?;
    let mut depth = 1usize;
    let mut scan = marker_start;
    while let Some(tag) = next_tag(xml, scan) {
        scan = tag.end;
        if qualified_tag(tag.body) != "w:r" {
            continue;
        }
        if tag.closing {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some((start, tag.end));
            }
        } else if tag.opening {
            depth += 1;
        }
    }
    None
}

pub(super) fn is_start_marker(name: &str) -> bool {
    matches!(
        marker_local(name),
        "bookmarkStart"
            | "commentRangeStart"
            | "footnoteReference"
            | "endnoteReference"
            | "fldChar"
            | "moveFromRangeStart"
            | "moveToRangeStart"
            | "customXmlInsRangeStart"
    )
}

pub(super) fn is_end_marker(name: &str) -> bool {
    matches!(marker_local(name), "bookmarkEnd" | "commentRangeEnd")
}

pub(super) fn marker_insertion_side(source: &SourceParagraph, position: usize) -> InsertionSide {
    let before = source
        .markers
        .iter()
        .any(|marker| marker.offset == position && is_start_marker(&marker.name));
    let after = source
        .markers
        .iter()
        .any(|marker| marker.offset == position && is_end_marker(&marker.name));
    match (before, after) {
        (true, true) => InsertionSide::Ambiguous,
        (true, false) => InsertionSide::BeforeMarker,
        (false, true) => InsertionSide::AfterMarker,
        (false, false) => InsertionSide::Default,
    }
}

pub(super) fn choose_insertion_run(
    source: &SourceParagraph,
    xml: &str,
    ranges: &[(usize, usize)],
    position: usize,
    side: InsertionSide,
) -> Option<usize> {
    if side == InsertionSide::BeforeMarker {
        return ranges
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (_, end))| *end == position)
            .map(|(index, _)| index)
            .filter(|index| !source.runs[*index].protected);
    }
    if side == InsertionSide::AfterMarker {
        return ranges
            .iter()
            .enumerate()
            .find(|(_, (start, _))| *start == position)
            .map(|(index, _)| index)
            .filter(|index| !source.runs[*index].protected);
    }
    for (index, (start, end)) in ranges.iter().enumerate() {
        if *start < position && position < *end {
            return Some(index);
        }
    }
    if let Some(next) = ranges.iter().position(|(start, _)| *start == position) {
        let next_run = &source.runs[next];
        let previous = next.checked_sub(1);
        let anchor_gap = previous
            .map(|prev| {
                let prev_end = source.runs[prev].run_end;
                let next_start = next_run.run_start;
                prev_end < next_start && gap_has_anchor(&xml[prev_end..next_start])
            })
            .unwrap_or(false);
        if !next_run.protected && !anchor_gap {
            return Some(next);
        }
        if let Some(prev) = previous {
            if !source.runs[prev].protected {
                return Some(prev);
            }
        }
        if !next_run.protected {
            return Some(next);
        }
        return None;
    }
    if let Some(prev) = ranges
        .iter()
        .enumerate()
        .rev()
        .find(|(_, (_, end))| *end == position)
        .map(|(index, _)| index)
    {
        if !source.runs[prev].protected {
            return Some(prev);
        }
    }
    if position == 0 {
        return ranges
            .iter()
            .enumerate()
            .find(|(_, (start, _))| *start == 0)
            .map(|(index, _)| index)
            .filter(|index| !source.runs[*index].protected);
    }
    if let Some((last, (_, _))) = ranges.iter().enumerate().last() {
        if !source.runs[last].protected {
            return Some(last);
        }
    }
    None
}

fn gap_has_anchor(gap: &str) -> bool {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(gap, pos) {
        pos = tag.end;
        let name = tag
            .body
            .strip_prefix('/')
            .unwrap_or(tag.body)
            .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        let local = name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name);
        if is_review_marker(name)
            || matches!(
                local,
                "fldSimple" | "ins" | "del" | "drawing" | "pict" | "hyperlink"
            )
        {
            return true;
        }
    }
    false
}

pub(super) fn push_source_slice(
    desired: &RichParagraph,
    old_text: &str,
    run_start: usize,
    slice_end: usize,
    is_suffix: bool,
    out: &mut Vec<(char, CharStyle)>,
) {
    let slice = &old_text[run_start..slice_end];
    let desired_delta = desired.text.len() as isize - old_text.len() as isize;
    let mut old_byte = run_start;
    for ch in slice.chars() {
        let desired_byte = if is_suffix {
            (old_byte as isize + desired_delta).max(0) as usize
        } else {
            old_byte
        };
        let bounded = desired_byte.min(desired.text.len());
        let char_index = desired.text[..bounded].chars().count();
        out.push((ch, desired.style_at(char_index)));
        old_byte += ch.len_utf8();
    }
}

pub(super) fn collect_desired_chars(
    desired: &RichParagraph,
    start_byte: usize,
    end_byte: usize,
) -> Vec<(char, CharStyle)> {
    let mut out = Vec::new();
    let start_char = desired.text[..start_byte.min(desired.text.len())]
        .chars()
        .count();
    let mut offset = 0usize;
    for ch in desired.text[start_byte..end_byte].chars() {
        out.push((ch, desired.style_at(start_char + offset)));
        offset += 1;
    }
    out
}

pub(super) fn splice_run_text(
    xml: &str,
    run: &SourceRun,
    out_text: &str,
    splices: &mut Vec<FidelitySplice>,
) -> bool {
    if run.text_spans.is_empty() {
        return false;
    }
    let first = &run.text_spans[0];
    if first.text != out_text {
        splices.push(FidelitySplice {
            start: first.text_start,
            end: first.text_end,
            replacement: escape_xml(out_text),
        });
    }
    for span in run.text_spans.iter().skip(1) {
        if !span.text.is_empty() {
            splices.push(FidelitySplice {
                start: span.text_start,
                end: span.text_end,
                replacement: String::new(),
            });
        }
    }
    if needs_preserve(out_text) && !first.has_preserve {
        let tag = &xml[first.open_start..first.open_end];
        splices.push(FidelitySplice {
            start: first.open_start,
            end: first.open_end,
            replacement: preserve_open_tag(tag),
        });
    }
    true
}

fn preserve_open_tag(tag: &str) -> String {
    match tag.rfind('>') {
        Some(at) => format!("{} xml:space=\"preserve\"{}", &tag[..at], &tag[at..]),
        None => tag.to_string(),
    }
}

pub(super) fn needs_preserve(content: &str) -> bool {
    content.starts_with(char::is_whitespace)
        || content.ends_with(char::is_whitespace)
        || content.contains('\u{00A0}')
        || content.contains('\n')
        || content.contains('\t')
        || content.contains("  ")
}

pub(super) fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
