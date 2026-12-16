//! Match the editor's slides to the package's slides (#3268, #4259).
//!
//! Stable source identities (persistent presentation id + resolved part) are
//! carried through the imported editor model and matched first. For legacy
//! state without an identity, a unique content fingerprint is the only
//! admissible non-text proof; text similarity is used last. A missing or
//! ambiguous map never authorizes a destructive delete: the alignment reports
//! the ambiguity so the caller can refuse the save.
//!
//! Shape and table entry alignment keeps the original contract: a longest
//! common subsequence anchors unchanged text, and inside each gap the remaining
//! entries pair positionally (an edited entry keeps its slot).

use std::collections::{HashMap, HashSet};

use super::model::ModelSlide;
use super::source::{SourceSlide, SourceTexts};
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
    /// True when two or more slides cannot be distinguished by identity or
    /// content and a structural edit would guess an owner. Callers must refuse
    /// destructive saves instead of dropping or reassigning resources.
    pub ambiguous: bool,
    /// Model indices involved in an ambiguous map.
    pub ambiguous_slides: Vec<usize>,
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

    pub fn is_ambiguous(&self) -> bool {
        self.ambiguous
    }
}

/// Aligns the model slides with the package slides.
pub fn align_slides(source: &SourceTexts, model: &[ModelSlide]) -> SlideAlignment {
    let mut alignment = SlideAlignment::default();
    let mut source_used = vec![false; source.slides.len()];
    let mut model_match: Vec<Option<usize>> = vec![None; model.len()];

    // 1. Stable source identity: one-to-one by persistent presentation id +
    // resolved part. Duplicate model ids are ambiguous rather than guessed.
    let mut source_by_id: HashMap<&str, usize> = HashMap::new();
    for (source_index, slide) in source.slides.iter().enumerate() {
        if !slide.source_id.is_empty() {
            source_by_id.entry(slide.source_id.as_str()).or_insert(source_index);
        }
    }
    let mut claimed_ids: HashSet<&str> = HashSet::new();
    for (model_index, slide) in model.iter().enumerate() {
        let Some(id) = slide
            .source_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let Some(source_index) = source_by_id.get(id).copied() else {
            continue;
        };
        if !claimed_ids.insert(id) {
            alignment.ambiguous = true;
            alignment.ambiguous_slides.push(model_index);
            continue;
        }
        if source_used[source_index] {
            alignment.ambiguous = true;
            alignment.ambiguous_slides.push(model_index);
            continue;
        }
        source_used[source_index] = true;
        model_match[model_index] = Some(source_index);
    }

    // 2. Unique content fingerprint among slides without a usable identity.
    let source_signatures: Vec<String> = source.slides.iter().map(source_signature).collect();
    let model_signatures: Vec<String> = model.iter().map(model_signature).collect();
    let mut source_sig_count: HashMap<&str, usize> = HashMap::new();
    for (index, signature) in source_signatures.iter().enumerate() {
        if !source_used[index] {
            *source_sig_count.entry(signature.as_str()).or_insert(0) += 1;
        }
    }
    let mut model_sig_count: HashMap<&str, usize> = HashMap::new();
    for (index, signature) in model_signatures.iter().enumerate() {
        if model_match[index].is_none() {
            *model_sig_count.entry(signature.as_str()).or_insert(0) += 1;
        }
    }
    for model_index in 0..model.len() {
        if model_match[model_index].is_some() {
            continue;
        }
        let signature = model_signatures[model_index].as_str();
        if model_sig_count.get(signature).copied().unwrap_or(0) != 1
            || source_sig_count.get(signature).copied().unwrap_or(0) != 1
        {
            continue;
        }
        if let Some(source_index) = source_signatures
            .iter()
            .enumerate()
            .find(|(index, candidate)| !source_used[*index] && candidate.as_str() == signature)
            .map(|(index, _)| index)
        {
            source_used[source_index] = true;
            model_match[model_index] = Some(source_index);
        }
    }

    // 3. Text alignment over the remaining slides (legacy state, edited text).
    let remaining_source: Vec<usize> = (0..source.slides.len())
        .filter(|index| !source_used[*index])
        .collect();
    let remaining_model: Vec<usize> = (0..model.len())
        .filter(|index| model_match[*index].is_none())
        .collect();
    let source_texts: Vec<String> = remaining_source
        .iter()
        .map(|index| flatten(&source.slides[*index].texts))
        .collect();
    let model_texts: Vec<String> = remaining_model
        .iter()
        .map(|index| model[*index].flat_text())
        .collect();

    // Duplicate visible text cannot prove ownership across a structural edit.
    if remaining_source.len() != remaining_model.len() {
        let mut source_counts: HashMap<&str, usize> = HashMap::new();
        for text in &source_texts {
            if !text.is_empty() {
                *source_counts.entry(text.as_str()).or_insert(0) += 1;
            }
        }
        let mut model_counts: HashMap<&str, usize> = HashMap::new();
        for text in &model_texts {
            if !text.is_empty() {
                *model_counts.entry(text.as_str()).or_insert(0) += 1;
            }
        }
        for (model_offset, model_index) in remaining_model.iter().enumerate() {
            let text = model_texts.get(model_offset).map(String::as_str).unwrap_or("");
            if source_counts.get(text).copied().unwrap_or(0) > 1
                || model_counts.get(text).copied().unwrap_or(0) > 1
            {
                alignment.ambiguous = true;
                alignment.ambiguous_slides.push(*model_index);
            }
        }
    }

    let source_refs: Vec<&str> = source_texts.iter().map(String::as_str).collect();
    let model_refs: Vec<&str> = model_texts.iter().map(String::as_str).collect();
    let anchors = common_pairs(&source_refs, &model_refs);

    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for source_index in 0..source.slides.len() {
        if let Some(model_index) = model_match
            .iter()
            .position(|slot| *slot == Some(source_index))
        {
            pairs.push((model_index, source_index));
        }
    }
    let mut added: Vec<usize> = Vec::new();
    let mut removed: Vec<usize> = Vec::new();
    let (mut source_cursor, mut model_cursor) = (0usize, 0usize);
    for (source_pos, model_pos) in anchors.iter().copied().chain(std::iter::once((
        remaining_source.len(),
        remaining_model.len(),
    ))) {
        let source_gap = source_pos.saturating_sub(source_cursor);
        let model_gap = model_pos.saturating_sub(model_cursor);
        let paired = source_gap.min(model_gap);
        for offset in 0..paired {
            let model_index = remaining_model[model_cursor + offset];
            let source_index = remaining_source[source_cursor + offset];
            if model_match[model_index].is_none() {
                pairs.push((model_index, source_index));
            }
        }
        for offset in paired..model_gap {
            added.push(remaining_model[model_cursor + offset]);
        }
        for offset in paired..source_gap {
            removed.push(remaining_source[source_cursor + offset]);
        }
        if source_pos < remaining_source.len() && model_pos < remaining_model.len() {
            let model_index = remaining_model[model_pos];
            let source_index = remaining_source[source_pos];
            if model_match[model_index].is_none() {
                pairs.push((model_index, source_index));
            }
        }
        source_cursor = source_pos.saturating_add(1);
        model_cursor = model_pos.saturating_add(1);
    }
    // A moved slide is an addition and deletion of the same text: pair back
    // only when the text is unique on the surviving side. With duplicates the
    // ambiguity above is the safe answer.
    let mut still_added = Vec::new();
    for model_index in added {
        let model_text = model[*model_index].flat_text();
        let matches: Vec<usize> = removed
            .iter()
            .copied()
            .filter(|source_index| {
                flatten(&source.slides[*source_index].texts) == model_text
            })
            .collect();
        if matches.len() == 1
            && !pairs.iter().any(|(_, source)| *source == matches[0])
        {
            let source_index = matches[0];
            removed.retain(|index| *index != source_index);
            pairs.push((model_index, source_index));
        } else {
            if matches.len() > 1 {
                alignment.ambiguous = true;
                alignment.ambiguous_slides.push(model_index);
            }
            still_added.push(model_index);
        }
    }
    pairs.sort_by_key(|(model_index, _)| *model_index);
    pairs.dedup_by_key(|(model_index, _)| *model_index);
    removed.sort_unstable();
    removed.dedup();
    still_added.sort_unstable();
    alignment.pairs = pairs;
    alignment.added = still_added;
    alignment.removed = removed;
    alignment.ambiguous_slides.sort_unstable();
    alignment.ambiguous_slides.dedup();
    alignment
}

fn content_signature(parts: &[String]) -> String {
    parts.join("\u{1f}")
}

fn source_signature(slide: &SourceSlide) -> String {
    let mut parts = vec![
        format!("text:{}", flatten(&slide.texts)),
        format!(
            "notes:{}",
            slide
                .notes
                .as_ref()
                .map(|notes| notes.paragraphs.join("\u{1e}"))
                .unwrap_or_default()
        ),
        format!("pics:{}", slide.pictures),
    ];
    for frame in &slide.picture_frames {
        parts.push(format!(
            "pf:{:.2},{:.2},{:.2},{:.2}",
            frame.x, frame.y, frame.width, frame.height
        ));
    }
    for rotation in &slide.picture_rotations {
        parts.push(format!("pr:{rotation:.2}"));
    }
    parts.push(format!("charts:{}", slide.charts));
    for rotation in &slide.chart_rotations {
        parts.push(format!("cr:{rotation:.2}"));
    }
    for shape in &slide.shapes {
        let emu = shape
            .geometry
            .as_ref()
            .map(|geometry| format!("{:?}", geometry.emu))
            .unwrap_or_else(|| "nogeom".to_string());
        let paragraphs = shape
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.trim())
            .collect::<Vec<_>>()
            .join("\u{1e}");
        parts.push(format!(
            "sp:{emu}:{:.2}:{}:{paragraphs}",
            shape.rotation,
            shape.grouped
        ));
    }
    for table in &slide.tables {
        for row in &table.rows {
            parts.push(format!(
                "tr:{}",
                row.iter()
                    .map(|cell| cell.text.trim())
                    .collect::<Vec<_>>()
                    .join("\u{1e}")
            ));
        }
    }
    content_signature(&parts)
}

fn model_signature(slide: &ModelSlide) -> String {
    let mut parts = vec![
        format!("text:{}", slide.flat_text()),
        format!("notes:{}", slide.notes.join("\u{1e}")),
        format!("pics:{}", slide.pictures),
    ];
    for frame in &slide.picture_frames {
        parts.push(format!(
            "pf:{:.2},{:.2},{:.2},{:.2}",
            frame.x, frame.y, frame.width, frame.height
        ));
    }
    for rotation in &slide.picture_rotations {
        parts.push(format!("pr:{rotation:.2}"));
    }
    parts.push(format!("charts:{}", slide.charts));
    for rotation in &slide.chart_rotations {
        parts.push(format!("cr:{rotation:.2}"));
    }
    for shape in &slide.shapes {
        let paragraphs = shape
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.trim())
            .collect::<Vec<_>>()
            .join("\u{1e}");
        parts.push(format!(
            "sp:{:.2},{:.2},{:.2},{:.2}:{:.2}:{}:{}:{}:{}:{}:{paragraphs}",
            shape.rect.x,
            shape.rect.y,
            shape.rect.width,
            shape.rect.height,
            shape.rotation,
            shape.format.bold.map(|v| v as u8).unwrap_or(2),
            shape.format.italic.map(|v| v as u8).unwrap_or(2),
            shape.format.size_px.map(|v| format!("{v:.2}")).unwrap_or_default(),
            shape.format.color.clone().unwrap_or_default(),
            shape.format.font.clone().unwrap_or_default(),
        ));
    }
    for table in &slide.tables {
        for row in &table.rows {
            parts.push(format!(
                "tr:{}",
                row.iter()
                    .map(|cell| cell.trim())
                    .collect::<Vec<_>>()
                    .join("\u{1e}")
            ));
        }
    }
    for rotation in &slide.table_rotations {
        parts.push(format!("trr:{rotation:.2}"));
    }
    content_signature(&parts)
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
