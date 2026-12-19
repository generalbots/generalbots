//! Unpivot and group steps for the `66b_connect_steps.js` model.

use super::connect_core_model::{field, js_number, js_string, one_of};
use super::connect_steps_model::{columns_list, columns_of, rewrite};
use serde_json::{json, Value};
use std::collections::HashMap;

pub fn unpivot_step(table: &Value, id: &Value, config: &Value) -> (Value, bool) {
    let selected = columns_list(&js_string(&field(config, "columns")));
    let columns = columns_of(table);
    let indices: Vec<usize> = selected
        .iter()
        .filter_map(|name| columns.iter().position(|column| column == name))
        .collect();
    if indices.is_empty() {
        return (table.clone(), false);
    }
    let keep: Vec<usize> = (0..columns.len()).filter(|index| !indices.contains(index)).collect();
    let category_header = {
        let raw = js_string(&field(config, "categoryHeader"));
        if raw.is_empty() { "series".to_string() } else { raw.trim().to_string() }
    };
    let value_header = {
        let raw = js_string(&field(config, "valueHeader"));
        if raw.is_empty() { "value".to_string() } else { raw.trim().to_string() }
    };
    let mut new_columns: Vec<Value> = keep
        .iter()
        .map(|index| Value::String(columns[*index].clone()))
        .collect();
    new_columns.push(Value::String(category_header));
    new_columns.push(Value::String(value_header));
    let mut rows = Vec::new();
    let mut lineage = Vec::new();
    let row_items = field(table, "rows").as_array().cloned().unwrap_or_default();
    let line_items = field(table, "lineage").as_array().cloned().unwrap_or_default();
    for (position, row) in row_items.iter().enumerate() {
        let cells = row.as_array().cloned().unwrap_or_default();
        let line_cells = line_items
            .get(position)
            .and_then(|line| line.as_array().cloned())
            .unwrap_or_default();
        for source_index in &indices {
            let name = columns[*source_index].clone();
            let mut out_row: Vec<Value> = keep
                .iter()
                .map(|index| cells.get(*index).cloned().unwrap_or(Value::Null))
                .collect();
            out_row.push(Value::String(name.clone()));
            out_row.push(cells.get(*source_index).cloned().unwrap_or(Value::Null));
            rows.push(Value::Array(out_row));
            let mut out_line: Vec<Value> = keep
                .iter()
                .map(|index| line_cells.get(*index).cloned().unwrap_or(Value::Null))
                .collect();
            out_line.push(json!({
                "stepId": id,
                "stepType": "unpivot",
                "sourceField": "(column)"
            }));
            out_line.push(json!({
                "stepId": id,
                "stepType": "unpivot",
                "sourceField": name
            }));
            lineage.push(Value::Array(out_line));
        }
    }
    (rewrite(new_columns, rows, lineage), true)
}

#[derive(Clone)]
struct Bucket {
    key: String,
    total: f64,
    count: i64,
    source: Vec<Value>,
}

fn round_value(value: f64) -> Value {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 {
        json!(rounded as i64)
    } else {
        json!(rounded)
    }
}

pub fn group_step(table: &Value, id: &Value, config: &Value) -> (Value, bool) {
    let by = js_string(&field(config, "by")).trim().to_string();
    let agg_field = js_string(&field(config, "aggField")).trim().to_string();
    let columns = columns_of(table);
    let by_index = match columns.iter().position(|column| column == &by) {
        Some(found) => found,
        None => return (table.clone(), false),
    };
    let field_index = match columns.iter().position(|column| column == &agg_field) {
        Some(found) => found,
        None => return (table.clone(), false),
    };
    let agg = one_of(&js_string(&field(config, "agg")), &["sum", "count"], "sum");
    let row_items = field(table, "rows").as_array().cloned().unwrap_or_default();
    let line_items = field(table, "lineage").as_array().cloned().unwrap_or_default();
    let mut groups: Vec<Bucket> = Vec::new();
    let mut lookup: HashMap<String, usize> = HashMap::new();
    for (row_index, row) in row_items.iter().enumerate() {
        let cells = row.as_array().cloned().unwrap_or_default();
        let key = js_string(&cells.get(by_index).cloned().unwrap_or(Value::Null));
        let bucket_index = match lookup.get(&key) {
            Some(found) => *found,
            None => {
                let source = line_items
                    .get(row_index)
                    .and_then(|line| line.as_array().cloned())
                    .unwrap_or_default();
                groups.push(Bucket { key: key.clone(), total: 0.0, count: 0, source });
                lookup.insert(key.clone(), groups.len() - 1);
                groups.len() - 1
            }
        };
        let amount = js_number(&cells.get(field_index).cloned().unwrap_or(Value::Null));
        if let Some(bucket) = groups.get_mut(bucket_index) {
            bucket.total += if amount.is_finite() { amount } else { 0.0 };
            bucket.count += 1;
        }
    }
    let value_header = if agg == "count" { "count" } else { "total" };
    let rows: Vec<Value> = groups
        .iter()
        .map(|bucket| {
            let second = if agg == "count" {
                json!(bucket.count)
            } else {
                round_value(bucket.total)
            };
            Value::Array(vec![Value::String(bucket.key.clone()), second])
        })
        .collect();
    let lineage: Vec<Value> = groups
        .iter()
        .map(|bucket| {
            let first = json!({
                "stepId": id,
                "stepType": "group",
                "sourceField": by.clone()
            });
            let mut second = match bucket.source.get(field_index) {
                Some(cell) if cell.is_object() => cell.clone(),
                _ => json!({
                    "stepId": id,
                    "stepType": "group",
                    "sourceField": agg_field.clone()
                }),
            };
            if let Some(map) = second.as_object_mut() {
                map.insert("stepId".to_string(), id.clone());
                map.insert("stepType".to_string(), Value::String("group".to_string()));
            }
            Value::Array(vec![first, second])
        })
        .collect();
    (rewrite(vec![Value::String(by), Value::String(value_header.to_string())], rows, lineage), true)
}
