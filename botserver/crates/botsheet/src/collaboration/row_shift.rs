//! Worksheet row-shift mutation for cells and workbook metadata (#3705).

use super::row_formula::{map_row, shift_range, shift_refs};
use super::super::super::anchors::StructuralOp;
use crate::types::{CellData, Spreadsheet, Worksheet};
use botsheet_core::formulas::MAX_ROW_INDEX;
use std::collections::HashMap;

pub(super) fn parse_grid_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}


pub(super) fn shift_worksheet(ws: &mut Worksheet, target: &str, op: StructuralOp, at: u32, count: u32) {
    let old = std::mem::take(&mut ws.data);
    let mut data = HashMap::with_capacity(old.len());
    for (key, mut cell) in old {
        let Some((row, col)) = parse_grid_key(&key) else { continue };
        let Some(new_row) = map_row(row, op, at, count) else { continue };
        rewrite_cell_formula(&mut cell, target, target, op, at, count);
        data.insert(format!("{new_row},{col}"), cell);
    }
    ws.data = data;
    if let Some(heights) = ws.row_heights.take() {
        ws.row_heights = Some(shift_row_map(heights, op, at, count));
    }
    if let Some(filters) = ws.filters.take() {
        ws.filters = Some(shift_row_map(filters, op, at, count));
    }
    if let Some(rows) = ws.hidden_rows.take() {
        ws.hidden_rows = Some(rows.into_iter().filter_map(|r| map_row(r, op, at, count)).collect());
    }
    if let Some(merges) = ws.merged_cells.take() {
        let mut next = Vec::new();
        for mut m in merges {
            if let Some((s, e)) = shift_range((m.start_row, m.end_row), op, at, count) {
                if e >= s {
                    m.start_row = s;
                    m.end_row = e;
                    next.push(m);
                }
            }
        }
        ws.merged_cells = Some(next);
    }
    if let Some(validations) = ws.validations.take() {
        let mut next = HashMap::new();
        for (key, mut rule) in validations {
            let Some((row, col)) = parse_grid_key(&key) else { continue };
            let Some(new_row) = map_row(row, op, at, count) else { continue };
            for field in [&mut rule.list_source, &mut rule.list_expression].into_iter().flatten() {
                *field = shift_refs(field.as_str(), target, target, op, at, count, false);
            }
            next.insert(format!("{new_row},{col}"), rule);
        }
        ws.validations = Some(next);
    }
    if let Some(rules) = ws.conditional_formats.take() {
        let mut next = Vec::new();
        for mut rule in rules {
            if let Some((s, e)) = shift_range((rule.start_row, rule.end_row), op, at, count) {
                rule.start_row = s;
                rule.end_row = e;
                next.push(rule);
            }
        }
        ws.conditional_formats = Some(next);
    }
    if let Some(mut charts) = ws.charts.take() {
        for chart in &mut charts {
            chart.data_range = shift_refs(&chart.data_range, target, target, op, at, count, false);
            chart.label_range = shift_refs(&chart.label_range, target, target, op, at, count, false);
            if let Some(row) = map_row(chart.position.row, op, at, count) {
                chart.position.row = row;
            } else {
                chart.position.row = at.min(MAX_ROW_INDEX);
            }
            if let Some(def) = chart.definition.as_mut() {
                if let Some(pos) = def.position.as_mut() {
                    if let Some(row) = map_row(pos.row, op, at, count) {
                        pos.row = row;
                    }
                }
                if let Some(anchor) = def.anchor.as_mut() {
                    if let Some(row) = map_row(anchor.from_row, op, at, count) {
                        anchor.from_row = row;
                    }
                    if let Some(to) = anchor.to_row.as_mut() {
                        if let Some(row) = map_row(*to, op, at, count) {
                            *to = row;
                        }
                    }
                }
                for series in &mut def.series {
                    for field in [&mut series.name_ref, &mut series.categories_ref, &mut series.values_ref]
                        .into_iter()
                        .flatten()
                    {
                        *field = shift_refs(field.as_str(), target, target, op, at, count, false);
                    }
                }
            }
        }
        ws.charts = Some(charts);
    }
    if let Some(comments) = ws.comments.take() {
        ws.comments = Some(shift_keyed(comments, op, at, count));
    }
    if let Some(hyperlinks) = ws.hyperlinks.take() {
        ws.hyperlinks = Some(shift_keyed(hyperlinks, op, at, count));
    }
    if let Some(rich) = ws.rich_text.take() {
        ws.rich_text = Some(shift_keyed(rich, op, at, count));
    }
    if let Some(arrays) = ws.array_formulas.take() {
        let mut next = Vec::new();
        for mut af in arrays {
            if let Some((s, e)) = shift_range((af.start_row, af.end_row), op, at, count) {
                af.start_row = s;
                af.end_row = e;
                af.formula = shift_refs(&af.formula, target, target, op, at, count, true);
                next.push(af);
            }
        }
        ws.array_formulas = Some(next);
    }
    if let Some(tables) = ws.tables.take() {
        let mut next = Vec::new();
        for mut table in tables {
            if let Some((s, e)) = shift_range((table.start_row, table.end_row), op, at, count) {
                table.start_row = s;
                table.end_row = e;
                next.push(table);
            }
        }
        ws.tables = Some(next);
    }
    if let Some(auto) = ws.autofilter.as_mut() {
        *auto = shift_refs(auto, target, target, op, at, count, false);
    }
    if let Some(areas) = ws.print_areas.take() {
        ws.print_areas = Some(
            areas
                .into_iter()
                .filter_map(|range| {
                    let shifted = shift_refs(&range, target, target, op, at, count, false);
                    (!shifted.contains("#REF!")).then_some(shifted)
                })
                .collect(),
        );
    }
    if let Some(frozen) = ws.frozen_rows.as_mut() {
        *frozen = match op {
            StructuralOp::Insert => {
                if at < *frozen { frozen.saturating_add(count) } else { *frozen }
            }
            StructuralOp::Delete => {
                let end = at.saturating_add(count);
                if at >= *frozen {
                    *frozen
                } else {
                    frozen.saturating_sub((end.min(*frozen)) - at)
                }
            }
        };
    }
}

fn shift_row_map<T>(
    map: HashMap<u32, T>,
    op: StructuralOp,
    at: u32,
    count: u32,
) -> HashMap<u32, T> {
    map.into_iter()
        .filter_map(|(row, value)| map_row(row, op, at, count).map(|r| (r, value)))
        .collect()
}

fn shift_keyed<T>(
    map: HashMap<String, T>,
    op: StructuralOp,
    at: u32,
    count: u32,
) -> HashMap<String, T> {
    let mut next = HashMap::with_capacity(map.len());
    for (key, value) in map {
        let Some((row, col)) = parse_grid_key(&key) else { continue };
        if let Some(new_row) = map_row(row, op, at, count) {
            next.insert(format!("{new_row},{col}"), value);
        }
    }
    next
}

pub(super) fn shift_named_ranges(
    sheet: &mut Spreadsheet,
    worksheet_index: usize,
    target: &str,
    op: StructuralOp,
    at: u32,
    count: u32,
) {
    let Some(ranges) = sheet.named_ranges.as_mut() else { return };
    ranges.retain_mut(|range| {
        let applies = range.worksheet_index == Some(worksheet_index)
            || (range.worksheet_index.is_none() && range.scope.eq_ignore_ascii_case(target));
        if !applies {
            return true;
        }
        if let Some((s, e)) = shift_range((range.start_row, range.end_row), op, at, count) {
            range.start_row = s;
            range.end_row = e;
            true
        } else {
            false
        }
    });
}

pub(super) fn rewrite_worksheet_formulas(
    ws: &mut Worksheet,
    target: &str,
    op: StructuralOp,
    at: u32,
    count: u32,
) {
    let current = ws.name.clone();
    for cell in ws.data.values_mut() {
        rewrite_cell_formula(cell, target, &current, op, at, count);
    }
    if let Some(validations) = ws.validations.as_mut() {
        for rule in validations.values_mut() {
            for field in [&mut rule.list_source, &mut rule.list_expression].into_iter().flatten() {
                *field = shift_refs(field.as_str(), target, &current, op, at, count, false);
            }
        }
    }
    if let Some(charts) = ws.charts.as_mut() {
        for chart in charts {
            chart.data_range = shift_refs(&chart.data_range, target, &current, op, at, count, false);
            chart.label_range = shift_refs(&chart.label_range, target, &current, op, at, count, false);
        }
    }
}

fn rewrite_cell_formula(
    cell: &mut CellData,
    target: &str,
    current: &str,
    op: StructuralOp,
    at: u32,
    count: u32,
) {
    if let Some(formula) = cell.formula.as_mut() {
        *formula = shift_refs(formula, target, current, op, at, count, true);
    } else if let Some(value) = cell.value.as_mut() {
        if value.starts_with('=') {
            *value = shift_refs(value, target, current, op, at, count, true);
        }
    }
}
