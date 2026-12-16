//! Pivot matrix computation, grouping and presentation options (#4213).

use super::aggregate::{AggregatedPivot, ObservedValue, PivotAggregator};
use super::filter::matches;
use super::helpers::{cell_to_observation, cell_to_string};
use super::resolve::{FieldRef, PivotOptions, PivotPlan};
use crate::types::Worksheet;

fn grouped_date(text: &str, mode: &str) -> String {
    if mode.is_empty() || mode == "none" {
        return text.to_string();
    }
    let trimmed = text.trim();
    if trimmed.len() < 7 {
        return trimmed.to_string();
    }
    let bytes = trimmed.as_bytes();
    let separator = bytes[4] as char;
    if (separator != '-' && separator != '/')
        || !bytes[0..4].iter().all(|byte| byte.is_ascii_digit())
    {
        return trimmed.to_string();
    }
    let year = &trimmed[0..4];
    let rest = &trimmed[5..];
    let date_parts: Vec<&str> = rest
        .split(|ch: char| ch == '-' || ch == '/' || ch == ' ' || ch == 'T')
        .filter(|part| !part.is_empty())
        .collect();
    let month_part = date_parts.first().copied().unwrap_or("");
    let Ok(month) = month_part.parse::<u32>() else {
        return trimmed.to_string();
    };
    if !(1..=12).contains(&month) {
        return trimmed.to_string();
    }
    match mode {
        "year" => year.to_string(),
        "quarter" => format!("{year} Q{}", (month - 1) / 3 + 1),
        "month" => format!("{year}-{month:02}"),
        "day" => {
            let day_part = date_parts
                .get(1)
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(1);
            format!("{year}-{month:02}-{day_part:02}")
        }
        _ => trimmed.to_string(),
    }
}

fn field_key(worksheet: &Worksheet, row: u32, fields: &[FieldRef]) -> Option<String> {
    if fields.is_empty() {
        return None;
    }
    let parts: Vec<String> = fields
        .iter()
        .map(|field| {
            let value = cell_to_string(worksheet.data.get(&format!("{row},{}", field.column)));
            grouped_date(&value, &field.date_group)
        })
        .collect();
    Some(parts.join("\u{0000}"))
}

pub(super) fn compute_plan(plan: &PivotPlan, worksheet: &Worksheet) -> AggregatedPivot {
    let (r1, _c1, r2, _c2) = plan.bounds;
    let mut aggregator = PivotAggregator::new(plan.value_specs.len());
    for row in (r1 + 1)..=r2 {
        if !plan
            .filters
            .iter()
            .all(|filter| matches(worksheet, row, filter))
        {
            continue;
        }
        let row_key = field_key(worksheet, row, &plan.row_cols);
        let col_key = field_key(worksheet, row, &plan.col_cols);
        let observed: Vec<ObservedValue> = plan
            .value_specs
            .iter()
            .map(|spec| {
                cell_to_observation(worksheet.data.get(&format!("{row},{}", spec.column)))
            })
            .collect();
        aggregator.observe(row_key, col_key, &observed);
    }
    let mut aggregated = aggregator.finish(&plan.aggregations);
    apply_options(&mut aggregated, &plan.options);
    aggregated
}

fn measure_value(values: Option<&Vec<Option<f64>>>) -> Option<f64> {
    values.and_then(|values| values.first().copied()).flatten()
}

fn apply_options(aggregated: &mut AggregatedPivot, options: &PivotOptions) {
    match options.sort.as_str() {
        "key-desc" => {
            aggregated.row_keys.reverse();
            aggregated.col_keys.reverse();
        }
        "value-asc" | "value-desc" => {
            let descending = options.sort == "value-desc";
            let row_values: std::collections::HashMap<String, Option<f64>> = aggregated
                .row_keys
                .iter()
                .map(|key| (key.clone(), measure_value(aggregated.row_totals.get(key))))
                .collect();
            aggregated.row_keys.sort_by(|left, right| {
                let left_value = row_values.get(left).copied().flatten();
                let right_value = row_values.get(right).copied().flatten();
                compare_values(left_value, right_value, left, right, descending)
            });
            let col_values: std::collections::HashMap<String, Option<f64>> = aggregated
                .col_keys
                .iter()
                .map(|key| (key.clone(), measure_value(aggregated.col_totals.get(key))))
                .collect();
            aggregated.col_keys.sort_by(|left, right| {
                let left_value = col_values.get(left).copied().flatten();
                let right_value = col_values.get(right).copied().flatten();
                compare_values(left_value, right_value, left, right, descending)
            });
        }
        _ => {}
    }
    if options.top_n > 0 && aggregated.row_keys.len() > options.top_n {
        aggregated.row_keys.truncate(options.top_n);
        let kept: std::collections::HashSet<String> =
            aggregated.row_keys.iter().cloned().collect();
        aggregated
            .cells
            .retain(|key, _| kept.contains(&key.0));
        aggregated
            .row_totals
            .retain(|row_key, _| kept.contains(row_key));
    }
}

fn compare_values(
    left_value: Option<f64>,
    right_value: Option<f64>,
    left_key: &str,
    right_key: &str,
    descending: bool,
) -> std::cmp::Ordering {
    let left_number = left_value.unwrap_or(f64::NEG_INFINITY);
    let right_number = right_value.unwrap_or(f64::NEG_INFINITY);
    let ordering = left_number
        .partial_cmp(&right_number)
        .unwrap_or(std::cmp::Ordering::Equal);
    let ordering = if descending { ordering.reverse() } else { ordering };
    if ordering == std::cmp::Ordering::Equal {
        left_key.cmp(right_key)
    } else {
        ordering
    }
}
