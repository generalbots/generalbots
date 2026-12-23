//! Structural surgery on one slide part: a shape the model added or removed,
//! and a table whose grid changed (#3268).
//!
//! Both edits were typed refusals before: the editor model carries paragraphs
//! and a rectangle, not shape XML, and it carries a cell grid, not `a:tblGrid`.
//! The package already holds every element the answer needs, so a structural
//! edit clones the nearest source slot and writes the model's text and geometry
//! into the copy:
//!
//! * a new shape clones the neighbouring `p:sp` (its `p:nvSpPr`, `p:spPr`,
//!   `p:txBody`, fill, borders, effects) and gets a fresh `p:cNvPr/@id`;
//! * a removed shape drops its `p:sp` block;
//! * a table row/column is rebuilt by cloning one `<a:tr>` and one `<a:tc>` per
//!   slot and re-emitting `<a:tblGrid>` with the model's column count.
//!
//! Cells and shapes the model did not change are copied byte for byte, and the
//! frame's `a:ext` follows the new grid so the table does not overflow.

use super::edits::{apply_edits, emu_value, single_line, Edit};
use super::format_patch::plan_shape_format;
use super::paragraphs::render_paragraph;
use super::plan::{
    GeometryPx, ShapeInsert, SlideStructure, TableCellPlan, TableColumnPlan, TableGridPatch,
    TableGridPlan, TableRowPlan,
};
use super::scan::{attribute_text, escape_xml, find_open, paragraphs};
use super::table::TableFrame;
use super::timing::scan_timing;
use super::xml::Document;

/// Every structural splice of one slide part.
pub(crate) fn slide_structure_edits(
    xml: &str,
    structure: &SlideStructure,
) -> Result<Vec<Edit>, String> {
    let mut edits = Vec::new();
    let mut seq = 0usize;
    let shapes = super::scan::scan_shapes(xml);
    let tables = super::table::scan_tables(xml);
    let timing = scan_timing(xml);

    for removed in &structure.shapes.removed {
        let shape = shapes.get(*removed).ok_or_else(|| {
            format!(
                "{}: shape {removed} is not in the source package",
                structure.part
            )
        })?;
        let dependency = shape
            .id
            .map(|id| timing.dependency_summary(id))
            .filter(|summary| summary.referenced);
        if let Some(summary) = dependency {
            let kind = summary.object_type.unwrap_or("shape");
            let content: String = summary.content_signature.unwrap_or("").chars().take(64).collect();
            return Err(format!(
                "{}: shape {removed} ({kind}, stack {:?}, groups {:?}, build {:?}, transitions {}, triggers {}, timing links {}) with content {content:?} is referenced by slide timing or connector dependencies and cannot be removed",
                structure.part,
                summary.stacking_order,
                summary.parent_groups,
                summary.build_order,
                summary.transition_count,
                summary.trigger_count,
                summary.timing_node_link_count
            ));
        }
        edits.push(Edit::new(shape.start, shape.end, String::new(), seq));
        seq = seq.saturating_add(1);
    }
    let first_id = next_shape_id(xml, &timing)?;
    for (index, insert) in structure.shapes.inserted.iter().enumerate() {
        let offset = u32::try_from(index)
            .map_err(|_| format!("{}: too many inserted shapes", structure.part))?;
        let id = first_id.checked_add(offset).ok_or_else(|| {
            format!("{}: no free nonvisual shape id remains", structure.part)
        })?;
        let (rendered, position) = if insert.anchor == usize::MAX {
            let template = fresh_text_template();
            let rendered = render_shape(&template, insert, id)?;
            let position = sp_tree_insert_position(xml)?;
            (rendered, position)
        } else {
            let anchor = shapes.get(insert.anchor).ok_or_else(|| {
                format!(
                    "{}: no shape {} to clone for a new shape",
                    structure.part, insert.anchor
                )
            })?;
            let template = xml.get(anchor.start..anchor.end).ok_or_else(|| {
                format!(
                    "{}: shape {} is outside the slide XML",
                    structure.part, insert.anchor
                )
            })?;
            let rendered = render_shape(template, insert, id)?;
            let position = if insert.after {
                anchor.end
            } else {
                anchor.start
            };
            (rendered, position)
        };
        edits.push(Edit::insert(position, rendered, seq));
        seq = seq.saturating_add(1);
    }

    for patch in &structure.tables {
        let frame = tables.get(patch.table).ok_or_else(|| {
            format!(
                "{}: table {} is not in the source package",
                structure.part, patch.table
            )
        })?;
        table_grid_edits(xml, frame, patch, &mut edits, &mut seq)?;
    }
    Ok(edits)
}

/// The first free nonvisual shape id of the part: above every shape/group id
/// and every timing/build/connector/trigger reference, so a cloned shape can
/// neither repeat an id nor inherit an effect (#4260). Ids are scoped per slide.
fn next_shape_id(xml: &str, timing: &super::timing::TimingInfo) -> Result<u32, String> {
    let mut highest = timing.highest_shape_id().unwrap_or(1).max(1);
    highest = highest.max(next_shape_id_legacy(xml));
    highest
        .checked_add(1)
        .ok_or_else(|| "no free nonvisual shape id remains on the slide".to_string())
}

fn next_shape_id_legacy(xml: &str) -> u32 {
    let mut highest = 1u32;
    let mut cursor = 0;
    while let Some(at) = find_open(xml, cursor, "<p:cNvPr") {
        let Some(tag_end) = xml[at..].find('>') else {
            break;
        };
        let tag = &xml[at..=at + tag_end];
        if let Some(id) = attribute_text(tag, "id").and_then(|id| id.trim().parse::<u32>().ok()) {
            highest = highest.max(id);
        }
        cursor = at + tag_end + 1;
    }
    highest
}

fn fresh_text_template() -> String {
    "<p:sp><p:nvSpPr><p:cNvPr id=\"1\" name=\"Shape\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
     <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm>\
     <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>\
     <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t></a:t></a:r></a:p></p:txBody></p:sp>"
        .to_string()
}

fn sp_tree_insert_position(xml: &str) -> Result<usize, String> {
    if let Ok(document) = Document::parse(xml) {
        for element in &document.elements {
            if element.local == "spTree" {
                if let Some(close) = element.close_start {
                    return Ok(close);
                }
                return Ok(element.end);
            }
        }
    }
    xml.rfind("</p:spTree>")
        .ok_or_else(|| "the slide has no p:spTree to insert a shape into".to_string())
}

/// A clone of `template` carrying the model's paragraphs and rectangle.
fn render_shape(template: &str, insert: &ShapeInsert, id: u32) -> Result<String, String> {
    let mut clone = render_text_body(template, &insert.paragraphs)?;
    if let Some(geometry) = insert.geometry {
        clone = write_geometry(&clone, geometry)?;
    }
    if let Some(desired) = &insert.format {
        // The clone starts with the anchor's formatting: the canvas value is
        // written over it so the new shape looks like the editor shows it.
        if let Some(format) = super::scan::scan_shapes(&clone).first().map(|s| s.format.clone()) {
            let edits: Vec<Edit> = plan_shape_format(&clone, &format, desired)
                .into_iter()
                .map(|edit| Edit::new(edit.start, edit.end, edit.replacement, 0))
                .collect();
            if !edits.is_empty() {
                clone = apply_edits(&clone, edits)?;
            }
        }
    }
    Ok(assign_id(&clone, id))
}

/// Replaces the paragraphs of a `p:sp` clone, keeping `a:bodyPr`, `a:lstStyle`
/// and every property of the paragraph the clone borrows.
fn render_text_body(template: &str, lines: &[String]) -> Result<String, String> {
    let texts: Vec<&str> = if lines.is_empty() {
        vec![""]
    } else {
        lines.iter().map(|line| line.as_str()).collect()
    };
    let Some(open) = find_open(template, 0, "<p:txBody") else {
        // A shape without a text body (a plain rectangle) gains one; a
        // `p:txBody` is the last child of `p:sp` by schema.
        let close = template
            .rfind("</p:sp>")
            .ok_or_else(|| "a shape clone does not close with </p:sp>".to_string())?;
        let body: String = texts
            .iter()
            .map(|text| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape_xml(text)))
            .collect();
        return Ok(format!(
            "{}<p:txBody><a:bodyPr/>{body}</p:txBody>{}",
            template.get(..close).unwrap_or(template),
            template.get(close..).unwrap_or("")
        ));
    };
    let Some(tag_end) = template[open..].find('>') else {
        return Err("a shape clone has an unterminated p:txBody".to_string());
    };
    let head_end = open + tag_end + 1;
    let close = template
        .rfind("</p:txBody>")
        .ok_or_else(|| "a shape clone has no closing p:txBody".to_string())?;
    if close < head_end {
        return Err("a shape clone has an empty p:txBody".to_string());
    }
    let head = template.get(..head_end).unwrap_or(template);
    let inner = template.get(head_end..close).unwrap_or("");
    // Everything before the first paragraph (`a:bodyPr`, `a:lstStyle`) is kept.
    let prefix = match find_open(inner, 0, "<a:p") {
        Some(at) => inner.get(..at).unwrap_or(""),
        None => inner,
    };
    let paragraph_template = inner
        .get(prefix.len()..)
        .and_then(|rest| find_open(rest, 0, "<a:p").map(|at| &rest[at..]));
    let rendered: String = texts
        .iter()
        .map(|text| match paragraph_template.and_then(|block| paragraph_block(block)) {
            Some(block) => render_paragraph(block, text),
            None => None,
        })
        .collect::<Option<Vec<String>>>()
        .map(|parts| parts.concat())
        .unwrap_or_else(|| {
            texts
                .iter()
                .map(|text| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape_xml(text)))
                .collect()
        });
    Ok(format!(
        "{head}{prefix}{rendered}</p:txBody>{}",
        template.get(close + "</p:txBody>".len()..).unwrap_or("")
    ))
}

/// One complete `<a:p …>…</a:p>` block at the start of `xml`.
fn paragraph_block(xml: &str) -> Option<&str> {
    let close = xml.find("</a:p>")? + "</a:p>".len();
    xml.get(..close)
}

/// Writes the model rectangle into the clone's `a:off`/`a:ext`.
fn write_geometry(clone: &str, geometry: GeometryPx) -> Result<String, String> {
    let shapes = super::scan::scan_shapes(clone);
    let shape = shapes
        .first()
        .ok_or_else(|| "a shape clone is not a p:sp".to_string())?;
    let source = shape
        .geometry
        .as_ref()
        .ok_or_else(|| "the cloned shape has no a:xfrm to write a rectangle into".to_string())?;
    let values = [geometry.x, geometry.y, geometry.width, geometry.height];
    let mut desired = [0i64; 4];
    for (index, value) in values.iter().enumerate() {
        desired[index] = emu_value(*value)
            .ok_or_else(|| "a shape clone geometry is outside the EMU range".to_string())?;
    }
    let ranges = [source.off.0, source.off.1, source.ext.0, source.ext.1];
    let current = [source.emu.0, source.emu.1, source.emu.2, source.emu.3];
    let lifted_min = emu_value(super::plan::MIN_EXTENT_PX).unwrap_or_default();
    let mut edits = Vec::new();
    for (index, range) in ranges.iter().enumerate() {
        let value = desired[index];
        if value == current[index] {
            continue;
        }
        if index >= 2 && current[index] <= 0 && value == lifted_min {
            continue;
        }
        edits.push(Edit::new(range.0, range.1, value.to_string(), index));
    }
    if edits.is_empty() {
        return Ok(clone.to_string());
    }
    apply_edits(clone, edits)
}

/// Gives the clone the next free shape id so the slide holds no duplicates.
fn assign_id(clone: &str, id: u32) -> String {
    if let Ok(document) = Document::parse(clone) {
        for element in &document.elements {
            if element.local != "cNvPr" {
                continue;
            }
            if let Some(attr) = element
                .attrs
                .iter()
                .find(|attr| attr.prefix.is_empty() && attr.local == "id")
            {
                if attr.value_start <= attr.value_end && attr.value_end <= clone.len() {
                    return format!(
                        "{}{}{}",
                        &clone[..attr.value_start],
                        id,
                        &clone[attr.value_end..]
                    );
                }
            }
        }
    }
    let Some(at) = find_open(clone, 0, "<p:cNvPr") else {
        return clone.to_string();
    };
    let Some((from, to)) = attribute_value_range_quoted(clone, at, "id") else {
        return clone.to_string();
    };
    format!("{}{}{}", &clone[..from], id, &clone[to..])
}

fn attribute_value_range_quoted(
    xml: &str,
    tag_start: usize,
    name: &str,
) -> Option<(usize, usize)> {
    let tag_end = xml[tag_start..].find('>')? + tag_start;
    let tag = &xml[tag_start..tag_end];
    let start = tag.find(name)?;
    let rest = &tag[start + name.len()..];
    let equal = rest.find('=')?;
    let after_equal = rest[equal + 1..].trim_start();
    let quote = after_equal.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let offset = rest[equal + 1..].len() - after_equal.len();
    let value_start = tag_start + start + name.len() + equal + 1 + offset + quote.len_utf8();
    let value_end = xml[value_start..tag_end].find(quote)? + value_start;
    Some((value_start, value_end))
}

/// Rebuilds `<a:tblGrid>` and the row list of one frame from cloned slots.
fn table_grid_edits(
    xml: &str,
    frame: &TableFrame,
    patch: &TableGridPatch,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    let Some((grid_start, grid_end)) = frame.grid_range else {
        return Err("the table has no a:tblGrid to rebuild".to_string());
    };
    let grid_slice = xml
        .get(grid_start..grid_end)
        .ok_or_else(|| "the table grid is outside the slide XML".to_string())?;
    let grid_open_end = grid_slice
        .find('>')
        .map(|at| grid_start + at + 1)
        .ok_or_else(|| "the table grid has an unterminated a:tblGrid".to_string())?;
    let grid_open = xml.get(grid_start..grid_open_end).unwrap_or("");

    let mut columns = String::new();
    let mut resolved: Option<usize> = None;
    for column in &patch.grid.columns {
        let index = column_source(column, resolved, frame)
            .ok_or_else(|| "the table has no a:gridCol to clone".to_string())?;
        let source = frame
            .grid
            .get(index)
            .ok_or_else(|| format!("the table has no grid column {index} to clone"))?;
        columns.push_str(xml.get(source.start..source.end).unwrap_or(""));
        resolved = Some(index);
    }

    let mut rows = String::new();
    for row in &patch.grid.rows {
        rows.push_str(&render_row(xml, frame, row)?);
    }

    let end = frame
        .rows_range
        .map(|(_, to)| to)
        .unwrap_or(grid_end)
        .max(grid_end);
    let replacement = format!("{grid_open}{columns}</a:tblGrid>{rows}");
    edits.push(Edit::new(grid_start, end, replacement, *seq));
    *seq = seq.saturating_add(1);

    if let Some(((cx_start, cx_end), (cy_start, cy_end))) = frame.frame_ext {
        let widths: Option<Vec<i64>> = frame.grid.iter().map(|column| column.width).collect();
        if let Some(widths) = widths {
            let mut total = 0i64;
            let mut resolved: Option<usize> = None;
            for column in &patch.grid.columns {
                let index = column_source(column, resolved, frame).unwrap_or(0);
                total = total.saturating_add(widths.get(index).copied().unwrap_or(0));
                resolved = Some(index);
            }
            let current = xml
                .get(cx_start..cx_end)
                .and_then(|value| value.trim().parse::<i64>().ok());
            if current != Some(total) {
                edits.push(Edit::new(cx_start, cx_end, total.to_string(), *seq));
                *seq = seq.saturating_add(1);
            }
        }
        if let Some(total) = row_total(&patch.grid, &frame.row_heights) {
            let current = xml
                .get(cy_start..cy_end)
                .and_then(|value| value.trim().parse::<i64>().ok());
            if current != Some(total) {
                edits.push(Edit::new(cy_start, cy_end, total.to_string(), *seq));
                *seq = seq.saturating_add(1);
            }
        }
    }
    Ok(())
}

/// The source column a planned column clones: its own, else the previous
/// resolved one (a new column copies its neighbour), else the first.
fn column_source(
    column: &TableColumnPlan,
    resolved: Option<usize>,
    frame: &TableFrame,
) -> Option<usize> {
    column
        .source
        .or(resolved)
        .or_else(|| (!frame.grid.is_empty()).then_some(0))
}

/// The height the rebuilt rows sum to, when every source row carries `@h`.
fn row_total(grid: &TableGridPlan, heights: &[Option<i64>]) -> Option<i64> {
    let mut total = 0i64;
    for row in &grid.rows {
        total = total.saturating_add(heights.get(row.template_row).copied().flatten()?);
    }
    Some(total)
}

/// One `<a:tr>` from its template row, with the planned cells.
fn render_row(xml: &str, frame: &TableFrame, row: &TableRowPlan) -> Result<String, String> {
    let (start, end) = frame
        .row_ranges
        .get(row.template_row)
        .copied()
        .ok_or_else(|| format!("the table has no row {} to clone", row.template_row))?;
    let slice = xml
        .get(start..end)
        .ok_or_else(|| "a table row is outside the slide XML".to_string())?;
    let close_at = slice
        .rfind("</a:tr>")
        .ok_or_else(|| "a table row does not close with </a:tr>".to_string())?;
    // `<a:tr …>` and an optional `<a:trPr>` are kept verbatim; the cells are
    // the model's grid.
    let prefix = match find_open(slice, 0, "<a:tc") {
        Some(at) => slice.get(..at).unwrap_or(slice),
        None => slice.get(..close_at).unwrap_or(slice),
    };
    let mut cells = String::new();
    for cell in &row.cells {
        cells.push_str(&render_cell(xml, frame, cell)?);
    }
    Ok(format!("{prefix}{cells}</a:tr>"))
}

/// One `<a:tc>` from its template cell, carrying the model text.
fn render_cell(xml: &str, frame: &TableFrame, cell: &TableCellPlan) -> Result<String, String> {
    let source = frame
        .rows
        .get(cell.template_row)
        .and_then(|row| row.get(cell.template_column))
        .ok_or_else(|| {
            format!(
                "the table has no cell {}:{} to clone",
                cell.template_row, cell.template_column
            )
        })?;
    let slice = xml
        .get(source.start..source.end)
        .ok_or_else(|| "a table cell is outside the slide XML".to_string())?;
    if source.text.trim() == cell.text.trim() {
        return Ok(slice.to_string());
    }
    let text = single_line(&cell.text);
    let visible: Vec<_> = paragraphs(slice)
        .into_iter()
        .filter(|paragraph| !paragraph.text.trim().is_empty())
        .collect();
    let first = visible
        .first()
        .ok_or_else(|| "a cloned cell has no paragraph to write into".to_string())?;
    if first.runs.is_empty() {
        return Err("a cloned cell has no text run to write into".to_string());
    }
    let mut edits = Vec::new();
    for (index, (from, to)) in first.runs.iter().enumerate() {
        edits.push(Edit::new(
            *from,
            *to,
            if index == 0 {
                escape_xml(&text)
            } else {
                String::new()
            },
            index,
        ));
    }
    apply_edits(slice, edits)
}
