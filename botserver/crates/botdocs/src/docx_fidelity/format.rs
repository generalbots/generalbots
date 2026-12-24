//! Fidelity-aware paragraph patching (#4248/#4256/#4257).
//!
//! Applies an exact text diff plus the editor's inline style delta to one
//! paragraph. Runs whose style is unchanged keep their original `rPr` and XML
//! byte-for-byte; only affected runs are split, and only the requested
//! bold/italic/underline property is added or removed. Review/field regions and
//! anchors that an edit would cross are refused instead of guessed.

use crate::docx_fidelity::rich::{CharStyle, RichParagraph};
use crate::docx_fidelity::source::SourceParagraph;

#[path = "format_helpers.rs"]
mod helpers;
#[path = "format_rpr.rs"]
mod rpr;

use helpers::{
    choose_insertion_run, collect_desired_chars, enclosing_run_bounds, is_end_marker,
    is_start_marker, marker_insertion_side, marker_local, push_source_slice, splice_run_text,
    InsertionSide,
};
use rpr::{build_runs_xml, rebuild_run_xml};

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
