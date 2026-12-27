//! Shape alignment between the package's `p:sp` list and the editor model (#3268).

use crate::ooxml::paragraphs::common_pairs;
use crate::ooxml::scan::Shape;

use super::model::ModelShape;
use super::planning::rotation_differs;
use super::shape_plan::model_rect;

/// Matches source `p:sp` entries to model shapes. Exact text anchors are kept
/// first; inside a gap whose sizes differ, shapes are paired by content/geometry
/// similarity instead of blindly taking the first sibling. Two matching labels
/// in nested groups therefore keep their own ids/effects when a neighbouring
/// shape is added or one label is edited.
pub(super) fn align_shapes(
    source: &[Shape],
    model: &[ModelShape],
) -> (Vec<Option<usize>>, Vec<usize>) {
    let source_texts = source_keys(source);
    let model_texts = model_keys(model);
    let source_refs: Vec<&str> = source_texts.iter().map(String::as_str).collect();
    let model_refs: Vec<&str> = model_texts.iter().map(String::as_str).collect();
    let anchors = common_pairs(&source_refs, &model_refs);
    let mut mapping: Vec<Option<usize>> = vec![None; model.len()];
    let mut paired: Vec<bool> = vec![false; source.len()];
    let mut source_cursor = 0usize;
    let mut model_cursor = 0usize;
    for (source_index, model_index) in anchors
        .iter()
        .copied()
        .chain(std::iter::once((source.len(), model.len())))
    {
        let source_gap: Vec<usize> = (source_cursor..source_index).collect();
        let model_gap: Vec<usize> = (model_cursor..model_index).collect();
        if !source_gap.is_empty() || !model_gap.is_empty() {
            let gap_pairs = pair_gap(source, model, &source_gap, &model_gap);
            for (source_pos, model_pos) in gap_pairs {
                if let (Some(slot), Some(flag)) =
                    (mapping.get_mut(model_pos), paired.get_mut(source_pos))
                {
                    *slot = Some(source_pos);
                    *flag = true;
                }
            }
        }
        if source_index < source.len() && model_index < model.len() {
            if let Some(slot) = mapping.get_mut(model_index) {
                *slot = Some(source_index);
            }
            if let Some(flag) = paired.get_mut(source_index) {
                *flag = true;
            }
        }
        source_cursor = source_index.saturating_add(1);
        model_cursor = model_index.saturating_add(1);
    }
    let removed = paired
        .iter()
        .enumerate()
        .filter(|(_, used)| !**used)
        .map(|(index, _)| index)
        .collect();
    (mapping, removed)
}

/// Pairs the source/model entries between two LCS anchors. Equal-size gaps keep
/// the positional contract (an edited entry keeps its slot); unequal gaps pick
/// content/geometry matches first and only fall back to positional pairing when
/// no similarity evidence exists.
fn pair_gap(
    source: &[Shape],
    model: &[ModelShape],
    source_gap: &[usize],
    model_gap: &[usize],
) -> Vec<(usize, usize)> {
    if source_gap.len() == model_gap.len() {
        return source_gap
            .iter()
            .copied()
            .zip(model_gap.iter().copied())
            .collect();
    }
    let n = source_gap.len();
    let m = model_gap.len();
    if n == 0 || m == 0 {
        return Vec::new();
    }
    let width = m.saturating_add(1);
    let mut table = vec![0i32; n.saturating_add(1).saturating_mul(width)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let mut best = table[(i + 1) * width + j].max(table[i * width + j + 1]);
            if let Some(score) = shape_match_score(source, model, source_gap[i], model_gap[j]) {
                let diagonal = score.saturating_add(table[(i + 1) * width + j + 1]);
                best = best.max(diagonal);
            }
            table[i * width + j] = best;
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if let Some(score) = shape_match_score(source, model, source_gap[i], model_gap[j]) {
            if table[i * width + j] == score.saturating_add(table[(i + 1) * width + j + 1]) {
                pairs.push((source_gap[i], model_gap[j]));
                i = i.saturating_add(1);
                j = j.saturating_add(1);
                continue;
            }
        }
        if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i = i.saturating_add(1);
        } else {
            j = j.saturating_add(1);
        }
    }
    if pairs.is_empty() {
        // No content/geometry evidence: keep the legacy positional pairing
        // (shared prefix) so a wholesale retyped shape is still an edit.
        pairs.extend(
            source_gap
                .iter()
                .copied()
                .zip(model_gap.iter().copied()),
        );
    }
    pairs
}

fn shape_match_score(
    source: &[Shape],
    model: &[ModelShape],
    source_pos: usize,
    model_pos: usize,
) -> Option<i32> {
    let source_shape = source.get(source_pos)?;
    let model_shape = model.get(model_pos)?;
    let text_equal = source_text(source_shape) == model_text(model_shape);
    let geometry_close = model_rect(source_shape)
        .is_some_and(|rect| !rect.differs_from(&model_shape.rect));
    if !text_equal && !geometry_close {
        return None;
    }
    let mut score = 0i32;
    if text_equal {
        score = score.saturating_add(10);
    }
    if geometry_close {
        score = score.saturating_add(6);
    }
    if rotation_differs(source_shape.rotation, model_shape.rotation) {
        score = score.saturating_sub(1);
    } else {
        score = score.saturating_add(1);
    }
    Some(score)
}

/// The alignment key of a package shape: its visible paragraphs.
fn source_keys(shapes: &[Shape]) -> Vec<String> {
    shapes.iter().map(source_text).collect()
}

fn source_text(shape: &Shape) -> String {
    shape
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.trim())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The same key for a model shape.
fn model_keys(shapes: &[ModelShape]) -> Vec<String> {
    shapes.iter().map(model_text).collect()
}

fn model_text(shape: &ModelShape) -> String {
    shape
        .paragraphs
        .iter()
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join("\n")
}
