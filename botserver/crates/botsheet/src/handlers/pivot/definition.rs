//! Saved pivot definition model (#4216).
//!
//! Turns the resolved request into the typed [`PivotTable`] persisted beside the
//! worksheet. The XLSX writer emits native definition/cache parts from this
//! model, so a reopen keeps the source binding, fields and aggregations.

use super::aggregate::Aggregation;
use super::resolve::PivotPlan;
use super::ValueSpec;
use botsheet_core::types::{
    PivotAggregation, PivotAxis, PivotField, PivotSource, PivotSourceStatus, PivotTable,
};

fn ooxml_aggregation(aggregation: Aggregation) -> PivotAggregation {
    match aggregation {
        Aggregation::Sum => PivotAggregation::Sum,
        Aggregation::Count => PivotAggregation::Count,
        Aggregation::CountNumbers => PivotAggregation::CountNumbers,
        Aggregation::Average => PivotAggregation::Average,
        Aggregation::Min => PivotAggregation::Minimum,
        Aggregation::Max => PivotAggregation::Maximum,
    }
}

fn relative_index(column: u32, plan: &PivotPlan) -> u32 {
    column.saturating_sub(plan.bounds.1)
}

pub(super) fn pivot_aggregation(aggregation: Aggregation) -> PivotAggregation {
    ooxml_aggregation(aggregation)
}

pub(super) fn column_letter(column: u32) -> String {
    botsheet_core::formulas::refs::col_index_to_name(column).unwrap_or_else(|| "A".to_string())
}

pub(super) fn location_ref(
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
) -> String {
    format!(
        "{}{}:{}{}",
        column_letter(start_col),
        start_row + 1,
        column_letter(end_col),
        end_row + 1
    )
}

/// Bounding rectangle (row, col) of the populated cells in a worksheet, when
/// the sheet has any cell at all.
pub(super) fn data_bounds(
    worksheet: &crate::types::Worksheet,
) -> Option<(u32, u32, u32, u32)> {
    let mut max_row = 0u32;
    let mut max_col = 0u32;
    let mut found = false;
    for key in worksheet.data.keys() {
        let Some((row, col)) = key.split_once(',') else {
            continue;
        };
        let (Ok(row), Ok(col)) = (row.parse::<u32>(), col.parse::<u32>()) else {
            continue;
        };
        found = true;
        max_row = max_row.max(row);
        max_col = max_col.max(col);
    }
    found.then_some((0, 0, max_row, max_col))
}

pub(super) fn build_saved_pivot(
    name: &str,
    cache_id: u32,
    worksheet_index: usize,
    worksheet_name: &str,
    location: &str,
    plan: &PivotPlan,
    value_specs: &[ValueSpec],
) -> PivotTable {
    let mut fields = Vec::new();
    for field in &plan.row_cols {
        fields.push(PivotField {
            axis: PivotAxis::Row,
            index: relative_index(field.column, plan),
            name: Some(field.name.clone()),
            aggregation: None,
        });
    }
    for field in &plan.col_cols {
        fields.push(PivotField {
            axis: PivotAxis::Column,
            index: relative_index(field.column, plan),
            name: Some(field.name.clone()),
            aggregation: None,
        });
    }
    for filter in &plan.filters {
        fields.push(PivotField {
            axis: PivotAxis::Page,
            index: relative_index(filter.column, plan),
            name: Some(filter.field.clone()),
            aggregation: None,
        });
    }
    for (index, spec) in value_specs.iter().enumerate() {
        let aggregation = plan
            .aggregations
            .get(index)
            .copied()
            .map(ooxml_aggregation);
        fields.push(PivotField {
            axis: PivotAxis::Data,
            index: relative_index(spec.column, plan),
            name: Some(format!("{} ({})", spec.field, spec.aggregation)),
            aggregation,
        });
    }
    PivotTable {
        name: if name.trim().is_empty() {
            format!("PivotTable{cache_id}")
        } else {
            name.trim().to_string()
        },
        worksheet_index: Some(worksheet_index),
        worksheet_name: Some(worksheet_name.to_string()),
        location: Some(location.to_string()),
        source: PivotSource {
            cache_id: Some(cache_id),
            sheet: Some(plan.worksheet_name.clone()),
            range: Some(plan.source_range.clone()),
            status: PivotSourceStatus::Ok,
            cache_definition: true,
            cache_records: true,
            grouped: false,
        },
        fields,
        parts: Vec::new(),
    }
}
