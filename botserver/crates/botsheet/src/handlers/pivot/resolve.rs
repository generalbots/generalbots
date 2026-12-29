//! Pivot request resolution and aggregation planning (#4213/#4215).
//!
//! Resolves stable column IDs / labels into source columns, applies filters
//! before aggregation, supports multiple measures and turns the definition's
//! presentation options into a deterministic matrix.

use super::aggregate::Aggregation;
use super::filter::{parse_raw_filters, PivotFilter};
use super::helpers::{cell_to_string, parse_range};
use super::ValueSpec;
use crate::types::{PivotRequest, Worksheet};
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};

pub(super) type PivotFailure = (StatusCode, Json<Value>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FieldRef {
    pub(super) column: u32,
    pub(super) name: String,
    pub(super) date_group: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PivotOptions {
    pub(super) sort: String,
    pub(super) top_n: usize,
    pub(super) show_subtotals: bool,
    pub(super) show_row_totals: bool,
    pub(super) show_col_totals: bool,
    pub(super) show_grand_total: bool,
}

impl Default for PivotOptions {
    fn default() -> Self {
        Self {
            sort: "key-asc".to_string(),
            top_n: 0,
            show_subtotals: false,
            show_row_totals: true,
            show_col_totals: true,
            show_grand_total: true,
        }
    }
}

pub(super) struct PivotPlan {
    pub(super) worksheet_index: usize,
    pub(super) worksheet_name: String,
    pub(super) source_range: String,
    pub(super) bounds: (u32, u32, u32, u32),
    pub(super) row_cols: Vec<FieldRef>,
    pub(super) col_cols: Vec<FieldRef>,
    pub(super) value_specs: Vec<ValueSpec>,
    pub(super) aggregations: Vec<Aggregation>,
    pub(super) value_formats: Vec<String>,
    pub(super) filters: Vec<PivotFilter>,
    pub(super) row_label: String,
    pub(super) options: PivotOptions,
}

fn bad_request(message: impl Into<String>) -> PivotFailure {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": message.into() })),
    )
}

fn bad_range(message: impl Into<String>) -> PivotFailure {
    let payload = Json(json!({ "error": message.into(), "code": "pivot_invalid_range" }));
    (StatusCode::BAD_REQUEST, payload)
}

fn column_name(column: u32) -> String {
    botsheet_core::formulas::refs::col_index_to_name(column).unwrap_or_else(|| "A".to_string())
}

fn column_label(column: u32, headers: &[(u32, String)]) -> String {
    headers
        .iter()
        .find(|(candidate, _)| *candidate == column)
        .map(|(_, name)| name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| format!("Column {}", column_name(column)))
}

fn parse_field_id(id: &str) -> Option<u32> {
    id.trim()
        .strip_prefix("col:")
        .and_then(|value| value.trim().parse::<u32>().ok())
}

/// Display captions for saved pivot data fields are written as
/// `Header (AGG)` (see `definition::build_saved_pivot`). Clients that reopen a
/// saved pivot may send that caption back as the field name; accept the base
/// header when the caption suffix carries a known aggregation token.
fn decorated_field(name: &str) -> Option<(&str, &str)> {
    let trimmed = name.trim();
    let open = trimmed.rfind(" (")?;
    let inner = trimmed[open + 2..].strip_suffix(')')?;
    let base = trimmed[..open].trim();
    if base.is_empty() || Aggregation::parse(inner).is_none() {
        return None;
    }
    Some((base, inner))
}

fn resolve_column(
    field_id: Option<&str>,
    field: Option<&str>,
    headers: &[(u32, String)],
) -> Result<u32, PivotFailure> {
    if let Some(id) = field_id {
        if let Some(column) = parse_field_id(id) {
            if headers.iter().any(|(candidate, _)| *candidate == column) {
                return Ok(column);
            }
            return Err(bad_request(format!(
                "Unknown field id: {id} (outside the source range)"
            )));
        }
    }
    let wanted = field.unwrap_or("").trim();
    if wanted.is_empty() {
        return Err(bad_request("Unknown field: "));
    }
    let mut matches: Vec<u32> = headers
        .iter()
        .filter(|(_, name)| name.trim() == wanted)
        .map(|(column, _)| *column)
        .collect();
    if matches.is_empty() {
        if let Some((base, _)) = decorated_field(wanted) {
            matches = headers
                .iter()
                .filter(|(_, name)| name.trim() == base)
                .map(|(column, _)| *column)
                .collect();
        }
    }
    match matches.as_slice() {
        [column] => Ok(*column),
        [] => Err(bad_request(format!("Unknown field: {wanted}"))),
        _ => Err((
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": format!("Ambiguous field: {wanted}; use a stable field_id"),
                "code": "pivot_ambiguous_field",
                "field": wanted,
            })),
        )),
    }
}

fn string_from<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    let object = value.as_object()?;
    for key in keys {
        if let Some(text) = object.get(*key).and_then(Value::as_str) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn resolve_ref(
    raw: Option<&Value>,
    fallback: Option<&str>,
    headers: &[(u32, String)],
    default_date_group: &str,
) -> Result<FieldRef, PivotFailure> {
    let field_id = raw.and_then(|value| string_from(value, &["field_id", "fieldId", "id"]));
    let field = raw
        .and_then(|value| string_from(value, &["field", "name", "label"]))
        .or(fallback);
    let column = resolve_column(field_id, field, headers)?;
    let date_group = raw
        .and_then(|value| string_from(value, &["date_group", "dateGroup"]))
        .unwrap_or(default_date_group)
        .to_ascii_lowercase();
    Ok(FieldRef {
        column,
        name: column_label(column, headers),
        date_group,
    })
}

fn resolve_refs(
    list: &[String],
    raw_list: &[Value],
    headers: &[(u32, String)],
    default_date_group: &str,
) -> Result<Vec<FieldRef>, PivotFailure> {
    let count = list.len().max(raw_list.len());
    let mut out = Vec::new();
    for index in 0..count {
        let raw = raw_list.get(index);
        let fallback = list.get(index).map(String::as_str);
        if raw.is_none() && fallback.map(str::trim).unwrap_or("").is_empty() {
            continue;
        }
        out.push(resolve_ref(raw, fallback, headers, default_date_group)?);
    }
    Ok(out)
}

fn definition_value<'a>(req: &'a PivotRequest, key: &str) -> Option<&'a Value> {
    req.definition
        .as_ref()
        .and_then(|definition| definition.get(key))
}
fn definition_value_first<'a>(req: &'a PivotRequest, keys: &[&str]) -> Option<&'a Value> {
    for key in keys {
        if let Some(value) = definition_value(req, key) {
            if !value.is_null() {
                return Some(value);
            }
        }
    }
    None
}

fn bool_option(value: Option<&Value>, default: bool) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => !matches!(text.trim().to_ascii_lowercase().as_str(), "false" | "0" | "off" | "no"),
        Some(Value::Number(number)) => number.as_i64().unwrap_or(1) != 0,
        _ => default,
    }
}

fn numeric_option(value: Option<&Value>) -> usize {
    match value {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0) as usize,
        Some(Value::String(text)) => text.trim().parse::<usize>().unwrap_or(0),
        _ => 0,
    }
}

fn resolve_options(req: &PivotRequest) -> PivotOptions {
    let sort = definition_value_first(req, &["sort", "sortBy"])
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "key-asc".to_string());
    PivotOptions {
        sort,
        top_n: numeric_option(definition_value_first(req, &["top_n", "topN"])),
        show_subtotals: bool_option(definition_value_first(req, &["subtotals", "showSubtotals"]), false),
        show_row_totals: bool_option(definition_value_first(req, &["row_totals", "showRowTotals"]), true),
        show_col_totals: bool_option(definition_value_first(req, &["col_totals", "showColTotals"]), true),
        show_grand_total: bool_option(definition_value_first(req, &["grand_total", "showGrandTotal"]), true),
    }
}

fn value_definition<'a>(req: &'a PivotRequest, index: usize) -> Option<&'a Value> {
    definition_value(req, "values").and_then(Value::as_array).and_then(|items| items.get(index))
}

fn map_aggregation(raw: &str) -> Option<Aggregation> {
    Aggregation::parse(raw)
}
pub(super) fn resolve_plan(
    req: &PivotRequest,
    worksheet_index: usize,
    worksheet_name: &str,
    worksheet: &Worksheet,
) -> Result<PivotPlan, PivotFailure> {
    let source_range = req
        .source_range
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| bad_range("Invalid or missing source_range (e.g. A1:D100)"))?;
    let bounds = parse_range(source_range)
        .ok_or_else(|| bad_range("Invalid or missing source_range (e.g. A1:D100)"))?;
    let (r1, c1, r2, c2) = bounds;
    if r2.saturating_sub(r1) < 1 {
        return Err(bad_range(
            "source_range must include at least a header row and one data row",
        ));
    }
    let headers: Vec<(u32, String)> = (c1..=c2)
        .map(|column| {
            let name = cell_to_string(worksheet.data.get(&format!("{r1},{column}")))
                .trim()
                .to_string();
            (column, name)
        })
        .collect();
    let default_date_group = definition_value_first(req, &["date_group", "dateGroup"])
        .and_then(Value::as_str)
        .unwrap_or("none");
    let definition_rows: Vec<Value> = definition_value(req, "rows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let definition_cols: Vec<Value> = definition_value_first(req, &["cols", "columns"])
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let row_raw: &[Value] = if req.row_fields.is_empty() {
        &definition_rows
    } else {
        &req.row_fields
    };
    let col_raw: &[Value] = if req.col_fields.is_empty() {
        &definition_cols
    } else {
        &req.col_fields
    };
    let row_names: Vec<String> = if req.rows.is_empty() {
        row_raw
            .iter()
            .filter_map(|value| {
                string_from(value, &["field", "name", "label"]).map(str::to_string)
            })
            .collect()
    } else {
        req.rows.clone()
    };
    let col_names: Vec<String> = if req.cols.is_empty() {
        col_raw
            .iter()
            .filter_map(|value| {
                string_from(value, &["field", "name", "label"]).map(str::to_string)
            })
            .collect()
    } else {
        req.cols.clone()
    };
    let row_cols = resolve_refs(&row_names, row_raw, &headers, default_date_group)?;
    let col_cols = resolve_refs(&col_names, col_raw, &headers, default_date_group)?;

    let mut value_specs = Vec::new();
    let mut aggregations = Vec::new();
    let mut value_formats = Vec::new();
    let value_defs = definition_value(req, "values").and_then(Value::as_array);
    let value_count = req
        .values
        .len()
        .max(value_defs.map(|items| items.len()).unwrap_or(0));
    for index in 0..value_count {
        let parsed = req.values.get(index);
        let raw = value_definition(req, index);
        let field_id = raw.and_then(|value| string_from(value, &["field_id", "fieldId", "id"]));
        let field_name = parsed
            .map(|spec| spec.field.trim())
            .filter(|value| !value.is_empty())
            .or_else(|| raw.and_then(|value| string_from(value, &["field", "name", "label"])));
        let column = resolve_column(field_id, field_name, &headers)?;
        let aggregation_text = raw
            .and_then(|value| string_from(value, &["agg", "aggregation", "function"]))
            .map(str::to_string)
            .or_else(|| {
                field_name
                    .and_then(decorated_field)
                    .map(|(_, token)| token.to_string())
            })
            .or_else(|| parsed.map(|spec| spec.agg.clone()))
            .unwrap_or_else(|| "SUM".to_string())
            .trim()
            .to_ascii_uppercase();
        let aggregation = map_aggregation(&aggregation_text).ok_or_else(|| {
            let field = field_name.unwrap_or("");
            (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": format!(
                        "Unsupported aggregation '{aggregation_text}' for field '{field}'; use SUM, COUNT, COUNT_NUMBERS, AVG, MIN or MAX"
                    ),
                    "code": "pivot_unsupported_aggregation",
                    "field": field,
                    "agg": aggregation_text,
                })),
            )
        })?;
        let field = column_label(column, &headers);
        let format = raw
            .and_then(|value| string_from(value, &["format", "number_format", "numberFormat"]))
            .unwrap_or("general")
            .to_string();
        value_specs.push(ValueSpec {
            column,
            field,
            aggregation: aggregation.token().to_string(),
        });
        aggregations.push(aggregation);
        value_formats.push(format);
    }
    if value_specs.is_empty() {
        return Err(bad_request(
            "Pivot requires at least one value field (e.g. values:[{\"field\":\"Amount\",\"agg\":\"SUM\"}])",
        ));
    }

    let filter_value = req
        .filters
        .as_ref()
        .or(req.filter.as_ref())
        .or_else(|| definition_value_first(req, &["filters", "filter"]));
    let mut filters = Vec::new();
    for raw in parse_raw_filters(filter_value) {
        let field_id = raw.field_id.as_deref();
        let field_name = raw.field.as_deref().unwrap_or("");
        let column = resolve_column(field_id, Some(field_name), &headers)?;
        filters.push(PivotFilter {
            column,
            field: column_label(column, &headers),
            operator: raw.operator,
            values: raw.values,
        });
    }

    let row_label = if row_cols.is_empty() {
        value_specs
            .first()
            .map(|spec| spec.field.clone())
            .unwrap_or_else(|| "Row".to_string())
    } else {
        row_cols
            .iter()
            .map(|field| field.name.clone())
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let options = resolve_options(req);
    Ok(PivotPlan {
        worksheet_index,
        worksheet_name: worksheet_name.to_string(),
        source_range: source_range.to_string(),
        bounds,
        row_cols,
        col_cols,
        value_specs,
        aggregations,
        value_formats,
        filters,
        row_label,
        options,
    })
}
