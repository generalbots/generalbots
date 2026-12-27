//! Explicit run addressing for paragraph text edits (#4694 S02).
//!
//! The editor model holds paragraph text, not run spans. A minimal diff inside
//! one run is safe; an edit at a run boundary or crossing runs needs an explicit
//! selected run or must be refused instead of flattening formatting.

use botooxml::formatted_range::{
    replace_formatted_range, FormattedRangeError, FormattedRangeRequest, FormattedRun,
};

use super::plan::RunTextEdit;
use super::scan::Paragraph;
use crate::types::TextRunSelection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SingleRunEdit {
    pub run: usize,
    pub source_start: usize,
    pub source_end: usize,
    pub target_start: usize,
    pub target_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunEditError {
    NoRuns,
    SourceMismatch,
    OutOfRange { run: usize, count: usize },
    DoesNotContain { run: usize },
    Ambiguous { runs: Vec<usize> },
    CrossesRuns,
    IncompleteRange,
    CombinedTextMismatch,
    Range(FormattedRangeError),
}

impl std::fmt::Display for RunEditError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRuns => write!(formatter, "paragraph has no text run"),
            Self::SourceMismatch => {
                write!(formatter, "run lengths do not match the source paragraph text")
            }
            Self::OutOfRange { run, count } => write!(
                formatter,
                "selected run {run} is out of range; paragraph has {count} run(s)"
            ),
            Self::DoesNotContain { run } => {
                write!(formatter, "selected run {run} does not contain the paragraph edit")
            }
            Self::Ambiguous { runs } => {
                let runs = runs
                    .iter()
                    .map(|run| run.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(
                    formatter,
                    "paragraph edit is ambiguous between runs [{runs}]; select a run explicitly"
                )
            }
            Self::CrossesRuns => write!(
                formatter,
                "edit spans multiple runs and cannot be represented without flattening run formatting"
            ),
            Self::IncompleteRange => write!(
                formatter,
                "range selection requires end_run, start_utf16, end_utf16 and replacement"
            ),
            Self::CombinedTextMismatch => write!(
                formatter,
                "range replacement text does not match the edited paragraph"
            ),
            Self::Range(error) => formatter.write_str(error.code()),
        }
    }
}

/// Result of planning an explicit cross-run range replacement (#4845).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RangeRunEdit {
    pub edits: Vec<RunTextEdit>,
    pub combined: String,
}

/// Plans an explicit UTF-16 range replacement by stable source run IDs via the
/// shared native/WASM rule. Only the selected leading/trailing `a:t` nodes
/// receive edits; the validated combined text must match the model paragraph.
pub(crate) fn resolve_range_edit(
    paragraph: &Paragraph,
    model_text: &str,
    selection: &TextRunSelection,
) -> Result<RangeRunEdit, RunEditError> {
    if paragraph.runs.is_empty() {
        return Err(RunEditError::NoRuns);
    }
    if paragraph.run_lengths.len() != paragraph.runs.len()
        || paragraph.run_meta.len() != paragraph.runs.len()
        || paragraph.run_lengths.iter().sum::<usize>() != paragraph.text.len()
    {
        return Err(RunEditError::SourceMismatch);
    }
    let (end_run, start_utf16, end_utf16, replacement) =
        selection.range_parts().ok_or(RunEditError::IncompleteRange)?;
    let mut original = Vec::with_capacity(paragraph.run_lengths.len());
    let mut runs = Vec::with_capacity(paragraph.run_lengths.len());
    let mut offset = 0usize;
    for (index, length) in paragraph.run_lengths.iter().enumerate() {
        let end = offset
            .checked_add(*length)
            .ok_or(RunEditError::SourceMismatch)?;
        let text = paragraph
            .text
            .get(offset..end)
            .ok_or(RunEditError::SourceMismatch)?
            .to_string();
        let meta = paragraph
            .run_meta
            .get(index)
            .ok_or(RunEditError::SourceMismatch)?;
        original.push(text.clone());
        runs.push(FormattedRun {
            run_id: index,
            style_id: meta.style.clone(),
            text,
            field: meta.field || paragraph.field,
            link: meta.link,
            line_break_before: meta.line_break_before,
        });
        offset = end;
    }
    let request = FormattedRangeRequest {
        runs,
        start_run: selection.run,
        end_run,
        start_utf16,
        end_utf16,
        replacement,
        expected_revision: selection.expected_revision,
        current_revision: selection.expected_revision,
    };
    let result = replace_formatted_range(&request).map_err(RunEditError::Range)?;
    if result.combined_text.trim() != model_text.trim() {
        return Err(RunEditError::CombinedTextMismatch);
    }
    let mut edits = Vec::new();
    for fragment in &result.fragments {
        let meta = paragraph
            .run_meta
            .get(fragment.run_id)
            .ok_or(RunEditError::SourceMismatch)?;
        if meta.style != fragment.style_id {
            return Err(RunEditError::SourceMismatch);
        }
        let is_selected = fragment.run_id == selection.run || fragment.run_id == end_run;
        let previous = original
            .get(fragment.run_id)
            .ok_or(RunEditError::SourceMismatch)?;
        if is_selected && fragment.text != *previous {
            edits.push(RunTextEdit {
                run: fragment.run_id,
                text: fragment.text.clone(),
            });
        }
    }
    Ok(RangeRunEdit {
        edits,
        combined: result.combined_text,
    })
}

/// Resolves a replacement of `source` with `target` onto one run. When
/// `requested_run` is present it must exist and contain the changed span;
/// otherwise the inferred run must be unique (a boundary insertion between
/// two runs is refused as ambiguous).
pub(crate) fn resolve_run_edit(
    source: &str,
    target: &str,
    run_lengths: &[usize],
    requested_run: Option<usize>,
) -> Result<SingleRunEdit, RunEditError> {
    if let Some(run) = requested_run {
        if run >= run_lengths.len() {
            return Err(RunEditError::OutOfRange {
                run,
                count: run_lengths.len(),
            });
        }
    }
    if run_lengths.is_empty() {
        return Err(RunEditError::NoRuns);
    }
    if run_lengths.iter().sum::<usize>() != source.len() {
        return Err(RunEditError::SourceMismatch);
    }
    let source_bytes = source.as_bytes();
    let target_bytes = target.as_bytes();
    let limit = source.len().min(target.len());
    let mut prefix = 0usize;
    while prefix < limit && source_bytes[prefix] == target_bytes[prefix] {
        prefix += 1;
    }
    while prefix > 0 && (!source.is_char_boundary(prefix) || !target.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let max_suffix = source.len().saturating_sub(prefix).min(target.len().saturating_sub(prefix));
    let mut suffix = 0usize;
    while suffix < max_suffix
        && source_bytes[source.len() - 1 - suffix] == target_bytes[target.len() - 1 - suffix]
    {
        suffix += 1;
    }
    while suffix > 0
        && (!source.is_char_boundary(source.len() - suffix)
            || !target.is_char_boundary(target.len() - suffix))
    {
        suffix -= 1;
    }
    let source_start = prefix;
    let source_end = source.len() - suffix;
    let target_start = prefix;
    let target_end = target.len() - suffix;

    let mut candidates: Vec<usize> = Vec::new();
    let mut offset = 0usize;
    for (run, length) in run_lengths.iter().enumerate() {
        let run_end = offset.saturating_add(*length);
        if source_start >= offset && source_end <= run_end {
            candidates.push(run);
        }
        offset = run_end;
    }
    if let Some(run) = requested_run {
        if !candidates.contains(&run) {
            return Err(RunEditError::DoesNotContain { run });
        }
        return Ok(SingleRunEdit {
            run,
            source_start,
            source_end,
            target_start,
            target_end,
        });
    }
    match candidates.as_slice() {
        [] => Err(RunEditError::CrossesRuns),
        [run] => Ok(SingleRunEdit {
            run: *run,
            source_start,
            source_end,
            target_start,
            target_end,
        }),
        runs => Err(RunEditError::Ambiguous { runs: runs.to_vec() }),
    }
}

/// Backwards-compatible inferred edit: `Some` only when exactly one run
/// contains the changed span.
#[cfg(test)]
pub(crate) fn single_run_edit(
    source: &str,
    target: &str,
    run_lengths: &[usize],
) -> Option<SingleRunEdit> {
    resolve_run_edit(source, target, run_lengths, None).ok()
}
