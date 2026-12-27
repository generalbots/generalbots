//! Splice edited text, paragraphs, rectangles, cells and structure into slide
//! parts (#3268).
//!
//! A part is rewritten from one [`SlidePatch`] (text, rectangles, cell text) and
//! one [`SlideStructure`] (a shape the model added or removed, a table whose
//! grid changed) in a **single pass**: both plans are addressed in the source
//! package's coordinates, so applying them separately would shift the shape and
//! table indices of the second one. Every edit is a byte splice on the original
//! slide XML, so tags, attributes and the parts the model does not represent
//! stay exactly as the author saved them. The ZIP itself is written by
//! [`super::package`], which raw-copies every untouched entry.

use super::edits::{apply_edits, emu_value, single_line, Edit};
use super::format_patch::{plan_shape_fill, plan_shape_format};
use super::group_patch::{push_group_offset_edits, verify_group_translation};
use super::package::rewrite_package;
use super::paragraphs::{render_paragraph, resolve_run_edit};
use super::plan::{GeometryPx, ParagraphOp, SlidePatch, SlideStructure, MIN_EXTENT_PX};
use super::scan::{escape_xml, scan_shapes, shape_identity_issue, unescape_xml, Shape};
use super::structure::slide_structure_edits;
use super::table;

/// A patched package and how many slide parts were rewritten.
#[derive(Debug)]
pub struct PatchedPackage {
    pub bytes: Vec<u8>,
    pub slides_patched: usize,
}

/// Writes every text plan into the original package, leaving all other parts —
/// theme, masters, layouts, notes, charts, media — byte-identical.
pub fn update_pptx_parts(
    original: &[u8],
    patches: &[SlidePatch],
) -> Result<PatchedPackage, String> {
    update_pptx_parts_and_structure(original, patches, &[])
}

/// Writes the text plan and the structural plan of each part in one pass.
pub fn update_pptx_parts_and_structure(
    original: &[u8],
    patches: &[SlidePatch],
    structures: &[SlideStructure],
) -> Result<PatchedPackage, String> {
    if patches.is_empty() && structures.is_empty() {
        // A save with no edit must hand back the very same file.
        return Ok(PatchedPackage {
            bytes: original.to_vec(),
            slides_patched: 0,
        });
    }
    let mut targets: Vec<String> = patches.iter().map(|patch| patch.part.clone()).collect();
    for structure in structures {
        if !targets.contains(&structure.part) {
            targets.push(structure.part.clone());
        }
    }
    let mut slides_patched = 0usize;

    let bytes = rewrite_package(original, &targets, |name, content| {
        let patch = patches.iter().find(|patch| patch.part == name);
        let structure = structures.iter().find(|value| value.part == name);
        let planned = patch.filter(|patch| !patch.is_empty());
        let structural = structure.filter(|value| !value.is_empty());
        if planned.is_none() && structural.is_none() {
            return Ok(None);
        }
        let current = String::from_utf8_lossy(content);
        match patch_slide_xml(&current, planned, structural)? {
            Some(patched) => {
                slides_patched = slides_patched.saturating_add(1);
                Ok(Some(patched.into_bytes()))
            }
            None => Ok(None),
        }
    })?;

    Ok(PatchedPackage {
        bytes,
        slides_patched,
    })
}

/// Splices one slide part. `Ok(None)` means the plan changed nothing.
fn patch_slide_xml(
    xml: &str,
    patch: Option<&SlidePatch>,
    structure: Option<&SlideStructure>,
) -> Result<Option<String>, String> {
    let part = patch
        .map(|patch| patch.part.as_str())
        .or_else(|| structure.map(|structure| structure.part.as_str()))
        .unwrap_or("");
    if let Some(issue) = shape_identity_issue(xml) {
        return Err(format!("{part}: {}", issue.describe()));
    }
    let shapes = scan_shapes(xml);
    let tables = table::scan_tables(xml);
    let timing = super::timing::scan_timing(xml);
    let mut edits: Vec<Edit> = Vec::new();
    let mut seq = 0usize;

    if let Some(patch) = patch {
        for shape_patch in &patch.shapes {
            let changes_paragraph_count = shape_patch.paragraphs.iter().any(|op| {
                matches!(
                    op,
                    ParagraphOp::Remove { .. } | ParagraphOp::Insert { .. }
                )
            });
            if changes_paragraph_count {
                let shape_index = resolve_shape_index(
                    &patch.part,
                    &shapes,
                    shape_patch.shape,
                    shape_patch.shape_id,
                )?;
                if let Some(id) = shapes.get(shape_index).and_then(|shape| shape.id) {
                    if timing.paragraph_edit_forbidden(id) {
                        return Err(format!(
                            "{}: shape {} is an animated paragraph target and cannot split its paragraph range",
                            patch.part, shape_index
                        ));
                    }
                }
            }
        }
        plan_edits(xml, patch, &shapes, &tables, &mut edits, &mut seq)?;
    }
    if let Some(structure) = structure {
        for group in &structure.groups {
            push_group_offset_edits(&structure.part, &timing, group, &mut edits, &mut seq)?;
        }
        let structural = slide_structure_edits(xml, structure)?;
        // Structural splices run after the text ones so a shape that is both
        // edited and cloned keeps the model's order at a shared offset.
        for (offset, mut edit) in structural.into_iter().enumerate() {
            edit.seq = edits.len().saturating_add(offset);
            edits.push(edit);
        }
    }

    if edits.is_empty() { return Ok(None); }
    let patched = apply_edits(xml, edits)?;
    if let Some(structure) = structure {
        if !structure.groups.is_empty() {
            verify_group_translation(xml, &patched, &timing, &structure.part, &structure.groups)?;
        }
    }
    Ok(Some(patched))
}

/// Resolves a planned shape to the scanned `p:sp` index. A persisted
/// `p:cNvPr/@id` wins over the positional index; a missing or duplicated id is
/// refused instead of patching a guess.
fn resolve_shape_index(
    part: &str,
    shapes: &[Shape],
    shape_index: usize,
    shape_id: Option<u32>,
) -> Result<usize, String> {
    if let Some(id) = shape_id {
        let mut matches = shapes
            .iter()
            .enumerate()
            .filter(|(_, shape)| shape.id == Some(id))
            .map(|(index, _)| index);
        let first = matches.next();
        if matches.next().is_some() {
            return Err(format!(
                "{part}: shape id {id} is ambiguous because it appears more than once"
            ));
        }
        return first.ok_or_else(|| {
            format!("{part}: shape id {id} is not in the source package")
        });
    }
    if shape_index < shapes.len() {
        Ok(shape_index)
    } else {
        Err(format!(
            "{part}: shape {shape_index} is not in the source package"
        ))
    }
}

/// Every text/geometry/cell splice of one [`SlidePatch`].
fn plan_edits(
    xml: &str,
    patch: &SlidePatch,
    shapes: &[Shape],
    tables: &[table::TableFrame],
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    for shape_patch in &patch.shapes {
        let shape_index = resolve_shape_index(
            &patch.part,
            shapes,
            shape_patch.shape,
            shape_patch.shape_id,
        )?;
        let shape = shapes.get(shape_index).ok_or_else(|| {
            format!(
                "{}: shape {} is not in the source package",
                patch.part, shape_index
            )
        })?;
        if let Some(geometry) = shape_patch.geometry {
            push_geometry_edits(&patch.part, shape_index, shape, geometry, edits, seq)?;
        }
        for op in &shape_patch.paragraphs {
            push_paragraph_edit(xml, shape, op, &patch.part, edits, seq)?;
        }
        if let Some(desired) = &shape_patch.format {
            // A formatting edit and a removed paragraph never write the same
            // bytes; a run inside a paragraph that is being dropped is skipped
            // because the removal already takes its properties with it.
            let removed: Vec<(usize, usize)> = shape_patch
                .paragraphs
                .iter()
                .filter_map(|op| match op {
                    ParagraphOp::Remove { index } => shape
                        .paragraphs
                        .get(*index)
                        .map(|paragraph| (paragraph.start, paragraph.end)),
                    _ => None,
                })
                .collect();
            for format_edit in plan_shape_format(xml, &shape.format, desired) {
                let dropped = removed
                    .iter()
                    .any(|(start, end)| format_edit.start >= *start && format_edit.end <= *end);
                if dropped {
                    continue;
                }
                edits.push(Edit::new(
                    format_edit.start,
                    format_edit.end,
                    format_edit.replacement,
                    *seq,
                ));
                *seq = seq.saturating_add(1);
            }
        }
        if let Some(fill) = &shape_patch.fill {
            let edit = plan_shape_fill(xml, shape, fill)
                .map_err(|error| format!("{}: shape {shape_index}: {error}", patch.part))?;
            if let Some(edit) = edit {
                edits.push(Edit::new(
                    edit.start,
                    edit.end,
                    edit.replacement,
                    *seq,
                ));
                *seq = seq.saturating_add(1);
            }
        }
    }

    for table_patch in &patch.tables {
        let frame = tables.get(table_patch.table).ok_or_else(|| {
            format!(
                "{}: table {} is not in the source package",
                patch.part, table_patch.table
            )
        })?;
        for cell_edit in &table_patch.cells {
            let cell = frame
                .rows
                .get(cell_edit.row)
                .and_then(|row| row.get(cell_edit.column))
                .ok_or_else(|| {
                    format!(
                        "{}: table {} has no cell {}:{}",
                        patch.part, table_patch.table, cell_edit.row, cell_edit.column
                    )
                })?;
            if cell.text.trim() == cell_edit.text.trim() {
                continue;
            }
            let runs = table::cell_runs(xml, cell).ok_or_else(|| {
                format!(
                    "{}: table {} cell {}:{} has no text run",
                    patch.part, table_patch.table, cell_edit.row, cell_edit.column
                )
            })?;
            let text = single_line(&cell_edit.text);
            for (run_index, (start, end)) in runs.iter().enumerate() {
                edits.push(Edit::new(
                    *start,
                    *end,
                    if run_index == 0 {
                        escape_xml(&text)
                    } else {
                        String::new()
                    },
                    *seq,
                ));
                *seq = seq.saturating_add(1);
            }
        }
    }
    Ok(())
}

fn push_geometry_edits(
    part: &str,
    shape_index: usize,
    shape: &Shape,
    geometry: GeometryPx,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    let Some(source) = shape.geometry.as_ref() else {
        return Err(format!(
            "{part}: shape {shape_index} has no a:xfrm geometry to patch"
        ));
    };
    let desired = geometry.emu_values().ok_or_else(|| {
        format!("{part}: shape {shape_index} geometry is outside the EMU range")
    })?;
    let ranges = [source.off.0, source.off.1, source.ext.0, source.ext.1];
    let current = [source.emu.0, source.emu.1, source.emu.2, source.emu.3];
    let lifted_min = emu_value(MIN_EXTENT_PX).unwrap_or_default();
    for (index, range) in ranges.iter().enumerate() {
        let value = desired[index];
        if value == current[index] {
            continue;
        }
        // A zero-height line stays a line: the drawing minimum is a UI hit
        // area, never authored geometry to serialize back into the package.
        if index >= 2 && current[index] <= 0 && value == lifted_min {
            continue;
        }
        edits.push(Edit::new(range.0, range.1, value.to_string(), *seq));
        *seq = seq.saturating_add(1);
    }
    Ok(())
}

fn push_paragraph_edit(
    xml: &str,
    shape: &Shape,
    op: &ParagraphOp,
    part: &str,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    match op {
        ParagraphOp::Rewrite { index, run, text } => {
            let paragraph = shape.paragraphs.get(*index).ok_or_else(|| {
                format!("{part}: paragraph {index} is not in the source shape")
            })?;
            if let Some(selected) = run {
                if *selected >= paragraph.runs.len() {
                    return Err(format!(
                        "{part}: paragraph {index} selected run {selected} is out of range; paragraph has {} run(s)",
                        paragraph.runs.len()
                    ));
                }
            }
            if paragraph.text.trim() == text.trim() {
                return Ok(());
            }
            if paragraph.runs.is_empty() {
                return Err(format!("{part}: paragraph {index} has no text run"));
            }
            let edit = resolve_run_edit(&paragraph.text, text, &paragraph.run_lengths, *run)
                .map_err(|error| format!("{part}: paragraph {index} {error}"))?;
            let (start, end) = paragraph.runs.get(edit.run).copied().ok_or_else(|| {
                format!("{part}: paragraph {index} run {} does not exist", edit.run)
            })?;
            let old_content = xml.get(start..end).ok_or_else(|| {
                format!("{part}: paragraph {index} run {} is outside the slide XML", edit.run)
            })?;
            let old_text = unescape_xml(old_content);
            let expected_len = paragraph.run_lengths.get(edit.run).copied().unwrap_or_default();
            let run_start: usize = paragraph.run_lengths.iter().take(edit.run).sum();
            if old_text.len() != expected_len
                || edit.source_start < run_start
                || edit.source_end < edit.source_start
                || edit.source_end > run_start.saturating_add(expected_len)
                || edit.target_start > edit.target_end
                || edit.target_end > text.len()
            {
                return Err(format!(
                    "{part}: paragraph {index} run {} offsets do not match the source XML",
                    edit.run
                ));
            }
            let local_start = edit.source_start - run_start;
            let local_end = edit.source_end - run_start;
            if !old_text.is_char_boundary(local_start)
                || !old_text.is_char_boundary(local_end)
                || !text.is_char_boundary(edit.target_start)
                || !text.is_char_boundary(edit.target_end)
            {
                return Err(format!(
                    "{part}: paragraph {index} run {} edit is not on a character boundary",
                    edit.run
                ));
            }
            let replacement = &text[edit.target_start..edit.target_end];
            let mut updated = String::with_capacity(old_text.len() + replacement.len());
            updated.push_str(&old_text[..local_start]);
            updated.push_str(replacement);
            updated.push_str(&old_text[local_end..]);
            edits.push(Edit::new(start, end, escape_xml(&updated), *seq));
            *seq = seq.saturating_add(1);
        }
        ParagraphOp::RewriteRuns { index, edits: run_edits, combined } => super::range_patch::push_range_edits(xml, shape, *index, run_edits, combined, part, edits, seq)?,
        ParagraphOp::Remove { index } => {
            let paragraph = shape.paragraphs.get(*index).ok_or_else(|| {
                format!("{part}: paragraph {index} is not in the source shape")
            })?;
            edits.push(Edit::new(
                paragraph.start,
                paragraph.end,
                String::new(),
                *seq,
            ));
            *seq = seq.saturating_add(1);
        }
        ParagraphOp::Insert {
            anchor,
            after,
            text,
        } => {
            let paragraph = shape.paragraphs.get(*anchor).ok_or_else(|| {
                format!("{part}: no paragraph {anchor} to anchor the new paragraph on")
            })?;
            let template = xml.get(paragraph.start..paragraph.end).ok_or_else(|| {
                format!("{part}: paragraph {anchor} is outside the slide XML")
            })?;
            let rendered = render_paragraph(template, text).ok_or_else(|| {
                format!("{part}: paragraph {anchor} cannot be cloned for a new paragraph")
            })?;
            let position = if *after {
                paragraph.end
            } else {
                paragraph.start
            };
            edits.push(Edit::insert(position, rendered, *seq));
            *seq = seq.saturating_add(1);
        }
    }
    Ok(())
}
