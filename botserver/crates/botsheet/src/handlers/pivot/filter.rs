//! Pivot filters (#4215).
//!
//! Filters are applied before a row reaches any accumulator, so every displayed
//! value — body cell, row total, column total and grand total — agrees with the
//! same filtered observation set.

use super::helpers::{cell_to_number, cell_to_string};
use crate::types::Worksheet;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawFilter {
    pub(super) field_id: Option<String>,
    pub(super) field: Option<String>,
    pub(super) operator: String,
    pub(super) values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PivotFilter {
    pub(super) column: u32,
    pub(super) field: String,
    pub(super) operator: String,
    pub(super) values: Vec<String>,
}

/// Reads a filter payload (one object or an array of objects) into raw filter
/// descriptors. Unknown shapes are ignored rather than failing the request.
pub(super) fn parse_raw_filters(value: Option<&Value>) -> Vec<RawFilter> {
    let Some(value) = value else {
        return Vec::new();
    };
    match value {
        Value::Array(items) => items.iter().flat_map(parse_filter_value).collect(),
        Value::Object(_) => parse_filter_value(value),
        Value::String(_) => Vec::new(),
        _ => Vec::new(),
    }
}

fn parse_filter_value(value: &Value) -> Vec<RawFilter> {
    match value {
        Value::Array(items) => items.iter().flat_map(parse_filter_value).collect(),
        Value::Object(map) => {
            let field_id = map
                .get("field_id")
                .or_else(|| map.get("fieldId"))
                .or_else(|| map.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            let field = map
                .get("field")
                .or_else(|| map.get("name"))
                .or_else(|| map.get("label"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            if field_id.is_none() && field.is_none() {
                return Vec::new();
            }
            let operator = map
                .get("operator")
                .or_else(|| map.get("op"))
                .and_then(Value::as_str)
                .unwrap_or("include")
                .trim()
                .to_ascii_lowercase();
            let values = map
                .get("values")
                .or_else(|| map.get("value"))
                .map(parse_filter_values)
                .unwrap_or_default();
            vec![RawFilter {
                field_id,
                field,
                operator: if operator.is_empty() {
                    "include".to_string()
                } else {
                    operator
                },
                values,
            }]
        }
        _ => Vec::new(),
    }
}

fn parse_filter_values(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .flat_map(parse_filter_values)
            .filter(|item| !item.trim().is_empty())
            .collect(),
        Value::String(text) => text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect(),
        Value::Number(number) => vec![number.to_string()],
        Value::Bool(flag) => vec![flag.to_string()],
        _ => Vec::new(),
    }
}

pub(super) fn matches(worksheet: &Worksheet, row: u32, filter: &PivotFilter) -> bool {
    let cell = worksheet.data.get(&format!("{row},{}", filter.column));
    let raw = cell_to_string(cell).trim().to_string();
    let lower = raw.to_lowercase();
    let numeric = cell_to_number(cell);
    let operator = filter.operator.as_str();
    let values = &filter.values;
    if values.is_empty() && !matches!(operator, "blank" | "not_blank" | "between") {
        return true;
    }
    let has = |value: &str| values.iter().any(|item| item.as_str() == value);
    match operator {
        "blank" | "is_blank" => raw.is_empty(),
        "not_blank" | "is_not_blank" => !raw.is_empty(),
        "include" | "in" | "equals" | "eq" => has(&raw),
        "exclude" | "not_in" | "not_equals" | "ne" => !has(&raw),
        "contains" => values
            .iter()
            .any(|item| lower.contains(&item.to_lowercase())),
        "not_contains" => !values
            .iter()
            .any(|item| lower.contains(&item.to_lowercase())),
        "gt" | "greater_than" | "gte" | "greater_or_equal" | "lt" | "less_than" | "lte"
        | "less_or_equal" | "between" => {
            let target = values.first().map(String::as_str).unwrap_or("");
            let target_number = target.trim().parse::<f64>().ok();
            match (numeric, target_number) {
                (Some(number), Some(bound)) => match operator {
                    "gt" | "greater_than" => number > bound,
                    "gte" | "greater_or_equal" => number >= bound,
                    "lt" | "less_than" => number < bound,
                    "lte" | "less_or_equal" => number <= bound,
                    _ => {
                        let high = values
                            .get(1)
                            .and_then(|item| item.trim().parse::<f64>().ok())
                            .unwrap_or(bound);
                        number >= bound && number <= high
                    }
                },
                _ => {
                    if raw.is_empty() {
                        return false;
                    }
                    match operator {
                        "gt" | "greater_than" => raw.as_str() > target,
                        "gte" | "greater_or_equal" => raw.as_str() >= target,
                        "lt" | "less_than" => raw.as_str() < target,
                        "lte" | "less_or_equal" => raw.as_str() <= target,
                        _ => {
                            let high = values.get(1).map(String::as_str).unwrap_or(target);
                            raw.as_str() >= target && raw.as_str() <= high
                        }
                    }
                }
            }
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CellData;
    use std::collections::HashMap;

    fn sheet(rows: &[(&str, &str)]) -> Worksheet {
        let mut data = HashMap::new();
        for (index, (region, order)) in rows.iter().enumerate() {
            let row = index + 1;
            data.insert(
                format!("{row},0"),
                CellData {
                    value: Some((*region).to_string()),
                    ..CellData::default()
                },
            );
            data.insert(
                format!("{row},1"),
                CellData {
                    value: Some((*order).to_string()),
                    ..CellData::default()
                },
            );
        }
        Worksheet {
            name: "Data".to_string(),
            data,
            ..Worksheet::default()
        }
    }

    #[test]
    fn include_and_exclude_filter_on_text_values() {
        let worksheet = sheet(&[("East", "X1"), ("West", "X2"), ("East", "X3")]);
        let include = PivotFilter {
            column: 0,
            field: "Region".to_string(),
            operator: "include".to_string(),
            values: vec!["East".to_string()],
        };
        assert!(matches(&worksheet, 1, &include));
        assert!(!matches(&worksheet, 2, &include));
        let exclude = PivotFilter {
            operator: "exclude".to_string(),
            ..include
        };
        assert!(!matches(&worksheet, 1, &exclude));
        assert!(matches(&worksheet, 2, &exclude));
    }

    #[test]
    fn numeric_and_blank_operators_work() {
        let mut worksheet = sheet(&[("", "X1"), ("10", "X2"), ("50", "X3")]);
        worksheet.data.insert(
            "2,0".to_string(),
            CellData {
                value: Some("10".to_string()),
                typed: Some(botsheet_core::engine::value::CellValue::Number(10.0)),
                ..CellData::default()
            },
        );
        worksheet.data.remove("1,0");
        let gt = PivotFilter {
            column: 0,
            field: "Sales".to_string(),
            operator: "gt".to_string(),
            values: vec!["20".to_string()],
        };
        assert!(!matches(&worksheet, 2, &gt));
        assert!(matches(&worksheet, 3, &gt));
        let blank = PivotFilter {
            operator: "blank".to_string(),
            values: Vec::new(),
            ..gt
        };
        assert!(matches(&worksheet, 1, &blank));
        assert!(!matches(&worksheet, 2, &blank));
    }

    #[test]
    fn parses_js_filter_payload_and_aliases() {
        let value = serde_json::json!([
            { "field_id": "col:0", "field": "Region", "operator": "exclude", "values": ["West"] },
            { "field": "OrderID", "op": "contains", "value": "X" }
        ]);
        let raw = parse_raw_filters(Some(&value));
        assert_eq!(raw.len(), 2);
        assert_eq!(raw[0].field_id.as_deref(), Some("col:0"));
        assert_eq!(raw[0].operator, "exclude");
        assert_eq!(raw[0].values, vec!["West".to_string()]);
        assert_eq!(raw[1].operator, "contains");
        assert_eq!(raw[1].values, vec!["X".to_string()]);
    }
}
