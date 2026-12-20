//! Deterministic Rust model of `66b_connect_steps.js`.

use super::connect_core_model::{field, js_number, js_string, one_of, STEP_TYPES};
use super::connect_feed_model::{apply_parameters, sample_feed};
use super::connect_steps_group::{group_step, unpivot_step};
use serde_json::{json, Value};

pub fn columns_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .take(30)
        .collect()
}

fn number_from_text(text_value: &str) -> f64 {
    let trimmed = text_value.trim();
    if trimmed.is_empty() {
        0.0
    } else {
        trimmed.parse::<f64>().unwrap_or(f64::NAN)
    }
}

pub fn compare(a: &Value, b: &str, op: &str) -> bool {
    let left = js_string(a).to_lowercase();
    let right = b.to_lowercase();
    match op {
        "eq" => left == right,
        "neq" => left != right,
        "contains" => left.contains(&right),
        "gt" => {
            let na = js_number(a);
            let nb = number_from_text(b);
            na > nb || (na.is_nan() && left > right)
        }
        "lt" => {
            let na = js_number(a);
            let nb = number_from_text(b);
            na < nb || (na.is_nan() && left < right)
        }
        _ => false,
    }
}

pub(super) fn columns_of(table: &Value) -> Vec<String> {
    field(table, "columns")
        .as_array()
        .map(|items| items.iter().map(js_string).collect())
        .unwrap_or_default()
}

pub(super) fn rewrite(columns: Vec<Value>, rows: Vec<Value>, lineage: Vec<Value>) -> Value {
    json!({"columns": columns, "rows": rows, "lineage": lineage})
}

fn select_step(table: &Value, config: &Value) -> (Value, bool) {
    let wanted = columns_list(&js_string(&field(config, "columns")));
    if wanted.is_empty() {
        return (table.clone(), false);
    }
    let columns = columns_of(table);
    let indices: Vec<usize> = wanted
        .iter()
        .filter_map(|name| columns.iter().position(|column| column == name))
        .collect();
    if indices.is_empty() {
        return (table.clone(), false);
    }
    let new_columns: Vec<Value> = indices
        .iter()
        .map(|index| Value::String(columns[*index].clone()))
        .collect();
    let rows: Vec<Value> = field(table, "rows")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|row| {
                    let cells = row.as_array().cloned().unwrap_or_default();
                    Value::Array(
                        indices
                            .iter()
                            .map(|index| cells.get(*index).cloned().unwrap_or(Value::Null))
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let lineage: Vec<Value> = field(table, "lineage")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|line| {
                    let cells = line.as_array().cloned().unwrap_or_default();
                    Value::Array(
                        indices
                            .iter()
                            .map(|index| cells.get(*index).cloned().unwrap_or(Value::Null))
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    (rewrite(new_columns, rows, lineage), true)
}

fn filter_step(table: &Value, config: &Value, parameters: Option<&Value>) -> (Value, bool) {
    let field_name = js_string(&field(config, "field")).trim().to_string();
    let columns = columns_of(table);
    let index = match columns.iter().position(|column| column == &field_name) {
        Some(found) => found,
        None => return (table.clone(), false),
    };
    let op = one_of(&js_string(&field(config, "op")), &["eq", "neq", "contains", "gt", "lt"], "eq");
    let value = apply_parameters(&field(config, "value"), parameters);
    let rows_value = field(table, "rows");
    let lineage_value = field(table, "lineage");
    let rows = rows_value.as_array().cloned().unwrap_or_default();
    let lineage_in = lineage_value.as_array().cloned().unwrap_or_default();
    let mut out_rows = Vec::new();
    let mut out_lineage = Vec::new();
    for (position, row) in rows.iter().enumerate() {
        let cells = row.as_array().cloned().unwrap_or_default();
        let cell = cells.get(index).cloned().unwrap_or(Value::Null);
        if !compare(&cell, &value, &op) {
            continue;
        }
        out_rows.push(row.clone());
        if let Some(line) = lineage_in.get(position) {
            out_lineage.push(line.clone());
        } else {
            out_lineage.push(json!([]));
        }
    }
    let columns_out: Vec<Value> = columns.iter().map(|name| Value::String(name.clone())).collect();
    (rewrite(columns_out, out_rows, out_lineage), true)
}

fn rename_step(table: &Value, id: &Value, config: &Value) -> (Value, bool) {
    let from = js_string(&field(config, "from")).trim().to_string();
    let to = js_string(&field(config, "to")).trim().to_string();
    let columns = columns_of(table);
    let index = match columns.iter().position(|column| column == &from) {
        Some(found) if !to.is_empty() => found,
        _ => return (table.clone(), false),
    };
    let new_columns: Vec<Value> = columns
        .iter()
        .enumerate()
        .map(|(position, name)| {
            if position == index {
                Value::String(to.clone())
            } else {
                Value::String(name.clone())
            }
        })
        .collect();
    let lineage: Vec<Value> = field(table, "lineage")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|line| {
                    let cells = line.as_array().cloned().unwrap_or_default();
                    Value::Array(
                        cells
                            .iter()
                            .enumerate()
                            .map(|(position, cell)| {
                                let mut next = cell.clone();
                                if position == index {
                                    if let Some(map) = next.as_object_mut() {
                                        map.insert("stepId".to_string(), id.clone());
                                    }
                                }
                                next
                            })
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let rows = field(table, "rows");
    let rows_out = rows.as_array().cloned().unwrap_or_default();
    (rewrite(new_columns, rows_out, lineage), true)
}

fn coerce(value: &Value, kind: &str) -> Value {
    match kind {
        "number" => {
            let parsed = js_number(value);
            if parsed.is_finite() {
                if parsed.fract() == 0.0 {
                    json!(parsed as i64)
                } else {
                    json!(parsed)
                }
            } else {
                value.clone()
            }
        }
        "date" => {
            let raw = js_string(value).trim().to_string();
            let ok = raw.len() == 10
                && raw.chars().enumerate().all(|(index, ch)| {
                    if index == 4 || index == 7 {
                        ch == '-'
                    } else {
                        ch.is_ascii_digit()
                    }
                });
            if ok { Value::String(raw) } else { value.clone() }
        }
        _ => Value::String(js_string(value)),
    }
}

fn type_step(table: &Value, id: &Value, config: &Value) -> (Value, bool) {
    let field_name = js_string(&field(config, "field")).trim().to_string();
    let columns = columns_of(table);
    let index = match columns.iter().position(|column| column == &field_name) {
        Some(found) => found,
        None => return (table.clone(), false),
    };
    let kind = one_of(&js_string(&field(config, "to")), &["text", "number", "date"], "text");
    let rows: Vec<Value> = field(table, "rows")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|row| {
                    let mut cells = row.as_array().cloned().unwrap_or_default();
                    if let Some(cell) = cells.get_mut(index) {
                        *cell = coerce(cell, &kind);
                    }
                    Value::Array(cells)
                })
                .collect()
        })
        .unwrap_or_default();
    let lineage: Vec<Value> = field(table, "lineage")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|line| {
                    let cells = line.as_array().cloned().unwrap_or_default();
                    Value::Array(
                        cells
                            .iter()
                            .enumerate()
                            .map(|(position, cell)| {
                                let mut next = cell.clone();
                                if position == index {
                                    if let Some(map) = next.as_object_mut() {
                                        map.insert("stepId".to_string(), id.clone());
                                    }
                                }
                                next
                            })
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let columns_out: Vec<Value> = columns.iter().map(|name| Value::String(name.clone())).collect();
    (rewrite(columns_out, rows, lineage), true)
}

pub fn apply_step_checked(
    table: &Value,
    step: &Value,
    parameters: Option<&Value>,
) -> (Value, bool) {
    if table.is_null() || !step.is_object() {
        return (table.clone(), false);
    }
    if let Some(Value::Bool(false)) = step.get("enabled") {
        return (table.clone(), false);
    }
    let config = match step.get("config") {
        Some(value) if value.is_object() => value.clone(),
        _ => json!({}),
    };
    let id = field(step, "id");
    let step_type = js_string(&field(step, "type"));
    if !STEP_TYPES.iter().any(|item| *item == step_type) {
        return (table.clone(), false);
    }
    match step_type.as_str() {
        "select" => select_step(table, &config),
        "filter" => filter_step(table, &config, parameters),
        "rename" => rename_step(table, &id, &config),
        "type" => type_step(table, &id, &config),
        "unpivot" => unpivot_step(table, &id, &config),
        "group" => group_step(table, &id, &config),
        _ => (table.clone(), false),
    }
}

pub fn apply_step(table: &Value, step: &Value, parameters: Option<&Value>) -> Value {
    apply_step_checked(table, step, parameters).0
}

pub fn apply_all(target: &Value, connector: Option<&Value>) -> (Value, usize) {
    let mut table = sample_feed(connector);
    let mut applied = 0usize;
    let parameters = target.get("parameters");
    if let Some(Value::Array(steps)) = target.get("steps") {
        for step in steps {
            if let Some(Value::Bool(false)) = step.get("enabled") {
                continue;
            }
            let (next, changed) = apply_step_checked(&table, step, parameters);
            if changed {
                applied += 1;
            }
            table = next;
        }
    }
    (table, applied)
}

pub fn preview(target: &Value, connector: Option<&Value>, up_to: Option<usize>) -> Value {
    let mut table = sample_feed(connector);
    let steps = match target.get("steps").and_then(|value| value.as_array()) {
        Some(found) => found.clone(),
        None => Vec::new(),
    };
    let limit = match up_to {
        Some(count) => count.min(steps.len()),
        None => steps.len(),
    };
    let parameters = target.get("parameters");
    for step in steps.iter().take(limit) {
        if let Some(Value::Bool(false)) = step.get("enabled") {
            continue;
        }
        table = apply_step(&table, step, parameters);
    }
    table
}
