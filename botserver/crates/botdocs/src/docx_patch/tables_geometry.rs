//! Physical HTML/XML table-cell geometry validation for blank-cell edits.

use super::super::super::table_edit::classes;
use super::super::super::table_xml::{VMerge, XmlCell};

pub(super) fn validate_row_cell_geometry(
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
