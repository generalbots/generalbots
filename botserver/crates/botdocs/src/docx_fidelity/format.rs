//! Fidelity-aware paragraph patching (#4248/#4256/#4257).
//!
//! Applies an exact text diff plus the editor's inline style delta to one
//! paragraph. Runs whose style is unchanged keep their original `rPr` and XML
//! byte-for-byte; only affected runs are split, and only the requested
//! bold/italic/underline property is added or removed. Review/field regions and
//! anchors that an edit would cross are refused instead of guessed.

use crate::docx_fidelity::fields::validate_rpr_toggles;
use crate::docx_fidelity::rich::{CharStyle, RichParagraph};
use crate::docx_fidelity::source::{is_review_marker, SourceParagraph, SourceRun};
use crate::math_omml_scan::next_tag;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FidelitySplice {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichPatchResult {
    Splices(Vec<FidelitySplice>),
    Fallback,
    Refuse,
}

pub fn patch_rich_paragraph(
    xml: &str,
    source: &SourceParagraph,
    desired: &RichParagraph,
) -> RichPatchResult {
    if source.runs.is_empty() {
        return RichPatchResult::Fallback;
    }
    if source.has_special_tokens {
        return RichPatchResult::Fallback;
    }
    if source.has_unknown_revision_markup
        || source.runs.iter().any(|run| run.rpr_error.is_some())
    {
        return RichPatchResult::Refuse;
    }
    let old_text = source.display_text.as_str();
    let new_text = desired.text.as_str();
    let prefix = common_prefix_len(old_text, new_text);
    let suffix = common_suffix_len(old_text, new_text, prefix);
    let changed_start = prefix;
    let changed_end = old_text.len().saturating_sub(suffix);
    let middle_end = new_text.len().saturating_sub(suffix);

    for marker in &source.markers {
        if changed_start < marker.offset && marker.offset < changed_end {
            return RichPatchResult::Refuse;
        }
    }

    let mut run_ranges: Vec<(usize, usize)> = Vec::with_capacity(source.runs.len());
    let mut cursor = 0usize;
    for run in &source.runs {
        let start = cursor;
        cursor += run.display_text.len();
        run_ranges.push((start, cursor));
    }

    if changed_start < changed_end {
        for (run, (start, end)) in source.runs.iter().zip(run_ranges.iter()) {
            if run.protected && changed_start < *end && changed_end > *start {
                return RichPatchResult::Refuse;
            }
        }
    } else {
        for (run, (start, end)) in source.runs.iter().zip(run_ranges.iter()) {
            if run.protected && *start < changed_start && changed_start < *end {
                return RichPatchResult::Refuse;
            }
        }
    }

    let insertion_side = if changed_start == changed_end {
        marker_insertion_side(source, changed_start)
    } else {
        InsertionSide::Default
    };
    if insertion_side == InsertionSide::Ambiguous {
        return RichPatchResult::Refuse;
    }
    let target_index = if changed_start < changed_end {
        run_ranges
            .iter()
            .position(|(start, end)| changed_start < *end && changed_end > *start)
    } else {
        choose_insertion_run(
            source,
            xml,
            &run_ranges,
            changed_start,
            insertion_side,
        )
    };
    if let Some(index) = target_index {
        if source.runs[index].protected {
            return RichPatchResult::Refuse;
        }
    } else if insertion_side == InsertionSide::Default {
        return RichPatchResult::Refuse;
    }

    let desired_middle = collect_desired_chars(desired, prefix, middle_end);

    let mut outputs: Vec<Vec<(char, CharStyle)>> = Vec::with_capacity(source.runs.len());
    for (run_index, (run, (start, end))) in source
        .runs
        .iter()
        .zip(run_ranges.iter())
        .enumerate()
    {
        let mut prefix_chars: Vec<(char, CharStyle)> = Vec::new();
        let prefix_end = (*end).min(changed_start);
        if *start < prefix_end {
            push_source_slice(
                desired,
                old_text,
                *start,
                prefix_end,
                false,
                &mut prefix_chars,
            );
        }
        let mut suffix_chars: Vec<(char, CharStyle)> = Vec::new();
        let suffix_start = (*start).max(changed_end);
        if suffix_start < *end {
            push_source_slice(
                desired,
                old_text,
                suffix_start,
                *end,
                true,
                &mut suffix_chars,
            );
        }
        let mut out = prefix_chars;
        if target_index == Some(run_index) {
            out.extend(desired_middle.iter().cloned());
        }
        out.extend(suffix_chars);
        let _ = run;
        outputs.push(out);
    }

    let mut extra_splice: Option<FidelitySplice> = None;
    if target_index.is_none() && !desired_middle.is_empty() {
        let marker_position = match insertion_side {
            InsertionSide::BeforeMarker => source
                .markers
                .iter()
                .filter(|marker| marker.offset == changed_start && is_start_marker(&marker.name))
                .map(|marker| {
                    enclosing_run_bounds(xml, marker.xml_start)
                        .map(|(start, _)| start)
                        .unwrap_or(marker.xml_start)
                })
                .min(),
            InsertionSide::AfterMarker => source
                .markers
                .iter()
                .filter(|marker| {
                    marker.offset == changed_start
                        && (is_end_marker(&marker.name)
                            || marker_local(&marker.name) == "commentReference")
                })
                .map(|marker| {
                    enclosing_run_bounds(xml, marker.xml_start)
                        .map(|(_, end)| end)
                        .unwrap_or(marker.xml_end)
                })
                .max(),
            _ => None,
        };
        let Some(position) = marker_position else {
            return RichPatchResult::Refuse;
        };
        let template = source
            .runs
            .iter()
            .find(|run| !run.protected)
            .map(|run| (run.open_tag.as_str(), run.rpr.as_deref(), run.style));
        let (open_tag, rpr, style) = template.unwrap_or(("<w:r>", None, CharStyle::default()));
        let Some(replacement) = build_runs_xml(open_tag, rpr, style, &desired_middle) else {
            return RichPatchResult::Refuse;
        };
        extra_splice = Some(FidelitySplice {
            start: position,
            end: position,
            replacement,
        });
    }

    for (run, out) in source.runs.iter().zip(outputs.iter()) {
        if run.protected {
            let text: String = out.iter().map(|(ch, _)| *ch).collect();
            if text != run.display_text || out.iter().any(|(_, style)| *style != run.style) {
                return RichPatchResult::Refuse;
            }
        }
    }

    let mut splices: Vec<FidelitySplice> = Vec::new();
    for (run, out) in source.runs.iter().zip(outputs.iter()) {
        let out_text: String = out.iter().map(|(ch, _)| *ch).collect();
        let format_delta = out.iter().any(|(_, style)| *style != run.style);
        if !format_delta {
            if out_text == run.display_text {
                continue;
            }
            if !splice_run_text(xml, run, &out_text, &mut splices) {
                return RichPatchResult::Refuse;
            }
            continue;
        }
        if !run.simple || run.text_spans.is_empty() {
            return RichPatchResult::Refuse;
        }
        if out.is_empty() {
            continue;
        }
        let Some(replacement) = rebuild_run_xml(run, out) else {
            return RichPatchResult::Refuse;
        };
        if replacement != xml[run.run_start..run.run_end] {
            splices.push(FidelitySplice {
                start: run.run_start,
                end: run.run_end,
                replacement,
            });
        }
    }
    if let Some(splice) = extra_splice {
        splices.push(splice);
    }
    splices.sort_by_key(|splice| splice.start);
    RichPatchResult::Splices(splices)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InsertionSide {
    Default,
    BeforeMarker,
    AfterMarker,
    Ambiguous,
}

fn marker_local(name: &str) -> &str {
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
fn enclosing_run_bounds(xml: &str, marker_start: usize) -> Option<(usize, usize)> {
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

fn is_start_marker(name: &str) -> bool {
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

fn is_end_marker(name: &str) -> bool {
    matches!(marker_local(name), "bookmarkEnd" | "commentRangeEnd")
}

fn marker_insertion_side(source: &SourceParagraph, position: usize) -> InsertionSide {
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

fn choose_insertion_run(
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

fn push_source_slice(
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

fn collect_desired_chars(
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

fn splice_run_text(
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

fn needs_preserve(content: &str) -> bool {
    content.starts_with(char::is_whitespace)
        || content.ends_with(char::is_whitespace)
        || content.contains('\u{00A0}')
        || content.contains('\n')
        || content.contains('\t')
        || content.contains("  ")
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn rebuild_run_xml(run: &SourceRun, out: &[(char, CharStyle)]) -> Option<String> {
    build_runs_xml(
        &run.open_tag,
        run.rpr.as_deref(),
        run.style,
        out,
    )
}

fn build_runs_xml(
    open_tag: &str,
    original_rpr: Option<&str>,
    source_style: CharStyle,
    out: &[(char, CharStyle)],
) -> Option<String> {
    let mut groups: Vec<(String, CharStyle)> = Vec::new();
    for (ch, style) in out {
        if let Some(last) = groups.last_mut() {
            if last.1 == *style {
                last.0.push(*ch);
                continue;
            }
        }
        groups.push((ch.to_string(), *style));
    }
    let mut xml = String::new();
    for (text, style) in groups {
        if text.is_empty() {
            continue;
        }
        let rpr = modified_rpr(original_rpr, source_style, style).ok()?;
        xml.push_str(open_tag);
        xml.push_str(&rpr);
        if needs_preserve(&text) {
            xml.push_str("<w:t xml:space=\"preserve\">");
        } else {
            xml.push_str("<w:t>");
        }
        xml.push_str(&escape_xml(&text));
        xml.push_str("</w:t></w:r>");
    }
    Some(xml)
}

fn modified_rpr(
    original_rpr: Option<&str>,
    source: CharStyle,
    target: CharStyle,
) -> Result<String, ()> {
    let original = original_rpr.unwrap_or("");
    if !original.is_empty() {
        validate_rpr_toggles(original).map_err(|_| ())?;
    }
    if source == target {
        return Ok(original.to_string());
    }
    let mut rpr = original.to_string();
    let mut additions: Vec<(&'static str, &'static str)> = Vec::new();
    if source.bold != target.bold {
        rpr = remove_local_tag(&rpr, "w:b");
        if target.bold {
            additions.push(("w:b", "<w:b/>"));
        } else {
            // Always write an explicit off: removing an inherited property
            // would leave the shared style's bold in effect after reopening.
            additions.push(("w:b", "<w:b w:val=\"0\"/>"));
        }
    }
    if source.italic != target.italic {
        if target.italic {
            rpr = remove_local_tag(&rpr, "w:i");
            additions.push(("w:i", "<w:i/>"));
        } else {
            rpr = remove_local_tag(&rpr, "w:i");
        }
    }
    if source.underline != target.underline {
        if target.underline {
            rpr = remove_local_tag(&rpr, "w:u");
            additions.push(("w:u", "<w:u w:val=\"single\"/>"));
        } else {
            rpr = remove_local_tag(&rpr, "w:u");
        }
    }
    if additions.is_empty() {
        return Ok(rpr);
    }
    if rpr.is_empty() {
        rpr = "<w:rPr></w:rPr>".to_string();
    }
    for (name, addition) in additions {
        rpr = insert_rpr_property(&rpr, name, addition);
    }
    Ok(rpr)
}

fn rpr_name(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

/// Schema order of the `CT_RPr` children Word accepts without repair.
fn rpr_rank(name: &str) -> u8 {
    match name {
        "w:rStyle" => 1,
        "w:rFonts" => 2,
        "w:b" => 3,
        "w:bCs" => 4,
        "w:i" => 5,
        "w:iCs" => 6,
        "w:caps" => 7,
        "w:smallCaps" => 8,
        "w:strike" => 9,
        "w:dstrike" => 10,
        "w:outline" => 11,
        "w:shadow" => 12,
        "w:emboss" => 13,
        "w:imprint" => 14,
        "w:noProof" => 15,
        "w:snapToGrid" => 16,
        "w:vanish" => 17,
        "w:webHidden" => 18,
        "w:color" => 19,
        "w:spacing" => 20,
        "w:w" => 21,
        "w:kern" => 22,
        "w:position" => 23,
        "w:sz" => 24,
        "w:szCs" => 25,
        "w:highlight" => 26,
        "w:u" => 27,
        "w:effect" => 28,
        "w:bdr" => 29,
        "w:shd" => 30,
        "w:fitText" => 31,
        "w:vertAlign" => 32,
        "w:rtl" => 33,
        "w:cs" => 34,
        "w:em" => 35,
        "w:lang" => 36,
        "w:eastAsianLayout" => 37,
        "w:specVanish" => 38,
        "w:oMath" => 39,
        _ => 100,
    }
}

/// Inserts one `w:rPr` child at its schema position, preserving every other
/// run property (`rFonts`, `sz`, `lang`, …) and their original order.
fn insert_rpr_property(rpr: &str, name: &str, addition: &str) -> String {
    let Some(close_at) = rpr.rfind("</w:rPr>") else {
        return format!("<w:rPr>{addition}</w:rPr>");
    };
    let target_rank = rpr_rank(name);
    let mut insert_at = close_at;
    let mut pos = 0usize;
    let mut seen_outer = false;
    let mut depth = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        if tag.start >= close_at {
            break;
        }
        pos = tag.end;
        let qualified = rpr_name(tag.body);
        if !seen_outer {
            if qualified == "w:rPr" && !tag.closing {
                seen_outer = true;
            }
            continue;
        }
        if tag.closing {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth == 0 {
            if rpr_rank(qualified) > target_rank {
                insert_at = tag.start;
                break;
            }
        }
        if !tag.self_closing {
            depth += 1;
        }
    }
    format!("{}{}{}", &rpr[..insert_at], addition, &rpr[insert_at..])
}

fn remove_local_tag(xml: &str, name: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        out.push_str(&xml[pos..tag.start]);
        let qualified = tag
            .body
            .strip_prefix('/')
            .unwrap_or(tag.body)
            .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        if qualified == name {
            if !tag.self_closing && !tag.closing {
                if let Some(close) = find_close(xml, tag.end, name) {
                    pos = close;
                    continue;
                }
            }
            pos = tag.end;
            continue;
        }
        out.push_str(&xml[tag.start..tag.end]);
        pos = tag.end;
    }
    out.push_str(&xml[pos..]);
    out
}

fn find_close(xml: &str, from: usize, name: &str) -> Option<usize> {
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        let qualified = tag
            .body
            .strip_prefix('/')
            .unwrap_or(tag.body)
            .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
            .find(|part| !part.is_empty())
            .unwrap_or("");
        if qualified == name && tag.closing {
            return Some(tag.end);
        }
    }
    None
}

fn common_prefix_len(old: &str, new: &str) -> usize {
    let mut prefix = 0usize;
    for ((at, old_char), (_, new_char)) in old.char_indices().zip(new.char_indices()) {
        if old_char != new_char {
            break;
        }
        prefix = at + old_char.len_utf8();
    }
    prefix
}

fn common_suffix_len(old: &str, new: &str, prefix: usize) -> usize {
    let mut suffix = 0usize;
    for ((old_at, old_char), (new_at, new_char)) in
        old.char_indices().rev().zip(new.char_indices().rev())
    {
        if old_char != new_char || old_at < prefix || new_at < prefix {
            break;
        }
        suffix += old_char.len_utf8();
    }
    suffix
}
