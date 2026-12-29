//! Run-level patching of one dirty paragraph (#3263).
//!
//! The paragraph keeps its XML: this module only replaces the content of the
//! `w:t` runs that cover the changed middle of the text, so the runs before and
//! after it — and their `rPr` — stay byte-identical. Anything that cannot be
//! written safely returns `None`, and the caller refuses the whole patch.

use super::scan::{ParagraphSpan, descendants, qualified_name};
use crate::docx_fidelity::fields::{complex_field_depth_before, toggle_on};
use crate::math_omml_scan::next_tag;
use crate::storage_core::decode_html_entities;

/// One replacement in the document XML. `start`/`end` are absolute byte
/// offsets into the part, so the caller can splice them in reverse order.
pub(crate) struct Splice {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

struct TextRun {
    open_start: usize,
    open_end: usize,
    text_start: usize,
    text_end: usize,
    text: String,
    has_preserve: bool,
    writeable: bool,
}

/// Every `w:t` run of one paragraph, skipping the runs of its textbox children,
/// plus the text offsets of structural boundaries (hyperlinks, tabs, breaks).
fn text_runs(
    xml: &str,
    spans: &[ParagraphSpan],
    index: usize,
    initial_complex_depth: usize,
) -> (Vec<TextRun>, Vec<usize>) {
    let span = &spans[index];
    let children: Vec<(usize, usize)> = descendants(spans, index)
        .iter()
        .filter(|child| child.depth == span.depth + 1)
        .map(|child| (child.start, child.end))
        .collect();
    let mut runs = Vec::new();
    let mut boundaries = Vec::new();
    let mut text_len = 0usize;
    let mut pos = span.start;
    let mut deleted_depth = 0usize;
    let mut revision_depth = 0usize;
    let mut simple_depth = 0usize;
    let mut complex_depth = initial_complex_depth;
    let mut run_context_protected = false;
    let mut run_hidden = false;
    let mut run_special = false;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= span.end || tag.end > span.end {
            break;
        }
        if let Some((_, end)) = children
            .iter()
            .find(|(start, end)| tag.start >= *start && tag.start < *end)
        {
            pos = *end;
            continue;
        }
        pos = tag.end;
        let name = qualified_name(tag.body);
        if name == "w:r" {
            if tag.closing {
                run_context_protected = false;
                run_hidden = false;
                run_special = false;
            } else if !tag.self_closing {
                run_context_protected =
                    revision_depth > 0 || simple_depth > 0 || complex_depth > 0;
                run_hidden = false;
                run_special = false;
            }
            continue;
        }
        if name == "w:ins" || name == "w:del" || name == "w:moveFrom" || name == "w:moveTo" {
            let deleted = name == "w:del" || name == "w:moveFrom";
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
            continue;
        }
        if name == "w:hyperlink" {
            boundaries.push(text_len);
            continue;
        }
        if matches!(name, "w:tab" | "w:br") {
            boundaries.push(text_len);
            continue;
        }
        if name == "w:fldSimple" {
            if tag.closing {
                simple_depth = simple_depth.saturating_sub(1);
            } else if !tag.self_closing {
                simple_depth += 1;
            }
            continue;
        }
        if name == "w:fldChar" && !tag.closing {
            run_special = true;
            match crate::math_omml_scan::tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                "begin" => complex_depth += 1,
                "end" => complex_depth = complex_depth.saturating_sub(1),
                _ => {}
            }
            continue;
        }
        if matches!(
            name,
            "w:instrText"
                | "w:delInstrText"
                | "w:drawing"
                | "w:pict"
                | "w:object"
        ) && !tag.closing
        {
            run_special = true;
            continue;
        }
        if matches!(name, "w:vanish" | "w:webHidden" | "w:specVanish") && !tag.closing {
            run_hidden |= toggle_on(tag.body);
            continue;
        }
        if !tag.opening || name != "w:t" {
            continue;
        }
        let Some(close_rel) = xml[tag.end..span.end].find("</w:t>") else {
            break;
        };
        let close = tag.end + close_rel;
        let writeable = !(run_context_protected
            || run_hidden
            || run_special
            || revision_depth > 0
            || simple_depth > 0
            || complex_depth > 0);
        let text = decode_html_entities(&xml[tag.end..close]);
        text_len += text.len();
        runs.push(TextRun {
            open_start: tag.start,
            open_end: tag.end,
            text_start: tag.end,
            text_end: close,
            text,
            has_preserve: xml[tag.start..tag.end].contains("xml:space"),
            writeable,
        });
        pos = close + "</w:t>".len();
    }
    (runs, boundaries)
}

/// The paragraph text the editor model holds: the concatenation of its own
/// `w:t` runs. Equations are `m:t` and stay out of it, exactly like
/// `html_to_paragraphs` removes their mark; a math-only paragraph therefore
/// reads as empty and is not part of the alignable list.
pub(crate) fn paragraph_text(xml: &str, spans: &[ParagraphSpan], index: usize) -> String {
    let depth = complex_field_depth_before(xml, spans[index].start);
    paragraph_text_with_depth(xml, spans, index, depth)
}

pub(crate) fn paragraph_text_with_depth(
    xml: &str,
    spans: &[ParagraphSpan],
    index: usize,
    complex_field_depth: usize,
) -> String {
    let mut text = String::new();
    for run in text_runs(xml, spans, index, complex_field_depth).0 {
        text.push_str(&run.text);
    }
    text
}

/// The splices that turn one paragraph's text into `new_text`, or `None` when
/// the paragraph has no text run that can be written safely.
pub(crate) fn paragraph_splices(
    xml: &str,
    spans: &[ParagraphSpan],
    index: usize,
    new_text: &str,
) -> Option<Vec<Splice>> {
    let depth = complex_field_depth_before(xml, spans[index].start);
    paragraph_splices_with_depth(xml, spans, index, new_text, depth)
}

pub(crate) fn paragraph_splices_with_depth(
    xml: &str,
    spans: &[ParagraphSpan],
    index: usize,
    new_text: &str,
    complex_field_depth: usize,
) -> Option<Vec<Splice>> {
    if new_text.contains(['\n', '\r', '\t']) {
        return None;
    }
    let (runs, boundaries) = text_runs(xml, spans, index, complex_field_depth);
    if runs.is_empty() {
        return None;
    }

    let mut old_text = String::new();
    let mut offsets: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
    for run in &runs {
        let start = old_text.len();
        old_text.push_str(&run.text);
        offsets.push((start, old_text.len()));
    }

    let prefix = common_prefix_len(&old_text, new_text);
    let suffix = common_suffix_len(&old_text, new_text, prefix);
    let changed_start = prefix;
    let changed_end = old_text.len() - suffix;
    let middle = &new_text[prefix..new_text.len() - suffix];

    if changed_start < changed_end {
        if boundaries
            .iter()
            .any(|&boundary| changed_start < boundary && boundary < changed_end)
        {
            return None;
        }
        let touched = offsets
            .iter()
            .filter(|(start, end)| *start < changed_end && *end > changed_start)
            .count();
        if touched > 1 {
            return None;
        }
    }

    let mut plan: Vec<Option<String>> = vec![None; runs.len()];
    if changed_start >= changed_end {
        if !plan_insertion(&mut plan, &offsets, &runs, &old_text, changed_start, middle) {
            return None;
        }
    } else {
        apply_replacement(
            &mut plan,
            &offsets,
            &old_text,
            changed_start,
            changed_end,
            middle,
        )?;
    }

    for (index, planned) in plan.iter().enumerate() {
        if let Some(content) = planned {
            if content != &runs[index].text && !runs[index].writeable {
                return None;
            }
        }
    }

    let mut splices = Vec::new();
    for (idx, planned) in plan.iter().enumerate() {
        let Some(content) = planned else {
            continue;
        };
        let run = &runs[idx];
        if *content == run.text {
            continue;
        }
        splices.push(Splice {
            start: run.text_start,
            end: run.text_end,
            replacement: escape_xml(content),
        });
        if needs_preserve(content) && !run.has_preserve {
            splices.push(Splice {
                start: run.open_start,
                end: run.open_end,
                replacement: preserve_open_tag(xml, run),
            });
        }
    }
    Some(splices)
}

fn apply_replacement(
    plan: &mut [Option<String>],
    offsets: &[(usize, usize)],
    old_text: &str,
    changed_start: usize,
    changed_end: usize,
    middle: &str,
) -> Option<()> {
    let mut first: Option<usize> = None;
    let mut last: Option<usize> = None;
    for (idx, (start, end)) in offsets.iter().enumerate() {
        if *start >= changed_end || *end <= changed_start {
            continue;
        }
        if first.is_none() {
            first = Some(idx);
        }
        last = Some(idx);
    }
    let first = first?;
    let last = last?;
    for idx in first..=last {
        let (start, end) = offsets[idx];
        if start >= changed_end || end <= changed_start {
            continue;
        }
        let head = if start < changed_start {
            &old_text[start..changed_start]
        } else {
            ""
        };
        let tail = if end > changed_end {
            &old_text[changed_end..end]
        } else {
            ""
        };
        let mut content = String::new();
        if idx == first {
            content.push_str(head);
            content.push_str(middle);
        }
        if idx == last {
            content.push_str(tail);
        }
        plan[idx] = Some(content);
    }
    Some(())
}

/// Pure insertion (`old` is fully covered by prefix+suffix): the new middle
/// joins the writeable run at the insertion point, so field results, hidden
/// runs and the surrounding formatting stay untouched.
fn plan_insertion(
    plan: &mut [Option<String>],
    offsets: &[(usize, usize)],
    runs: &[TextRun],
    old_text: &str,
    position: usize,
    middle: &str,
) -> bool {
    for (idx, (start, end)) in offsets.iter().enumerate() {
        if *start < position && position < *end {
            if !runs[idx].writeable {
                return false;
            }
            plan[idx] = Some(format!(
                "{}{}{}",
                &old_text[*start..position],
                middle,
                &old_text[position..*end]
            ));
            return true;
        }
    }
    for (idx, (start, end)) in offsets.iter().enumerate() {
        if *start == position && runs[idx].writeable {
            plan[idx] = Some(format!("{middle}{}", &old_text[*start..*end]));
            return true;
        }
    }
    for (idx, (start, end)) in offsets.iter().enumerate().rev() {
        if *end == position && runs[idx].writeable {
            plan[idx] = Some(format!("{}{}", &old_text[*start..*end], middle));
            return true;
        }
    }
    false
}

fn common_prefix_len(old: &str, new: &str) -> usize {
    let mut prefix = 0;
    for ((at, old_char), (_, new_char)) in old.char_indices().zip(new.char_indices()) {
        if old_char != new_char {
            break;
        }
        prefix = at + old_char.len_utf8();
    }
    prefix
}

fn common_suffix_len(old: &str, new: &str, prefix: usize) -> usize {
    let mut suffix = 0;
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

fn needs_preserve(content: &str) -> bool {
    content.starts_with(char::is_whitespace)
        || content.ends_with(char::is_whitespace)
        || content.contains('\u{00A0}')
        || content.contains('\n')
        || content.contains('\t')
        || content.contains("  ")
}

fn preserve_open_tag(xml: &str, run: &TextRun) -> String {
    let tag = &xml[run.open_start..run.open_end];
    match tag.rfind('>') {
        Some(at) => format!("{} xml:space=\"preserve\"{}", &tag[..at], &tag[at..]),
        None => tag.to_string(),
    }
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
