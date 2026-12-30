use super::five_editor_model::{numeric, value_to_opt};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct GridCell {
    pub value: Option<String>,
    pub formula: Option<String>,
    pub seq: Option<i64>,
}

impl GridCell {
    pub fn text(&self) -> String {
        if let Some(formula) = &self.formula {
            if !formula.is_empty() {
                return formula.clone();
            }
        }
        self.value.clone().unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub cells: BTreeMap<String, GridCell>,
    pub worksheet_index: usize,
    pub sheet_id: Option<String>,
    pub loaded_sheet_id: Option<String>,
    pub window_id: String,
    pub last_rendered_range: String,
}

impl Grid {
    pub fn new(window_id: String) -> Self {
        Self {
            cells: BTreeMap::new(),
            worksheet_index: 0,
            sheet_id: None,
            loaded_sheet_id: None,
            window_id,
            last_rendered_range: "0:1000|0:100".to_string(),
        }
    }

    pub fn clear(&mut self) {
        self.cells.clear();
    }

    pub fn cell_text(&self, key: &str) -> String {
        self.cells
            .get(key)
            .map(|cell| cell.text())
            .unwrap_or_default()
    }

    pub fn apply_key(&mut self, key: &str, value: Option<&String>) {
        let text = value.cloned().unwrap_or_default();
        let seq = self.cells.get(key).and_then(|cell| cell.seq);
        let cell = if text.starts_with('=') {
            GridCell {
                value: Some(String::new()),
                formula: Some(text),
                seq,
            }
        } else {
            GridCell {
                value: Some(text),
                formula: None,
                seq,
            }
        };
        self.cells.insert(key.to_string(), cell);
    }

    pub fn seed_workbook(&mut self, workbook: &Value, index: usize) {
        self.cells.clear();
        let data = workbook
            .get("worksheets")
            .and_then(Value::as_array)
            .and_then(|items| items.get(index))
            .and_then(|worksheet| worksheet.get("data"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (key, item) in data {
            let value = value_to_opt(item.get("value"));
            let formula = item
                .get("formula")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_string);
            self.cells.insert(
                key,
                GridCell {
                    value,
                    formula,
                    seq: None,
                },
            );
        }
    }

    pub fn apply_remote_value(&mut self, key: &str, value: &str, seq: Option<i64>) {
        let mut cell = self.cells.get(key).cloned().unwrap_or_default();
        cell.value = Some(value.to_string());
        if seq.is_some() {
            cell.seq = seq;
        }
        self.cells.insert(key.to_string(), cell);
    }

    pub fn grid_value(&self, row: i64, col: i64) -> String {
        self.cell_text(&format!("{row},{col}"))
    }

    pub fn grid_hash(&self) -> String {
        let mut keys: Vec<&String> = self.cells.keys().collect();
        keys.sort_by(|left, right| cell_sort_key(left).cmp(&cell_sort_key(right)));
        let rows: Vec<Value> = keys
            .into_iter()
            .map(|key| {
                let value = self
                    .cells
                    .get(key)
                    .map(|cell| cell.text())
                    .unwrap_or_default();
                json!([key, value])
            })
            .collect();
        serde_json::to_string(&rows).unwrap_or_default()
    }
}

fn cell_sort_key(key: &str) -> (i64, i64) {
    let mut parts = key.split(',');
    let row = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let col = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (row, col)
}

pub fn sheet_hash(workbook: &Value, index: usize) -> String {
    let data = workbook
        .get("worksheets")
        .and_then(Value::as_array)
        .and_then(|items| items.get(index))
        .and_then(|worksheet| worksheet.get("data"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut keys: Vec<&String> = data.keys().collect();
    keys.sort_by(|left, right| cell_sort_key(left).cmp(&cell_sort_key(right)));
    let rows: Vec<Value> = keys
        .into_iter()
        .map(|key| {
            let item = data.get(key).cloned().unwrap_or_else(|| json!({}));
            let formula = item.get("formula").and_then(Value::as_str).unwrap_or("");
            let value = if !formula.is_empty() {
                formula.to_string()
            } else {
                match item.get("value") {
                    None | Some(Value::Null) => String::new(),
                    Some(Value::String(text)) => text.clone(),
                    Some(other) => other.to_string(),
                }
            };
            json!([key, value])
        })
        .collect();
    serde_json::to_string(&rows).unwrap_or_default()
}


#[path = "five_editor_client/part2.rs"]
mod part2;

#[path = "five_editor_client/part3.rs"]
mod part3;

pub use self::part2::{Anchor, Engine, EngineKnown, EngineRecord, EngineStacks, QueueItem, ReplayItem, SheetVersion};
pub use self::part3::{Client, Conflict, ConflictOutcome};
