//! Align a shape's source paragraphs with the model's paragraphs (#3268).
//!
//! The same paragraph count keeps the original contract: paragraph *i* of the
//! model rewrites paragraph *i* of the shape. A changed count is no longer a
//! reason to rebuild the deck — a longest-common-subsequence alignment anchors
//! the paragraphs that survived, rewrites the ones whose text changed, drops
//! the ones the model deleted and inserts the ones it added next to a source
//! paragraph (so the new `<a:p>` borrows its bullet and run properties).

use botooxml::formatted_range::FormattedRangeError;

use super::plan::ParagraphOp;
use super::scan::{escape_xml, find_open, Shape};
use crate::types::TextRunSelection;

pub(crate) use super::run_selection::resolve_run_edit;
#[cfg(test)]
pub(crate) use super::run_selection::single_run_edit;

/// What a shape needs, plus the counts for the patch report.
#[derive(Debug, Default, PartialEq)]
pub struct ParagraphPlan {
    pub ops: Vec<ParagraphOp>,
    /// Paragraphs whose text did not change.
    pub preserved: usize,
    /// Paragraphs rewritten or inserted.
    pub re_emitted: usize,
    /// A changed paragraph with no `<a:t>` run: writing it would have to guess.
    pub unanchored: Option<usize>,
    /// A changed paragraph cannot be written into one verified run: the edit
    /// crosses runs, is ambiguous at a boundary, or the selected run is invalid.
    pub run_formatting_unsupported: Option<usize>,
    /// Specific refusal from the shared formatted-range rule (#4845); `None`
    /// keeps the generic run-formatting warning.
    pub run_range_error: Option<FormattedRangeError>,
    /// A changed paragraph contains an `a:fld` field whose semantics would be
    /// destroyed by rewriting its cached `a:t` text.
    pub field_unsupported: Option<usize>,
    /// The model added a paragraph and the shape has none to borrow from.
    pub insert_unanchored: bool,
}

impl ParagraphPlan {
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
            && self.unanchored.is_none()
            && self.field_unsupported.is_none()
            && self.run_formatting_unsupported.is_none()
            && self.run_range_error.is_none()
            && !self.insert_unanchored
    }
}

/// Plans one shape. `model` holds the shape's paragraphs as the editor model
/// sees them (one entry per line, blank lines already dropped). `selection`
/// optionally names the exact model paragraph and run allowed to change; it is
/// verified instead of falling back to diff inference.
pub fn plan_shape(
    shape: &Shape,
    model: &[String],
    selection: Option<TextRunSelection>,
) -> ParagraphPlan {
    if let Some(target) = selection.as_ref() {
        if target.paragraph >= model.len() {
            let mut plan = ParagraphPlan::default();
            plan.run_formatting_unsupported = Some(target.paragraph);
            return plan;
        }
    }
    let source: Vec<&str> = shape
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.trim())
        .collect();
    let model: Vec<&str> = model.iter().map(|line| line.trim()).collect();
    if source.len() == model.len() {
        plan_positional(shape, &source, &model, selection.as_ref())
    } else {
        plan_aligned(shape, &source, &model, selection.as_ref())
    }
}

fn plan_changed(
    shape: &Shape,
    source_index: usize,
    model_index: usize,
    model_text: &str,
    selection: Option<&TextRunSelection>,
    plan: &mut ParagraphPlan,
) {
    let Some(paragraph) = shape.paragraphs.get(source_index) else {
        plan.unanchored = Some(source_index);
        return;
    };
    if paragraph.field {
        plan.field_unsupported = Some(source_index);
        return;
    }
    if paragraph.runs.is_empty() {
        plan.unanchored = Some(source_index);
        return;
    }
    let target = selection.filter(|target| target.paragraph == model_index);
    if selection.is_some_and(|target| {
        target.has_range_fields() && target.paragraph != model_index
    }) {
        plan.run_formatting_unsupported = Some(source_index);
        return;
    }
    if let Some(target) = target.filter(|target| target.has_range_fields()) {
        match super::run_selection::resolve_range_edit(paragraph, model_text, target) {
            Ok(range) => {
                plan.ops.push(ParagraphOp::RewriteRuns {
                    index: source_index,
                    edits: range.edits,
                    combined: range.combined,
                });
                plan.re_emitted += 1;
            }
            Err(super::run_selection::RunEditError::Range(error)) => {
                plan.run_formatting_unsupported = Some(source_index);
                plan.run_range_error = Some(error);
            }
            Err(_) => plan.run_formatting_unsupported = Some(source_index),
        }
        return;
    }
    let requested = target.map(|target| target.run);
    let resolved = if paragraph.runs.len() > 1 || requested.is_some() {
        resolve_run_edit(&paragraph.text, model_text, &paragraph.run_lengths, requested)
            .map(|edit| edit.run)
    } else {
        Ok(0)
    };
    match resolved {
        Ok(run) => {
            plan.ops.push(ParagraphOp::Rewrite {
                index: source_index,
                run: Some(run),
                text: model_text.to_string(),
            });
            plan.re_emitted += 1;
        }
        Err(_) => plan.run_formatting_unsupported = Some(source_index),
    }
}

fn plan_positional(
    shape: &Shape,
    source: &[&str],
    model: &[&str],
    selection: Option<&TextRunSelection>,
) -> ParagraphPlan {
    let mut plan = ParagraphPlan::default();
    for (index, (source_text, model_text)) in source.iter().zip(model.iter()).enumerate() {
        if source_text == model_text {
            plan.preserved += 1;
            continue;
        }
        plan_changed(shape, index, index, model_text, selection, &mut plan);
    }
    plan
}

fn plan_aligned(
    shape: &Shape,
    source: &[&str],
    model: &[&str],
    selection: Option<&TextRunSelection>,
) -> ParagraphPlan {
    let mut plan = ParagraphPlan::default();
    let pairs = common_pairs(source, model);
    let mut source_match = vec![None; source.len()];
    let mut model_match = vec![None; model.len()];
    for (source_index, model_index) in pairs {
        source_match[source_index] = Some(model_index);
        model_match[model_index] = Some(source_index);
    }
    if let Some(target) = selection {
        if model_match.get(target.paragraph).copied().flatten().is_none() {
            plan.run_formatting_unsupported = Some(target.paragraph);
            return plan;
        }
    }

    for (index, matched) in source_match.iter().enumerate() {
        match matched {
            Some(model_index) if source[index] == model[*model_index] => plan.preserved += 1,
            Some(model_index) => plan_changed(
                shape,
                index,
                *model_index,
                model[*model_index],
                selection,
                &mut plan,
            ),
            None => plan.ops.push(ParagraphOp::Remove { index }),
        }
    }

    for (model_index, matched) in model_match.iter().enumerate() {
        if matched.is_some() {
            continue;
        }
        let Some((anchor, after)) = anchor_for(&source_match, model_index) else {
            plan.insert_unanchored = true;
            continue;
        };
        plan.ops.push(ParagraphOp::Insert {
            anchor,
            after,
            text: model[model_index].to_string(),
        });
        plan.re_emitted += 1;
    }
    plan
}

/// The whole `<a:p>` is replaced by a copy of `template`'s paragraph and run
/// properties carrying `text`. A new bullet must inherit the indent, level and
/// font of the bullet it was typed next to, not the deck default. A new shape
/// borrows its text frame the same way (#3268), which is why the renderer lives
/// here and not inside the text patch.
pub(crate) fn render_paragraph(template: &str, text: &str) -> Option<String> {
    let open_end = template.find('>')? + 1;
    let open = template.get(..open_end)?;
    let close_start = template.len().checked_sub("</a:p>".len())?;
    let body = template.get(open_end..close_start)?;
    let properties = leading_element(body, "<a:pPr");
    let run_properties = run_properties(body);
    Some(format!(
        "{open}{properties}<a:r>{run_properties}<a:t>{}</a:t></a:r></a:p>",
        escape_xml(text)
    ))
}

/// The `<a:pPr>`/`<a:rPr>` element a body starts with, verbatim — empty when
/// the first child is something else.
fn leading_element<'a>(body: &'a str, tag: &str) -> &'a str {
    if !body.starts_with(tag) {
        return "";
    }
    let Some(tag_end) = body.find('>') else {
        return "";
    };
    if body.get(..tag_end).unwrap_or("").ends_with('/') {
        return body.get(..=tag_end).unwrap_or("");
    }
    let close_tag = format!("</{}>", tag.trim_start_matches('<'));
    match body.find(&close_tag) {
        Some(close) => body.get(..close + close_tag.len()).unwrap_or(""),
        None => "",
    }
}

fn run_properties(body: &str) -> &str {
    let Some(open) = find_open(body, 0, "<a:r") else {
        return "";
    };
    let Some(tag_end) = body.get(open..).and_then(|rest| rest.find('>')) else {
        return "";
    };
    let inner_start = open + tag_end + 1;
    let Some(inner) = body.get(inner_start..) else {
        return "";
    };
    let Some(close) = inner.find("</a:r>") else {
        return "";
    };
    leading_element(inner.get(..close).unwrap_or(""), "<a:rPr")
}

fn has_run(shape: &Shape, index: usize) -> bool {
    shape
        .paragraphs
        .get(index)
        .map(|paragraph| !paragraph.runs.is_empty())
        .unwrap_or(false)
}

/// Where an inserted paragraph should anchor: the closest preceding source
/// paragraph (insert after it), otherwise the closest following one (insert
/// before it). Unmatched source paragraphs are valid anchors too — they are
/// removed at the same boundary, which keeps the new `<a:p>` in this text body.
fn anchor_for(source_match: &[Option<usize>], model_index: usize) -> Option<(usize, bool)> {
    if source_match.is_empty() {
        return None;
    }
    let preceding = source_match
        .iter()
        .take_while(|matched| match matched {
            Some(index) => *index < model_index,
            None => true,
        })
        .count();
    if preceding > 0 {
        return Some((preceding - 1, true));
    }
    let following = source_match.iter().position(|matched| {
        matches!(matched, Some(index) if *index > model_index)
    });
    Some((following.unwrap_or(0), false))
}

/// Longest common subsequence of two text lists, as (source, model) index
/// pairs in ascending order. Equal text is the anchor; inserting or deleting
/// one entry does not move the others. Shared with the slide alignment, where
/// the entries are whole slides (#3268).
pub fn common_pairs(source: &[&str], model: &[&str]) -> Vec<(usize, usize)> {
    let rows = source.len() + 1;
    let columns = model.len() + 1;
    let mut table = vec![0usize; rows * columns];
    for row in (0..source.len()).rev() {
        for column in (0..model.len()).rev() {
            let value = if source[row] == model[column] {
                table[(row + 1) * columns + column + 1] + 1
            } else {
                table[(row + 1) * columns + column].max(table[row * columns + column + 1])
            };
            table[row * columns + column] = value;
        }
    }

    let mut pairs = Vec::new();
    let (mut row, mut column) = (0, 0);
    while row < source.len() && column < model.len() {
        if source[row] == model[column] {
            pairs.push((row, column));
            row += 1;
            column += 1;
        } else if table[(row + 1) * columns + column] >= table[row * columns + column + 1] {
            row += 1;
        } else {
            column += 1;
        }
    }
    pairs
}
