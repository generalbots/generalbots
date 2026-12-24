//! Table splice planners split from `tables.rs` to keep each file focused.

use std::collections::BTreeSet;

use super::super::runs::Splice;
use super::super::table_cells::{plan_cell_text_edit, CellTextEdit};
use super::super::table_edit::{
    classes, collect_cell_changes, css_map, parse_length_value, TablePropChanges,
};
use super::super::table_scan::{HtmlTable, XmlTable};
use super::super::table_xml::{
    plan_cell_splice, replace_child, table_grid_range, table_props_range, xml_table_cells, XmlCell,
};
use super::super::DocxPatchWarning;
use super::TableEditPlan;
use crate::math_omml_scan::next_tag;

#[path = "tables_geometry.rs"]
mod tables_geometry;

use tables_geometry::validate_row_cell_geometry;

pub(super) fn cell_empty_changes(
    actual: &HtmlTable,
    expected: &HtmlTable,
) -> Result<Vec<(usize, usize)>, ()> {
    if actual.structure.len() != expected.structure.len() {
        return Err(());
    }
    let mut changes = Vec::new();
    for (row_index, (actual_row, expected_row)) in actual
        .structure
        .iter()
        .zip(expected.structure.iter())
        .enumerate()
    {
        if actual_row.section != expected_row.section
            || actual_row.cells.len() != expected_row.cells.len()
        {
            return Err(());
        }
        for (cell_index, (actual_cell, expected_cell)) in actual_row
            .cells
            .iter()
            .zip(expected_row.cells.iter())
            .enumerate()
        {
            if actual_cell.tag != expected_cell.tag || actual_cell.span != expected_cell.span {
                return Err(());
            }
            if actual_cell.empty != expected_cell.empty {
                changes.push((row_index, cell_index));
            }
        }
    }
    Ok(changes)
}

pub(super) fn plan_cell_text_edits(
    xml: &str,
    table: &XmlTable,
    actual: &HtmlTable,
    expected: &HtmlTable,
    empty_changes: &[(usize, usize)],
    table_index: usize,
    plan: &mut TableEditPlan,
) -> Result<(), DocxPatchWarning> {
    if empty_changes.is_empty() {
        return Ok(());
    }
    let structure_change = || DocxPatchWarning::TableStructureChange { table: table_index };
    let xml_rows = xml_table_cells(xml, table);
    if actual.cell_attrs.len() != xml_rows.len()
        || expected.cell_attrs.len() != xml_rows.len()
        || actual.cell_inner.len() != xml_rows.len()
        || expected.cell_inner.len() != xml_rows.len()
    {
        return Err(structure_change());
    }
    let mut validated_rows = BTreeSet::new();
    for &(row_index, cell_index) in empty_changes {
        let actual_row_attrs = actual
            .cell_attrs
            .get(row_index)
            .ok_or_else(|| structure_change())?;
        let expected_row_attrs = expected
            .cell_attrs
            .get(row_index)
            .ok_or_else(|| structure_change())?;
        if actual_row_attrs.len() != expected_row_attrs.len() {
            return Err(structure_change());
        }
        let xml_cells = xml_rows
            .get(row_index)
            .ok_or_else(|| structure_change())?;
        if validated_rows.insert(row_index) {
            validate_row_cell_geometry(xml_cells, actual_row_attrs, expected_row_attrs)
                .map_err(|_| structure_change())?;
        }
        let actual_attrs = actual_row_attrs
            .get(cell_index)
            .ok_or_else(|| structure_change())?;
        let expected_attrs = expected_row_attrs
            .get(cell_index)
            .ok_or_else(|| structure_change())?;
        if classes(actual_attrs).contains("docs-cell-grid-gap")
            || classes(expected_attrs).contains("docs-cell-grid-gap")
        {
            return Err(structure_change());
        }
        let effective_index = actual_row_attrs
            .iter()
            .take(cell_index)
            .filter(|attrs| !classes(attrs).contains("docs-cell-grid-gap"))
            .count();
        let effective: Vec<&XmlCell> = xml_cells
            .iter()
            .filter(|cell| !cell.continuation)
            .collect();
        let xml_cell = effective
            .get(effective_index)
            .ok_or_else(|| structure_change())?;
        let actual_inner = actual
            .cell_inner
            .get(row_index)
            .and_then(|row| row.get(cell_index))
            .ok_or_else(|| structure_change())?;
        let expected_inner = expected
            .cell_inner
            .get(row_index)
            .and_then(|row| row.get(cell_index))
            .ok_or_else(|| structure_change())?;
        let actual_empty = actual
            .structure
            .get(row_index)
            .and_then(|row| row.cells.get(cell_index))
            .map(|cell| cell.empty)
            .ok_or_else(|| structure_change())?;
        let expected_empty = expected
            .structure
            .get(row_index)
            .and_then(|row| row.cells.get(cell_index))
            .map(|cell| cell.empty)
            .ok_or_else(|| structure_change())?;
        let blank_to_text = expected_empty && !actual_empty;
        match plan_cell_text_edit(
            xml,
            xml_cell,
            actual_inner,
            expected_inner,
            blank_to_text,
        )
        .map_err(|_| structure_change())?
        {
            CellTextEdit::BlankToText { paragraph_start } => {
                plan.blank_paragraph_starts.insert(paragraph_start);
            }
            CellTextEdit::TextToBlank {
                paragraph_start,
                splices,
            } => {
                plan.skip_paragraph_starts.insert(paragraph_start);
                plan.cleared_paragraphs += 1;
                plan.splices.extend(splices);
            }
        }
    }
    Ok(())
}

pub(super) fn plan_table_props(
    xml: &str,
    table: &XmlTable,
    changes: &TablePropChanges,
) -> Result<Option<Splice>, ()> {
    if changes.borders.is_none() && changes.width.is_none() && changes.layout.is_none() {
        return Ok(None);
    }
    let Some((start, end)) = table_props_range(xml, table) else {
        let mut pr = String::from("<w:tblPr></w:tblPr>");
        if let Some(borders) = &changes.borders {
            pr = replace_child(&pr, "tblBorders", Some(borders.clone()));
        }
        if let Some((width, kind)) = changes.width {
            pr = replace_child(
                &pr,
                "tblW",
                Some(format!("<w:tblW w:w=\"{width}\" w:type=\"{kind}\"/>")),
            );
        }
        if let Some(layout) = &changes.layout {
            pr = replace_child(
                &pr,
                "tblLayout",
                Some(format!("<w:tblLayout w:type=\"{layout}\"/>")),
            );
        }
        return Ok(Some(Splice {
            start: table.open_end,
            end: table.open_end,
            replacement: pr,
        }));
    };
    let original = &xml[start..end];
    let mut updated = original.to_string();
    if let Some(borders) = &changes.borders {
        updated = replace_child(&updated, "tblBorders", Some(borders.clone()));
    }
    if let Some((width, kind)) = changes.width {
        updated = replace_child(
            &updated,
            "tblW",
            Some(format!("<w:tblW w:w=\"{width}\" w:type=\"{kind}\"/>")),
        );
    }
    if let Some(layout) = &changes.layout {
        updated = replace_child(
            &updated,
            "tblLayout",
            Some(format!("<w:tblLayout w:type=\"{layout}\"/>")),
        );
    }
    if updated == original {
        Ok(None)
    } else {
        Ok(Some(Splice {
            start,
            end,
            replacement: updated,
        }))
    }
}

pub(super) fn plan_grid_changes(
    xml: &str,
    table: &XmlTable,
    actual: &HtmlTable,
    expected: &HtmlTable,
) -> Result<Option<Splice>, ()> {
    if actual.col_styles == expected.col_styles && actual.col_attrs == expected.col_attrs {
        return Ok(None);
    }
    let actual_cols = &actual.col_attrs;
    let expected_cols = &expected.col_attrs;
    if actual_cols.len() != expected_cols.len() {
        return Err(());
    }
    let mut changed_widths: Vec<(usize, u32)> = Vec::new();
    for (index, (a, e)) in actual_cols.iter().zip(expected_cols.iter()).enumerate() {
        let actual_css = css_map(a);
        let expected_css = css_map(e);
        let actual_width = actual_css.get("width").map(String::as_str).unwrap_or("auto");
        let expected_width = expected_css.get("width").map(String::as_str).unwrap_or("auto");
        if actual_width == expected_width {
            continue;
        }
        if actual_css.len() != expected_css.len()
            || !actual_css
                .keys()
                .all(|key| key == "width" || expected_css.contains_key(key))
        {
            return Err(());
        }
        let (twips, kind) = parse_length_value(actual_width)?;
        if kind != "dxa" || twips == 0 {
            return Err(());
        }
        changed_widths.push((index, twips));
    }
    if changed_widths.is_empty() {
        return Ok(None);
    }
    let Some((grid_start, grid_end)) = table_grid_range(xml, table) else {
        return Err(());
    };
    let grid = xml[grid_start..grid_end].to_string();
    let mut col_index = 0usize;
    let mut result = String::new();
    let mut pos = 0usize;
    let mut last = 0usize;
    let mut found = 0usize;
    while let Some(tag) = next_tag(&grid, pos) {
        pos = tag.end;
        if tag.local == "gridCol" && !tag.closing {
            if let Some((_, twips)) = changed_widths.iter().find(|(index, _)| *index == col_index) {
                result.push_str(&grid[last..tag.start]);
                result.push_str(&format!("<w:gridCol w:w=\"{twips}\"/>"));
                last = tag.end;
                found += 1;
            }
            col_index += 1;
        }
    }
    if found != changed_widths.len() {
        return Err(());
    }
    if last == 0 {
        return Ok(None);
    }
    result.push_str(&grid[last..]);
    if result == grid {
        return Ok(None);
    }
    Ok(Some(Splice {
        start: grid_start,
        end: grid_end,
        replacement: result,
    }))
}

pub(super) fn plan_cell_changes(
    xml: &str,
    table: &XmlTable,
    actual: &HtmlTable,
    expected: &HtmlTable,
    table_index: usize,
    splices: &mut Vec<Splice>,
) -> Result<(), DocxPatchWarning> {
    if actual.cell_styles == expected.cell_styles && actual.cell_attrs == expected.cell_attrs {
        return Ok(());
    }
    let xml_rows = xml_table_cells(xml, table);
    if actual.cell_attrs.len() != xml_rows.len() {
        return Err(DocxPatchWarning::TableStyleChange { table: table_index });
    }
    for (row_index, xml_cells) in xml_rows.iter().enumerate() {
        let actual_cells = &actual.cell_attrs[row_index];
        let expected_cells = &expected.cell_attrs[row_index];
        if actual_cells.len() != expected_cells.len() {
            return Err(DocxPatchWarning::TableStyleChange { table: table_index });
        }
        let effective: Vec<XmlCell> = xml_cells
            .iter()
            .filter(|cell| !cell.continuation)
            .cloned()
            .collect();
        let mut effective_index = 0usize;
        for (actual_attrs, expected_attrs) in actual_cells.iter().zip(expected_cells.iter()) {
            let actual_classes = classes(actual_attrs);
            if actual_classes.contains("docs-cell-grid-gap") {
                continue;
            }
            let Some(xml_cell) = effective.get(effective_index) else {
                return Err(DocxPatchWarning::TableStructureChange { table: table_index });
            };
            effective_index += 1;
            if actual_attrs == expected_attrs {
                continue;
            }
            let changes = collect_cell_changes(actual_attrs, expected_attrs)
                .map_err(|_| DocxPatchWarning::TableStyleChange { table: table_index })?;
            if changes.is_empty() {
                continue;
            }
            if let Some(splice) = plan_cell_splice(xml, xml_cell, &changes) {
                splices.push(splice);
            }
        }
    }
    Ok(())
}
