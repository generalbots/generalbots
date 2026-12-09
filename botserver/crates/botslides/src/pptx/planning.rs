//! Per-slide patch planning (#3268).
//!
//! `plan_slide` compares one source slide with the model and returns the parts
//! that need rewriting — the slide itself (text, rectangles, table cells) and,
//! when the speaker notes changed, its notes page. Every edit it cannot
//! express is a typed [`PptxPatchWarning`] in the report and a `None` result,
//! so a caller never has to guess why a save was refused.

use crate::ooxml::format::diff;
use crate::ooxml::notes::plan_notes;
use crate::ooxml::paragraphs::plan_shape;
use crate::ooxml::plan::{CellEdit, ShapePatch, SlidePatch, TablePatch};
use crate::ooxml::scan::Shape;
use crate::ooxml::GeometryPx;
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::model::{ModelShape, ModelSlide};
use super::source::SourceSlide;

const PX_TO_EMU: f64 = 12_700.0; // 914400 / 72

/// Everything one matched slide needs, or `None` when the edit was refused (the
/// warning is already in the report).
pub fn plan_slide(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<Vec<SlidePatch>> {
    // Content the patch path does not model. More of it in the model than in
    // the package means the editor added something the package cannot hold.
    if model.pictures > source.pictures {
        report.warn(PptxPatchWarning::ElementAdded {
            slide: index,
            kind: "picture".to_string(),
        });
        return None;
    }
    if model.charts > source.charts {
        report.warn(PptxPatchWarning::ElementAdded {
            slide: index,
            kind: "chart".to_string(),
        });
        return None;
    }
    if let Some(kind) = model.other.first() {
        report.warn(PptxPatchWarning::ElementAdded {
            slide: index,
            kind: kind.clone(),
        });
        return None;
    }
    if model.tables.len() > source.tables.len() {
        report.warn(PptxPatchWarning::ElementAdded {
            slide: index,
            kind: "table".to_string(),
        });
        return None;
    }
    if source.shapes.len() != model.shapes.len() {
        report.warn(PptxPatchWarning::ShapeCountChanged {
            slide: index,
            source: source.shapes.len(),
            model: model.shapes.len(),
        });
        return None;
    }

    let mut patches = Vec::new();
    let mut shape_patches = Vec::new();
    for (shape_index, (source_shape, model_shape)) in
        source.shapes.iter().zip(model.shapes.iter()).enumerate()
    {
        let plan = plan_shape(source_shape, &model_shape.paragraphs);
        if let Some(paragraph) = plan.unanchored {
            report.warn(PptxPatchWarning::ParagraphUnanchored {
                part: source.part.clone(),
                paragraph,
            });
            return None;
        }
        if let Some(paragraph) = plan.run_formatting_unsupported {
            report.warn(PptxPatchWarning::RunFormattingUnsupported {
                part: source.part.clone(),
                paragraph,
            });
            return None;
        }
        if plan.insert_unanchored {
            report.warn(PptxPatchWarning::ParagraphInsertUnanchored {
                part: source.part.clone(),
            });
            return None;
        }
        report.preserved = report.preserved.saturating_add(plan.preserved);
        report.re_emitted = report.re_emitted.saturating_add(plan.re_emitted);

        let geometry = moved_geometry(index, shape_index, source_shape, model_shape, report)?;
        // #3268 — a formatting-only edit (bold, size, colour, font, alignment)
        // is not a rewrite: the run text stays and only the `a:rPr`/`a:pPr`
        // elements the user changed are patched. A value the shape holds
        // differently across its runs is refused instead of flattened.
        let format_diff = diff(&source_shape.format, &model_shape.format);
        if let Some(attribute) = format_diff.problem {
            report.warn(PptxPatchWarning::FormattingUnsupported {
                part: source.part.clone(),
                attribute: attribute.to_string(),
            });
            return None;
        }
        if !plan.ops.is_empty() || geometry.is_some() || format_diff.changed {
            shape_patches.push(ShapePatch {
                shape: shape_index,
                paragraphs: plan.ops,
                geometry,
                format: format_diff.changed.then(|| model_shape.format.clone()),
            });
        }
    }

    let table_patches = plan_tables(index, source, model, report)?;
    let slide_patch = SlidePatch {
        part: source.part.clone(),
        shapes: shape_patches,
        tables: table_patches,
    };
    if !slide_patch.is_empty() {
        patches.push(slide_patch);
    }
    if let Some(notes_patch) = plan_notes_edit(index, source, model, report)? {
        patches.push(notes_patch);
    }
    Some(patches)
}

/// The notes page patch, when the model's speaker notes changed (#3268).
///
/// `Ok(None)`-style tri-state: `None` from the outer `Option` is a refusal,
/// `Some(None)` means the notes are unchanged.
fn plan_notes_edit(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<Option<SlidePatch>> {
    let model_notes: Vec<String> = model.notes.iter().map(|line| line.trim().to_string()).collect();
    match &source.notes {
        Some(notes) => {
            if notes.paragraphs == model_notes {
                // Nothing to write: count the notes as preserved paragraphs.
                report.preserved = report.preserved.saturating_add(notes.paragraphs.len());
                return Some(None);
            }
            let plan = plan_notes(&notes.body, &model_notes);
            if plan.structure_mismatch {
                report.warn(PptxPatchWarning::NotesStructureChanged { slide: index });
                return None;
            }
            if let Some(paragraph) = plan.unanchored {
                report.warn(PptxPatchWarning::NotesUnanchored {
                    part: notes.part.clone(),
                    paragraph,
                });
                return None;
            }
            if plan.insert_unanchored {
                report.warn(PptxPatchWarning::NotesInsertUnanchored {
                    part: notes.part.clone(),
                });
                return None;
            }
            report.preserved = report.preserved.saturating_add(plan.preserved);
            report.re_emitted = report.re_emitted.saturating_add(plan.re_emitted);
            if plan.shapes.is_empty() {
                return Some(None);
            }
            Some(Some(SlidePatch {
                part: notes.part.clone(),
                shapes: plan.shapes,
                tables: Vec::new(),
            }))
        }
        None if model_notes.is_empty() => Some(None),
        None => {
            // The model holds speaker text and the slide has no notes page: the
            // page itself is created by `preserve` (a part, its relationships
            // and its content type), so nothing is patched here.
            Some(None)
        }
    }
}

/// The rectangle to write, when the model moved or resized the shape. A shape
/// inside a `p:grpSp` is refused: its offsets are group coordinates.
fn moved_geometry(
    index: usize,
    shape_index: usize,
    source_shape: &Shape,
    model_shape: &ModelShape,
    report: &mut PptxPatchReport,
) -> Option<Option<GeometryPx>> {
    let Some(source_rect) = model_rect(source_shape) else {
        // No readable rectangle in the package: leave it alone.
        return Some(None);
    };
    if !model_shape.rect.differs_from(&source_rect) {
        return Some(None);
    }
    if source_shape.grouped {
        report.warn(PptxPatchWarning::GroupedShapeGeometry {
            slide: index,
            shape: shape_index,
        });
        return None;
    }
    Some(Some(model_shape.rect))
}

/// The rectangle as import reports it, including its minimum-size clamps, so
/// an untouched deck is never seen as a resized one.
fn model_rect(shape: &Shape) -> Option<GeometryPx> {
    let geometry = shape.geometry.as_ref()?;
    let (x, y, cx, cy) = geometry.emu;
    let px = |value: i64| value as f64 / PX_TO_EMU;
    let (width, height) = if shape.text_shape {
        (px(cx).max(100.0), px(cy).max(40.0))
    } else {
        (px(cx).max(20.0), px(cy).max(20.0))
    };
    Some(GeometryPx {
        x: px(x),
        y: px(y),
        width,
        height,
    })
}

fn plan_tables(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<Vec<TablePatch>> {
    let mut patches = Vec::new();
    for (table_index, (frame, table)) in source.tables.iter().zip(model.tables.iter()).enumerate() {
        if frame.rows.len() != table.rows.len()
            || frame.column_count() != table.rows.iter().map(Vec::len).max().unwrap_or(0)
        {
            report.warn(PptxPatchWarning::TableStructureChanged {
                slide: index,
                table: table_index,
            });
            return None;
        }
        let mut cells = Vec::new();
        for (row_index, (source_row, model_row)) in
            frame.rows.iter().zip(table.rows.iter()).enumerate()
        {
            for (column_index, (cell, text)) in source_row.iter().zip(model_row.iter()).enumerate() {
                if cell.text.trim() == text.trim() {
                    report.preserve_paragraph();
                    continue;
                }
                if !cell.has_run {
                    report.warn(PptxPatchWarning::TableCellUnanchored {
                        slide: index,
                        table: table_index,
                        row: row_index,
                        column: column_index,
                    });
                    return None;
                }
                report.reemit_paragraph();
                cells.push(CellEdit {
                    row: row_index,
                    column: column_index,
                    text: text.clone(),
                });
            }
        }
        if !cells.is_empty() {
            patches.push(TablePatch {
                table: table_index,
                cells,
            });
        }
    }
    Some(patches)
}
