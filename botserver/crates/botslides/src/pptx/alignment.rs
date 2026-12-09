//! Match the editor's slides to the package's slides (#3268).
//!
//! The editor model and the package are two lists of slides. Editing text keeps
//! a slide in place, adding one inserts it, deleting one removes it — and the
//! model tells us which is which only through the text each slide holds. The
//! alignment therefore takes a longest-common-subsequence over the slide text:
//! slides that still match anchor the mapping, and inside each gap the
//! remaining slides pair up positionally (an edited slide) while the leftovers
//! are an addition or a deletion.

use super::model::ModelSlide;
use super::source::SourceTexts;
use crate::ooxml::paragraphs::common_pairs;

/// Which model slide comes from which package slide.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SlideAlignment {
    /// `(model index, source index)` in model order.
    pub pairs: Vec<(usize, usize)>,
    /// Model indices the package does not have: slides to add.
    pub added: Vec<usize>,
    /// Source indices the model no longer has: slides to remove.
    pub removed: Vec<usize>,
}

impl SlideAlignment {
    /// The source slide behind a model slide, when it already exists.
    pub fn source_of(&self, model_index: usize) -> Option<usize> {
        self.pairs
            .iter()
            .find(|(model, _)| *model == model_index)
            .map(|(_, source)| *source)
    }

    /// Model order as source indices; `None` marks a slide that will be new.
    pub fn order(&self, model_len: usize) -> Vec<Option<usize>> {
        (0..model_len).map(|index| self.source_of(index)).collect()
    }

    pub fn is_structural(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty()
    }
}

/// Aligns the model slides with the package slides.
pub fn align_slides(source: &SourceTexts, model: &[ModelSlide]) -> SlideAlignment {
    let source_texts: Vec<String> = source.slides.iter().map(|slide| flatten(&slide.texts)).collect();
    let model_texts: Vec<String> = model.iter().map(ModelSlide::flat_text).collect();
    let source_refs: Vec<&str> = source_texts.iter().map(String::as_str).collect();
    let model_refs: Vec<&str> = model_texts.iter().map(String::as_str).collect();
    let anchors = common_pairs(&source_refs, &model_refs);

    let mut alignment = SlideAlignment::default();
    let (mut source_cursor, mut model_cursor) = (0usize, 0usize);
    for (source_index, model_index) in anchors.iter().copied().chain(std::iter::once((
        source_texts.len(),
        model_texts.len(),
    ))) {
        let source_gap = source_index.saturating_sub(source_cursor);
        let model_gap = model_index.saturating_sub(model_cursor);
        let paired = source_gap.min(model_gap);
        for offset in 0..paired {
            alignment
                .pairs
                .push((model_cursor + offset, source_cursor + offset));
        }
        for offset in paired..model_gap {
            alignment.added.push(model_cursor + offset);
        }
        for offset in paired..source_gap {
            alignment.removed.push(source_cursor + offset);
        }
        if source_index < source_texts.len() && model_index < model_texts.len() {
            alignment.pairs.push((model_index, source_index));
        }
        source_cursor = source_index.saturating_add(1);
        model_cursor = model_index.saturating_add(1);
    }
    // A slide that merely moved is an *addition* and a *deletion* of the same
    // text: pair those back up so a reorder stays a reorder (#3268).
    let mut removed = alignment.removed;
    let mut still_added = Vec::new();
    for model_index in alignment.added {
        match removed
            .iter()
            .position(|source_index| source_texts[*source_index] == model_texts[model_index])
        {
            Some(position) => {
                let source_index = removed.remove(position);
                alignment.pairs.push((model_index, source_index));
            }
            None => still_added.push(model_index),
        }
    }
    alignment.added = still_added;
    alignment.removed = removed;
    alignment.pairs.sort_by_key(|(model_index, _)| *model_index);
    alignment
}

/// Model lines joined the way the slide anchors are compared.
fn flatten(paragraphs: &[String]) -> String {
    paragraphs
        .iter()
        .map(|paragraph| paragraph.trim())
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Align two lists of block keys — the shapes of one slide, or the rows and
/// columns of one table (#3268).
///
/// The rule is the slide rule: the longest common subsequence anchors the
/// entries that kept their text, and inside each gap the leftovers pair up
/// positionally. An entry whose text changed therefore keeps its slot (and its
/// formatting, which is patched in place) instead of becoming a deletion plus
/// an insertion. What remains is a genuine addition or deletion.
///
/// Returns, per model entry, the source entry it reuses, plus the source
/// entries the model dropped.
pub fn align_entries(source: &[String], model: &[String]) -> (Vec<Option<usize>>, Vec<usize>) {
    let source_refs: Vec<&str> = source.iter().map(String::as_str).collect();
    let model_refs: Vec<&str> = model.iter().map(String::as_str).collect();
    let anchors = common_pairs(&source_refs, &model_refs);
    let mut mapping: Vec<Option<usize>> = vec![None; model.len()];
    let mut paired: Vec<bool> = vec![false; source.len()];
    let (mut source_cursor, mut model_cursor) = (0usize, 0usize);

    for (source_index, model_index) in anchors
        .iter()
        .copied()
        .chain(std::iter::once((source.len(), model.len())))
    {
        let source_gap = source_index.saturating_sub(source_cursor);
        let model_gap = model_index.saturating_sub(model_cursor);
        let shared = source_gap.min(model_gap);
        for offset in 0..shared {
            mapping[model_cursor + offset] = Some(source_cursor + offset);
            paired[source_cursor + offset] = true;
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
