//! Splice explicit cross-run text edits into only the chosen `a:t` nodes (#4845).

use super::edits::Edit;
use super::plan::RunTextEdit;
use super::scan::{unescape_xml, Shape};

/// Validates and queues the `a:t` content splices for one `RewriteRuns`
/// paragraph operation. Only listed source runs are patched; the rebuilt
/// paragraph text must equal the planner's validated combined text.
pub(super) fn push_range_edits(
    xml: &str,
    shape: &Shape,
    index: usize,
    run_edits: &[RunTextEdit],
    combined: &str,
    part: &str,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    let paragraph = shape.paragraphs.get(index).ok_or_else(|| {
        format!("{part}: paragraph {index} is not in the source shape")
    })?;
    if paragraph.field {
        return Err(format!(
            "{part}: paragraph {index} contains a protected field"
        ));
    }
    if paragraph.run_lengths.len() != paragraph.runs.len()
        || paragraph.run_meta.len() != paragraph.runs.len()
        || paragraph.run_lengths.iter().sum::<usize>() != paragraph.text.len()
    {
        return Err(format!(
            "{part}: paragraph {index} run metadata does not match the source XML"
        ));
    }
    let mut seen_runs: Vec<usize> = Vec::new();
    let mut rebuilt = String::new();
    let mut offset = 0usize;
    let mut pending: Vec<(usize, usize, String)> = Vec::new();
    for (run_index, length) in paragraph.run_lengths.iter().enumerate() {
        let run_start = offset;
        let run_end = run_start
            .checked_add(*length)
            .ok_or_else(|| format!("{part}: paragraph {index} run offset overflow"))?;
        offset = run_end;
        let original_text = paragraph
            .text
            .get(run_start..run_end)
            .ok_or_else(|| {
                format!("{part}: paragraph {index} run {run_index} is outside the source text")
            })?
            .to_string();
        let meta = paragraph.run_meta.get(run_index).ok_or_else(|| {
            format!("{part}: paragraph {index} run {run_index} has no style metadata")
        })?;
        if let Some(edit) = run_edits.iter().find(|edit| edit.run == run_index) {
            if seen_runs.contains(&run_index) {
                return Err(format!(
                    "{part}: paragraph {index} run {run_index} is edited more than once"
                ));
            }
            if meta.field {
                return Err(format!(
                    "{part}: paragraph {index} run {run_index} is a protected field"
                ));
            }
            if meta.link {
                return Err(format!(
                    "{part}: paragraph {index} run {run_index} carries a protected link"
                ));
            }
            seen_runs.push(run_index);
            let (start, end) = paragraph.runs.get(run_index).copied().ok_or_else(|| {
                format!("{part}: paragraph {index} run {run_index} does not exist")
            })?;
            let old_content = xml.get(start..end).ok_or_else(|| {
                format!("{part}: paragraph {index} run {run_index} is outside the slide XML")
            })?;
            if unescape_xml(old_content) != original_text {
                return Err(format!(
                    "{part}: paragraph {index} run {run_index} text does not match the source XML"
                ));
            }
            rebuilt.push_str(&edit.text);
            pending.push((start, end, super::scan::escape_xml(&edit.text)));
        } else {
            rebuilt.push_str(&original_text);
        }
    }
    if seen_runs.len() != run_edits.len() {
        return Err(format!(
            "{part}: paragraph {index} range edit targets an unknown run"
        ));
    }
    if rebuilt != combined {
        return Err(format!(
            "{part}: paragraph {index} range edit does not produce the validated paragraph text"
        ));
    }
    for (start, end, replacement) in pending {
        edits.push(Edit::new(start, end, replacement, *seq));
        *seq = seq.saturating_add(1);
    }
    Ok(())
}
