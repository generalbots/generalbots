//! #4210/#4207 — table edits that the paragraph patcher cannot express.
//!
//! Text edits still patch only the changed `<w:p>` runs. Table formatting and
//! style edits are applied as targeted `<w:tblPr>`/`<w:tcPr>` splices against
//! the stored package, so inherited style defaults are never frozen into the
//! document: only the property the editor actually changed is written. Edits
//! the patcher cannot express (row/cell structure, unsupported formatting)
//! still produce typed refusals and leave the package untouched.

use std::collections::BTreeSet;

use super::runs::Splice;
use super::table_cells::{plan_cell_text_edit, CellTextEdit};
use super::table_edit::{
    classes, collect_cell_changes, collect_table_changes, css_map, parse_length_value,
    TablePropChanges,
};
use super::table_scan::{parse_html_tables, parse_xml_tables, HtmlTable, XmlTable};
use super::table_xml::{
    plan_cell_splice, replace_child, table_grid_range, table_props_range, xml_table_cells,
    XmlCell,
};
use super::DocxPatchWarning;
use crate::math_omml_scan::next_tag;
use crate::storage_core::html_to_paragraphs;

#[derive(Default)]
pub(crate) struct TableEditPlan {
    pub(super) splices: Vec<Splice>,
    /// Blank cell paragraphs that become text and must be included in the
    /// paragraph alignment (normally empty paragraphs are skipped).
    pub(super) blank_paragraph_starts: BTreeSet<usize>,
    /// Populated cell paragraphs cleared to blank; the table splices already
    /// rewrote them, so the paragraph patcher must skip them.
    pub(super) skip_paragraph_starts: BTreeSet<usize>,
    pub(super) cleared_paragraphs: usize,
}

/// Legacy (no re-imported baseline) table checks: hand-built table markup can
/// only edit paragraph text.
fn check_legacy(xml: &str, html_tables: &[HtmlTable]) -> Result<TableEditPlan, DocxPatchWarning> {
    let xml_tables = parse_xml_tables(xml);
    if html_tables.is_empty() && xml_tables.is_empty() {
        return Ok(TableEditPlan::default());
    }
    if html_tables.len() != xml_tables.len() {
        return Err(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(xml_tables.len()),
        });
    }
    for (table, (html_table, xml_table)) in html_tables.iter().zip(xml_tables.iter()).enumerate() {
        if html_table.legacy_style_edit {
            return Err(DocxPatchWarning::TableStyleChange { table });
        }
        if html_table.legacy_structure_edit || html_table.empty_rows != xml_table.rows {
            return Err(DocxPatchWarning::TableStructureChange { table });
        }
    }
    Ok(TableEditPlan::default())
}

/// Plan the table splices for `html` against the package's own re-imported
/// baseline HTML. Returns a typed warning when an edit is unsupported.
pub(crate) fn plan_table_edits(
    xml: &str,
    html: &str,
    baseline_html: Option<&str>,
) -> Result<TableEditPlan, DocxPatchWarning> {
    let html_tables = parse_html_tables(html);
    let Some(baseline_html) = baseline_html else {
        return check_legacy(xml, &html_tables);
    };
    let baseline_tables = parse_html_tables(baseline_html);
    if html_tables.is_empty() && !baseline_tables.is_empty() {
        if html_to_paragraphs(html).len() == html_to_paragraphs(baseline_html).len() {
            return Ok(TableEditPlan::default());
        }
        return Err(DocxPatchWarning::TableStructureChange { table: 0 });
    }
    if html_tables.len() != baseline_tables.len() {
        return Err(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(baseline_tables.len()),
        });
    }
    let xml_tables = parse_xml_tables(xml);
    if xml_tables.len() != html_tables.len() {
        return Err(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(xml_tables.len()),
        });
    }
    let mut plan = TableEditPlan::default();
    for (table_index, ((actual, expected), xml_table)) in html_tables
        .iter()
        .zip(baseline_tables.iter())
        .zip(xml_tables.iter())
        .enumerate()
    {
        let empty_changes = cell_empty_changes(actual, expected)
            .map_err(|_| DocxPatchWarning::TableStructureChange { table: table_index })?;
        if actual.row_styles != expected.row_styles {
            return Err(DocxPatchWarning::TableStyleChange { table: table_index });
        }
        let mut table_props = TablePropChanges::default();
        collect_table_changes(actual, expected, &mut table_props)
            .map_err(|_| DocxPatchWarning::TableStyleChange { table: table_index })?;
        if let Some(splice) = plan_table_props(xml, xml_table, &table_props)
            .map_err(|_| DocxPatchWarning::TableStyleChange { table: table_index })?
        {
            plan.splices.push(splice);
        }
        if let Some(splice) = plan_grid_changes(xml, xml_table, actual, expected)
            .map_err(|_| DocxPatchWarning::TableStyleChange { table: table_index })?
        {
            plan.splices.push(splice);
        }
        plan_cell_changes(
            xml,
            xml_table,
            actual,
            expected,
            table_index,
            &mut plan.splices,
        )?;
        plan_cell_text_edits(
            xml,
            xml_table,
            actual,
            expected,
            &empty_changes,
            table_index,
            &mut plan,
        )?;
    }
    Ok(plan)
}

fn cell_empty_changes(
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

fn plan_cell_text_edits(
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

fn validate_row_cell_geometry(
    xml_cells: &[XmlCell],
    actual_row: &[Vec<(String, String)>],
    expected_row: &[Vec<(String, String)>],
) -> Result<(), ()> {
    let effective_xml: Vec<&XmlCell> = xml_cells
        .iter()
        .filter(|cell| !cell.continuation)
        .collect();
    let actual_cells = physical_html_cells(actual_row);
    let expected_cells = physical_html_cells(expected_row);
    if actual_cells.len() != effective_xml.len() || expected_cells.len() != effective_xml.len() {
        return Err(());
    }
    for ((cell, actual_attrs), expected_attrs) in effective_xml
        .iter()
        .zip(actual_cells.into_iter())
        .zip(expected_cells.into_iter())
    {
        if !html_cell_matches_xml(cell, actual_attrs)
            || !html_cell_matches_xml(cell, expected_attrs)
        {
            return Err(());
        }
    }
    Ok(())
}

fn physical_html_cells(row: &[Vec<(String, String)>]) -> Vec<&[(String, String)]> {
    let mut out = Vec::new();
    for attrs in row {
        if classes(attrs.as_slice()).contains("docs-cell-grid-gap") {
            continue;
        }
        out.push(attrs.as_slice());
    }
    out
}

fn html_attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|entry| entry.0.as_str() == name)
        .map(|entry| entry.1.trim())
}

fn html_cell_matches_xml(cell: &XmlCell, attrs: &[(String, String)]) -> bool {
    let expected_span = cell.grid_span.max(1);
    let declared_grid = match html_attr(attrs, "data-grid-span") {
        Some(value) => match value.parse::<u32>() {
            Ok(span) if span > 0 => Some(span),
            _ => return false,
        },
        None => None,
    };
    let declared_colspan = match html_attr(attrs, "colspan") {
        Some(value) => match value.parse::<u32>() {
            Ok(span) if span > 0 => Some(span),
            _ => return false,
        },
        None => None,
    };
    if let Some(span) = declared_grid {
        if span != expected_span {
            return false;
        }
    }
    if let Some(span) = declared_colspan {
        if span != expected_span {
            return false;
        }
    }
    if declared_grid.is_none() && declared_colspan.is_none() && expected_span != 1 {
        return false;
    }
    let rowspan = match html_attr(attrs, "rowspan") {
        Some(value) => match value.parse::<u32>() {
            Ok(span) if span > 0 => span,
            _ => return false,
        },
        None => 1,
    };
    let data_rowspan = match html_attr(attrs, "data-rowspan") {
        Some(value) => match value.parse::<u32>() {
            Ok(span) if span > 0 => span,
            _ => return false,
        },
        None => 1,
    };
    let vmerge_continue = match html_attr(attrs, "data-vmerge-continue") {
        Some(value) => match value.parse::<u32>() {
            Ok(count) => count,
            Err(_) => return false,
        },
        None => 0,
    };
    let data_vmerge = html_attr(attrs, "data-vmerge").map(str::to_ascii_lowercase);
    let claims_vertical = rowspan > 1
        || data_rowspan > 1
        || vmerge_continue > 0
        || data_vmerge.as_deref() == Some("restart")
        || data_vmerge.as_deref() == Some("continue");
    match cell.v_merge {
        VMerge::Restart => claims_vertical && data_vmerge.as_deref() == Some("restart"),
        VMerge::None => !claims_vertical,
        VMerge::Continue => false,
    }
}

fn plan_table_props(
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

fn plan_grid_changes(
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

fn plan_cell_changes(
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
                return Err(DocxPatchWarning::TableStyleChange { table: table_index });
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

