//! #2041/#3268 — preserve the original PPTX when the model was edited.
//!
//! Import used to throw the uploaded package away and export re-authored a
//! minimal deck, so opening a real `.pptx` and saving it lost theme, notes,
//! master layouts, charts and every effect the model does not represent.
//!
//! The import handler stores the original package next to the deck JSON. On
//! export this module aligns the source package with the model **shape by
//! shape** and decides per shape:
//!
//! * identical text and rectangle → the package is returned byte for byte;
//! * one paragraph retyped → only that `<a:p>` is rewritten;
//! * a paragraph added/removed → the alignment (LCS on the paragraph text,
//!   #3268) rewrites, inserts or deletes only the paragraphs that changed;
//! * a text box moved/resized → only `a:off`/`a:ext` of that shape change;
//! * a table cell retyped → only that cell's run changes.
//!
//! Everything else is refused with a typed [`PptxPatchWarning`]: a new slide, a
//! new shape, a new table row, a grouped shape being moved. A refused patch
//! never writes a package — it reports the warning and leaves the source
//! untouched, so the caller can never claim a lossy rebuild as a save.

use crate::ooxml::paragraphs::plan_shape;
use crate::ooxml::plan::{CellEdit, ShapePatch, SlidePatch, TablePatch};
use crate::ooxml::scan::Shape;
use crate::ooxml::{update_pptx_parts, GeometryPx};
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::model::{ModelShape, ModelSlide};
use super::source::{SourceSlide, SourceTexts};

const PX_TO_EMU: f64 = 12_700.0; // 914400 / 72

#[derive(Debug, PartialEq, Eq)]
pub enum PreservedPptx {
    /// Nothing changed: the original package is returned byte for byte.
    Unchanged(Vec<u8>, PptxPatchReport),
    /// Edits were written into the original package's slide parts.
    Patched(Vec<u8>, PptxPatchReport),
    /// The edits cannot be written safely. The original package is untouched
    /// and the report names every edit that was refused.
    Refused(PptxPatchReport),
}

/// Decides whether the model can be written back into the original package.
pub fn preserve_pptx(
    original: &[u8],
    source: &SourceTexts,
    model: &[ModelSlide],
) -> Result<PreservedPptx, String> {
    let mut report = PptxPatchReport::new();

    if source.slides.len() != model.len() {
        report.warn(PptxPatchWarning::SlideCountChanged {
            source: source.slides.len(),
            model: model.len(),
        });
        return Ok(refused_from(report));
    }

    let source_flats: Vec<String> = source
        .slides
        .iter()
        .map(|slide| flatten(&slide.texts))
        .collect();
    for index in 0..source.slides.len() {
        if slide_was_moved(&source_flats, model, index) {
            report.warn(PptxPatchWarning::SlideOrderChanged { slide: index });
            return Ok(refused_from(report));
        }
    }

    let mut patches: Vec<SlidePatch> = Vec::new();
    for (index, source_slide) in source.slides.iter().enumerate() {
        let Some(patch) = plan_slide(index, source_slide, &model[index], &mut report) else {
            return Ok(refused_from(report));
        };
        if !patch.is_empty() {
            patches.push(patch);
        }
    }

    if patches.is_empty() {
        return Ok(PreservedPptx::Unchanged(original.to_vec(), report));
    }

    let patched = update_pptx_parts(original, &patches)?;
    if patched.slides_patched == 0 {
        // The plan addressed nothing the scanner could find again: never
        // report a patch that did not happen.
        return Err("the patch plan wrote nothing into the source package".to_string());
    }
    report.slides_patched = patched.slides_patched;
    Ok(PreservedPptx::Patched(patched.bytes, report))
}

/// A refused patch writes nothing, so its counts are zero: only the warnings
/// describe what happened.
fn refused_from(report: PptxPatchReport) -> PreservedPptx {
    PreservedPptx::Refused(PptxPatchReport {
        slides_patched: 0,
        preserved: 0,
        re_emitted: 0,
        warnings: report.warnings,
    })
}

/// True when this model slide took the place of another source slide: a
/// reorder, which a positional patch would turn into a rewrite of every
/// paragraph. A slide whose new text merely *matches* another unchanged slide
/// is a normal edit, not a move.
fn slide_was_moved(source_flats: &[String], model: &[ModelSlide], index: usize) -> bool {
    let flat = model[index].flat_text();
    if source_flats[index] == flat {
        return false;
    }
    source_flats
        .iter()
        .enumerate()
        .any(|(other, source_flat)| {
            other != index
                && *source_flat == flat
                && model[other].flat_text() != source_flats[other]
        })
}

fn flatten(paragraphs: &[String]) -> String {
    paragraphs
        .iter()
        .map(|paragraph| paragraph.trim())
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Plans one slide. `None` means the slide was refused and the warning is
/// already in the report.
fn plan_slide(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<SlidePatch> {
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
        if plan.insert_unanchored {
            report.warn(PptxPatchWarning::ParagraphInsertUnanchored {
                part: source.part.clone(),
            });
            return None;
        }
        report.preserved = report.preserved.saturating_add(plan.preserved);
        report.re_emitted = report.re_emitted.saturating_add(plan.re_emitted);

        let geometry = moved_geometry(index, shape_index, source_shape, model_shape, report)?;
        if !plan.ops.is_empty() || geometry.is_some() {
            shape_patches.push(ShapePatch {
                shape: shape_index,
                paragraphs: plan.ops,
                geometry,
            });
        }
    }

    let table_patches = plan_tables(index, source, model, report)?;
    Some(SlidePatch {
        part: source.part.clone(),
        shapes: shape_patches,
        tables: table_patches,
    })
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
        for (row_index, (source_row, model_row)) in frame.rows.iter().zip(table.rows.iter()).enumerate()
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
