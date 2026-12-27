//! #4842 — deterministic planner for linked chart cache + embedded workbook edits.
//!
//! Types and A1 range parsing live in [`super::chart_binding_types`] so the
//! same dependency-free sources compile for native and `wasm32-unknown-unknown`.
//! Nothing here claims a save: the server recomputes from the package and
//! publishes only after both chart XML and workbook bytes reparse.

use std::collections::{BTreeMap, BTreeSet};

use super::chart_binding_types::{nearly_equal, refuse, resolve_sheet};
pub use super::chart_binding_types::{
    canonical_cell_reference, parse_chart_binding_formula, ChartBindingChart,
    ChartBindingOutcome, ChartBindingPlan, ChartBindingRefusal, ChartBindingRefusalKind,
    ChartBindingSeries, ChartBindingWorkbook, ChartCacheEdit, ChartCellEdit, ChartVerifiedNoop,
    MAX_BINDING_CELLS, MAX_COLUMN_INDEX, MAX_ROW_INDEX,
};

struct Assignment {
    desired: f64,
    chart_id: String,
}

/// Plans chart cache and embedded worksheet edits as one deterministic list.
pub fn plan_chart_binding_updates(
    charts: &[ChartBindingChart],
    workbooks: &BTreeMap<String, ChartBindingWorkbook>,
) -> ChartBindingOutcome {
    let mut cache_edits: Vec<ChartCacheEdit> = Vec::new();
    let mut cell_edits: BTreeMap<(String, String, String), ChartCellEdit> = BTreeMap::new();
    let mut verified_noops: Vec<ChartVerifiedNoop> = Vec::new();
    let mut assignments: BTreeMap<(String, String, String), Assignment> = BTreeMap::new();

    for chart in charts {
        let mut changed_series: Vec<(&ChartBindingSeries, Vec<usize>)> = Vec::new();
        for series in &chart.series {
            if series.point_ids.len() != series.cached_values.len()
                || series.cached_values.len() != series.desired_values.len()
            {
                return refuse(
                    &chart.chart_id,
                    Some(series.series_index),
                    None,
                    ChartBindingRefusalKind::InvalidSeries,
                    "series point ids, cached values and desired values have different lengths",
                );
            }
            let mut changed = Vec::new();
            let mut seen_ids = BTreeSet::new();
            for (index, (cached, desired)) in series
                .cached_values
                .iter()
                .zip(series.desired_values.iter())
                .enumerate()
            {
                let Some(point_id) = series.point_ids.get(index).copied() else {
                    return refuse(
                        &chart.chart_id,
                        Some(series.series_index),
                        None,
                        ChartBindingRefusalKind::InvalidSeries,
                        "series point id is missing",
                    );
                };
                if !seen_ids.insert(point_id) && !nearly_equal(*cached, *desired) {
                    return refuse(
                        &chart.chart_id,
                        Some(series.series_index),
                        Some(point_id),
                        ChartBindingRefusalKind::InvalidSeries,
                        "duplicate point id makes the chart cache destination ambiguous",
                    );
                }
                if !nearly_equal(*cached, *desired) {
                    if !cached.is_finite() || !desired.is_finite() {
                        return refuse(
                            &chart.chart_id,
                            Some(series.series_index),
                            Some(point_id),
                            ChartBindingRefusalKind::InvalidSeries,
                            "changed point value is not finite",
                        );
                    }
                    changed.push(index);
                }
            }
            if !changed.is_empty() {
                changed_series.push((series, changed));
            }
        }
        if changed_series.is_empty() {
            continue;
        }

        let workbook_binding = match chart.workbook_part.as_deref() {
            Some(part) => match workbooks.get(part) {
                Some(workbook) => Some((part, workbook)),
                None => {
                    return refuse(
                        &chart.chart_id,
                        None,
                        None,
                        ChartBindingRefusalKind::MissingWorkbook,
                        format!("embedded workbook part {part} is missing"),
                    )
                }
            },
            None => None,
        };

        for (series, changed_indices) in changed_series {
            let mapped = if let Some((part, workbook)) = workbook_binding {
                let formula = series
                    .formula
                    .as_deref()
                    .map(str::trim)
                    .filter(|formula| !formula.is_empty());
                let Some(formula) = formula else {
                    return refuse(
                        &chart.chart_id,
                        Some(series.series_index),
                        None,
                        ChartBindingRefusalKind::UnsupportedBinding,
                        "linked series has no value formula",
                    );
                };
                let (sheet_name, cells) = match parse_chart_binding_formula(formula) {
                    Ok(parsed) => parsed,
                    Err(detail) => {
                        return refuse(
                            &chart.chart_id,
                            Some(series.series_index),
                            None,
                            ChartBindingRefusalKind::UnsupportedBinding,
                            format!("unsupported binding formula '{formula}': {detail}"),
                        )
                    }
                };
                if cells.len() != series.cached_values.len() {
                    return refuse(
                        &chart.chart_id,
                        Some(series.series_index),
                        None,
                        ChartBindingRefusalKind::MissingDestination,
                        format!(
                            "formula '{formula}' addresses {} cells for {} points",
                            cells.len(),
                            series.cached_values.len()
                        ),
                    );
                }
                let (sheet, sheet_cells) = match resolve_sheet(workbook, sheet_name.as_deref()) {
                    Ok(resolved) => resolved,
                    Err(detail) => {
                        return refuse(
                            &chart.chart_id,
                            Some(series.series_index),
                            None,
                            ChartBindingRefusalKind::MissingDestination,
                            detail,
                        )
                    }
                };
                Some((part, sheet.to_string(), sheet_cells, cells))
            } else {
                None
            };

            for index in changed_indices {
                let (Some(&point_id), Some(&cached), Some(&desired)) = (
                    series.point_ids.get(index),
                    series.cached_values.get(index),
                    series.desired_values.get(index),
                ) else {
                    return refuse(
                        &chart.chart_id,
                        Some(series.series_index),
                        None,
                        ChartBindingRefusalKind::InvalidSeries,
                        "series point index is out of range",
                    );
                };
                cache_edits.push(ChartCacheEdit {
                    chart_id: chart.chart_id.clone(),
                    series_index: series.series_index,
                    point_id,
                    cached_value: cached,
                    desired_value: desired,
                });
                let Some((part, sheet, sheet_cells, cells)) = &mapped else {
                    continue;
                };
                let Some(cell) = cells.get(index) else {
                    return refuse(
                        &chart.chart_id,
                        Some(series.series_index),
                        Some(point_id),
                        ChartBindingRefusalKind::MissingDestination,
                        format!("series point {point_id} has no destination cell"),
                    );
                };
                let current = match sheet_cells.get(cell) {
                    None => {
                        return refuse(
                            &chart.chart_id,
                            Some(series.series_index),
                            Some(point_id),
                            ChartBindingRefusalKind::MissingDestination,
                            format!("cell {sheet}!{cell} is missing from the embedded workbook"),
                        )
                    }
                    Some(None) => {
                        return refuse(
                            &chart.chart_id,
                            Some(series.series_index),
                            Some(point_id),
                            ChartBindingRefusalKind::UnverifiableCell,
                            format!("cell {sheet}!{cell} has no numeric value"),
                        )
                    }
                    Some(Some(value)) if value.is_finite() => *value,
                    Some(Some(_)) => {
                        return refuse(
                            &chart.chart_id,
                            Some(series.series_index),
                            Some(point_id),
                            ChartBindingRefusalKind::UnverifiableCell,
                            format!("cell {sheet}!{cell} has a non-finite value"),
                        )
                    }
                };
                let key = (part.to_string(), sheet.clone(), cell.clone());
                if let Some(existing) = assignments.get(&key) {
                    if !nearly_equal(existing.desired, desired) {
                        return refuse(
                            &chart.chart_id,
                            Some(series.series_index),
                            Some(point_id),
                            ChartBindingRefusalKind::Conflict,
                            format!(
                                "shared cell {sheet}!{cell} is assigned {desired} by {} but {} by {}",
                                chart.chart_id, existing.desired, existing.chart_id
                            ),
                        );
                    }
                } else {
                    assignments.insert(
                        key.clone(),
                        Assignment {
                            desired,
                            chart_id: chart.chart_id.clone(),
                        },
                    );
                }
                if nearly_equal(current, desired) {
                    verified_noops.push(ChartVerifiedNoop {
                        chart_id: chart.chart_id.clone(),
                        series_index: series.series_index,
                        point_id,
                        workbook_part: part.to_string(),
                        sheet: sheet.clone(),
                        cell: cell.clone(),
                        value: desired,
                    });
                } else if nearly_equal(current, cached) {
                    cell_edits.entry(key).or_insert(ChartCellEdit {
                        workbook_part: part.to_string(),
                        sheet: sheet.clone(),
                        cell: cell.clone(),
                        expected_value: current,
                        desired_value: desired,
                    });
                } else {
                    return refuse(
                        &chart.chart_id,
                        Some(series.series_index),
                        Some(point_id),
                        ChartBindingRefusalKind::ValueMismatch,
                        format!(
                            "cell {sheet}!{cell} currently holds {current}; expected cached {cached} or requested {desired}"
                        ),
                    );
                }
            }
        }
    }

    if cache_edits.is_empty() && cell_edits.is_empty() {
        return ChartBindingOutcome::Unchanged;
    }
    cache_edits.sort_by(|left, right| {
        (
            left.chart_id.as_str(),
            left.series_index,
            left.point_id,
        )
            .cmp(&(
                right.chart_id.as_str(),
                right.series_index,
                right.point_id,
            ))
    });
    verified_noops.sort_by(|left, right| {
        (
            left.chart_id.as_str(),
            left.series_index,
            left.point_id,
            left.workbook_part.as_str(),
            left.sheet.as_str(),
            left.cell.as_str(),
        )
            .cmp(&(
                right.chart_id.as_str(),
                right.series_index,
                right.point_id,
                right.workbook_part.as_str(),
                right.sheet.as_str(),
                right.cell.as_str(),
            ))
    });
    ChartBindingOutcome::Staged(ChartBindingPlan {
        cache_edits,
        cell_edits: cell_edits.into_values().collect(),
        verified_noops,
    })
}

#[cfg(test)]
#[path = "chart_binding_tests.rs"]
mod tests;
