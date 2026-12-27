//! Emits a tracked replacement inside one plain run (#4830).
//!
//! Only the selected run is split at valid text boundaries. The deletion is
//! wrapped in `w:del` with `w:delText` and the insertion in `w:ins` with `w:t`;
//! both reuse the source run's `w:rPr`, whitespace preservation and escaping.

use crate::docx_fidelity::source::parse_source_paragraph;
use crate::math_omml_scan::{next_tag, tag_attr};

use super::{RevisionError, TrackReplacementRequest};

const MAX_ID_BYTES: usize = 32;

pub fn next_part_id(xml: &str) -> u64 {
    let mut max = 0u64;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        let Some(value) = tag_attr(tag.body, "w:id") else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() || value.len() > MAX_ID_BYTES || !value.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(parsed) = value.parse::<u64>() {
            max = max.max(parsed);
        }
    }
    max.saturating_add(1)
}

pub(super) fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn needs_preserve(text: &str) -> bool {
    text.starts_with(char::is_whitespace)
        || text.ends_with(char::is_whitespace)
        || text.contains('\u{00A0}')
        || text.contains('\n')
        || text.contains('\t')
        || text.contains("  ")
}

fn run_fragment(
    open_tag: &str,
    rpr: Option<&str>,
    text_tag: &str,
    text: &str,
) -> String {
    let mut out = String::new();
    out.push_str(open_tag);
    if let Some(rpr) = rpr {
        out.push_str(rpr);
    }
    if needs_preserve(text) {
        out.push_str(&format!("<{text_tag} xml:space=\"preserve\">"));
    } else {
        out.push_str(&format!("<{text_tag}>"));
    }
    out.push_str(&escape_xml(text));
    out.push_str(&format!("</{text_tag}></w:r>"));
    out
}

fn revision_wrapper(
    tag: &str,
    id: u64,
    author: &str,
    date: &str,
    inner: &str,
) -> String {
    format!(
        "<w:{tag} w:id=\"{id}\" w:author=\"{}\" w:date=\"{}\">{inner}</w:{tag}>",
        escape_xml(author),
        escape_xml(date)
    )
}

pub(super) fn track_replacement_xml(
    xml: &str,
    request: &TrackReplacementRequest<'_>,
) -> Result<Option<String>, RevisionError> {
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let span = spans
        .get(request.paragraph)
        .ok_or(RevisionError::InvalidParagraph)?;
    if request.start > request.end {
        return Err(RevisionError::InvalidSelection);
    }
    let source = parse_source_paragraph(xml, span.start, span.end);
    if !source.display_text.is_char_boundary(request.start)
        || !source.display_text.is_char_boundary(request.end)
        || request.end > source.display_text.len()
    {
        return Err(RevisionError::InvalidSelection);
    }
    let old_text = &source.display_text[request.start..request.end];
    if old_text == request.replacement && request.start < request.end {
        return Ok(None);
    }
    if request.author.trim().is_empty() || request.author.len() > 256 || request.date.len() > 64 {
        return Err(RevisionError::InvalidReplacement);
    }
    let mut chosen: Option<(usize, usize, usize)> = None;
    let mut cursor = 0usize;
    for (index, run) in source.runs.iter().enumerate() {
        let run_start = cursor;
        cursor += run.display_text.len();
        let overlaps = if request.start == request.end {
            run_start <= request.start && request.start <= cursor
        } else {
            run_start < request.end && cursor > request.start
        };
        if !overlaps {
            continue;
        }
        if chosen.is_some() {
            return Err(RevisionError::InvalidSelection);
        }
        chosen = Some((index, run_start, cursor));
    }
    let Some((run_index, run_start, run_end)) = chosen else {
        return Err(RevisionError::InvalidSelection);
    };
    let run = &source.runs[run_index];
    if run.protected || run.rpr_error.is_some() || !run.simple {
        return Err(RevisionError::ProtectedField);
    }
    let local_start = request.start - run_start;
    let local_end = request.end - run_start;
    if local_end > run.display_text.len() {
        return Err(RevisionError::InvalidSelection);
    }
    let single_span = run
        .text_spans
        .len() == 1
        && run.text_spans[0].text == run.display_text
        && run.tokens.iter().all(|token| {
            matches!(token, &crate::docx_fidelity::source::RunToken::Text(0))
        });
    if !single_span || run.rpr.as_deref().map(|rpr| rpr.contains("rPrChange")).unwrap_or(false) {
        return Err(RevisionError::UnsupportedMarkup);
    }
    let _ = run_end;
    let head = &run.display_text[..local_start];
    let tail = &run.display_text[local_end..];
    let open_tag = if run.open_tag.starts_with("<w:r") {
        run.open_tag.as_str()
    } else {
        return Err(RevisionError::UnsupportedMarkup);
    };
    let rpr = run.rpr.as_deref();
    let mut replacement = String::new();
    if !head.is_empty() {
        replacement.push_str(&run_fragment(open_tag, rpr, "w:t", head));
    }
    let next_id = next_part_id(xml);
    if !old_text.is_empty() {
        let del_run = run_fragment(open_tag, rpr, "w:delText", old_text);
        replacement.push_str(&revision_wrapper(
            "del",
            next_id,
            request.author,
            request.date,
            &del_run,
        ));
    }
    if !request.replacement.is_empty() {
        let ins_run = run_fragment(open_tag, rpr, "w:t", request.replacement);
        replacement.push_str(&revision_wrapper(
            "ins",
            next_id.saturating_add(1),
            request.author,
            request.date,
            &ins_run,
        ));
    }
    if !tail.is_empty() {
        replacement.push_str(&run_fragment(open_tag, rpr, "w:t", tail));
    }
    if replacement.is_empty() {
        return Err(RevisionError::InvalidReplacement);
    }
    let mut staged = String::with_capacity(xml.len() + replacement.len());
    staged.push_str(&xml[..run.run_start]);
    staged.push_str(&replacement);
    staged.push_str(&xml[run.run_end..]);
    Ok(Some(staged))
}
