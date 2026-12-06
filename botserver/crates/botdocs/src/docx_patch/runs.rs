//! Run-level patching of one dirty paragraph (#3263).
//!
//! The paragraph keeps its XML: this module only replaces the content of the
//! `w:t` runs that cover the changed middle of the text, so the runs before and
//! after it — and their `rPr` — stay byte-identical. Anything that cannot be
//! written safely returns `None`, and the caller refuses the whole patch.

use super::scan::{ParagraphSpan, descendants, qualified_name};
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
}

/// Every `w:t` run of one paragraph, skipping the runs of its textbox children.
fn text_runs(xml: &str, spans: &[ParagraphSpan], index: usize) -> Vec<TextRun> {
    let span = &spans[index];
    let children: Vec<(usize, usize)> = descendants(spans, index)
        .iter()
        .filter(|child| child.depth == span.depth + 1)
        .map(|child| (child.start, child.end))
        .collect();
    let mut runs = Vec::new();
    let mut pos = span.start;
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
        if !tag.opening || qualified_name(tag.body) != "w:t" {
            continue;
        }
        let Some(close_rel) = xml[tag.end..span.end].find("</w:t>") else {
            break;
        };
        let close = tag.end + close_rel;
        runs.push(TextRun {
            open_start: tag.start,
            open_end: tag.end,
            text_start: tag.end,
            text_end: close,
            text: decode_html_entities(&xml[tag.end..close]),
            has_preserve: xml[tag.start..tag.end].contains("xml:space"),
        });
        pos = close + "</w:t>".len();
    }
    runs
}

/// The paragraph text the editor model holds: the concatenation of its own
/// `w:t` runs. Equations are `m:t` and stay out of it, exactly like
/// `html_to_paragraphs` removes their mark; a math-only paragraph therefore
/// reads as empty and is not part of the alignable list.
pub(crate) fn paragraph_text(xml: &str, spans: &[ParagraphSpan], index: usize) -> String {
    let mut text = String::new();
    for run in text_runs(xml, spans, index) {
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
    let runs = text_runs(xml, spans, index);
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

    let mut plan: Vec<Option<String>> = vec![None; runs.len()];
    if changed_start >= changed_end {
        plan_insertion(&mut plan, &offsets, &old_text, changed_start, middle);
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
/// joins the run at the insertion point, so the surrounding formatting stays.
fn plan_insertion(
    plan: &mut [Option<String>],
    offsets: &[(usize, usize)],
    old_text: &str,
    position: usize,
    middle: &str,
) {
    for (idx, (start, end)) in offsets.iter().enumerate() {
        if *start < position && position < *end {
            plan[idx] = Some(format!(
                "{}{}{}",
                &old_text[*start..position],
                middle,
                &old_text[position..*end]
            ));
            return;
        }
    }
    for (idx, (start, end)) in offsets.iter().enumerate() {
        if *start == position {
            plan[idx] = Some(format!("{middle}{}", &old_text[*start..*end]));
            return;
        }
    }
    if let Some((idx, (start, end))) = offsets.iter().enumerate().last() {
        plan[idx] = Some(format!("{}{}", &old_text[*start..*end], middle));
    }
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
        || content.contains('\n')
        || content.contains('\t')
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
