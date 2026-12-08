//! Align a shape's source paragraphs with the model's paragraphs (#3268).
//!
//! The same paragraph count keeps the original contract: paragraph *i* of the
//! model rewrites paragraph *i* of the shape. A changed count is no longer a
//! reason to rebuild the deck — a longest-common-subsequence alignment anchors
//! the paragraphs that survived, rewrites the ones whose text changed, drops
//! the ones the model deleted and inserts the ones it added next to a source
//! paragraph (so the new `<a:p>` borrows its bullet and run properties).

use super::plan::ParagraphOp;
use super::scan::Shape;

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
    /// A changed paragraph has multiple source runs whose formatting cannot
    /// be represented by the flat editor model.
    pub run_formatting_unsupported: Option<usize>,
    /// The model added a paragraph and the shape has none to borrow from.
    pub insert_unanchored: bool,
}

impl ParagraphPlan {
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty() && self.unanchored.is_none() && !self.insert_unanchored
    }
}

/// Plans one shape. `model` holds the shape's paragraphs as the editor model
/// sees them (one entry per line, blank lines already dropped).
pub fn plan_shape(shape: &Shape, model: &[String]) -> ParagraphPlan {
    let source: Vec<&str> = shape
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.trim())
        .collect();
    let model: Vec<&str> = model.iter().map(|line| line.trim()).collect();
    if source.len() == model.len() {
        plan_positional(shape, &source, &model)
    } else {
        plan_aligned(shape, &source, &model)
    }
}

fn plan_positional(shape: &Shape, source: &[&str], model: &[&str]) -> ParagraphPlan {
    let mut plan = ParagraphPlan::default();
    for (index, (source_text, model_text)) in source.iter().zip(model.iter()).enumerate() {
        if source_text == model_text {
            plan.preserved += 1;
            continue;
        }
        if shape
            .paragraphs
            .get(index)
            .is_some_and(|paragraph| paragraph.runs.len() > 1)
        {
            plan.run_formatting_unsupported = Some(index);
        } else if has_run(shape, index) {
            plan.ops.push(ParagraphOp::Rewrite {
                index,
                text: (*model_text).to_string(),
            });
            plan.re_emitted += 1;
        } else {
            plan.unanchored = Some(index);
        }
    }
    plan
}

fn plan_aligned(shape: &Shape, source: &[&str], model: &[&str]) -> ParagraphPlan {
    let mut plan = ParagraphPlan::default();
    let pairs = common_pairs(source, model);
    let mut source_match = vec![None; source.len()];
    let mut model_match = vec![None; model.len()];
    for (source_index, model_index) in pairs {
        source_match[source_index] = Some(model_index);
        model_match[model_index] = Some(source_index);
    }

    for (index, matched) in source_match.iter().enumerate() {
        match matched {
            Some(model_index) if source[index] == model[*model_index] => plan.preserved += 1,
            Some(model_index)
                if shape
                    .paragraphs
                    .get(index)
                    .is_some_and(|paragraph| paragraph.runs.len() > 1) =>
            {
                plan.run_formatting_unsupported = Some(index);
            }
            Some(model_index) if has_run(shape, index) => {
                plan.ops.push(ParagraphOp::Rewrite {
                    index,
                    text: model[*model_index].to_string(),
                });
                plan.re_emitted += 1;
            }
            Some(_) => plan.unanchored = Some(index),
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
