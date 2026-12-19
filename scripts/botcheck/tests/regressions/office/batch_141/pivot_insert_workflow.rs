use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Destination {
    pub kind: String,
    pub worksheet_index: Option<usize>,
    pub start_cell: String,
    pub overwrite: bool,
}

#[derive(Clone, Debug)]
pub struct PivotConfig {
    pub name: String,
    pub rows: Vec<String>,
    pub values: Vec<(String, String)>,
    pub source_range: String,
    pub destination: Destination,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub url: String,
    pub body: Value,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub rows: Vec<String>,
    pub values: Vec<(String, String)>,
    pub source_range: String,
    pub dest_index: usize,
    pub fingerprint: u64,
    pub static_copy: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InsertOutcome {
    Committed,
    Blocked,
    Failed,
    Pending,
    Ignored,
}

pub struct Workbook {
    pub worksheets: Vec<(String, Vec<Vec<String>>)>,
    pub entries: Vec<Entry>,
    pub requests: Vec<Request>,
    pub active_index: usize,
    pub render_count: usize,
    pub status_message: String,
    pub status_error: bool,
    pub busy: bool,
    pub fail_next: bool,
    pub defer_next: bool,
    pub deferred_bodies: Vec<Value>,
    pub editing: Option<Entry>,
    name_buffer: String,
    pub deleted: Option<(Entry, usize, (String, Vec<Vec<String>>))>,
}

fn shared_source() -> Vec<Vec<String>> {
    vec![
        vec!["Region".into(), "Sales".into(), "Cost".into(), "OrderID".into()],
        vec!["East".into(), "-40".into(), "5".into(), "X1".into()],
        vec!["West".into(), "80".into(), "12".into(), "X2".into()],
        vec!["East".into(), "50".into(), "4".into(), "X3".into()],
    ]
}

fn fingerprint(rows: &[Vec<String>]) -> u64 {
    let mut hash = 1469598103934665603u64;
    for row in rows {
        for cell in row {
            for byte in cell.bytes() {
                hash ^= byte as u64;
                hash = hash.wrapping_mul(1099511628211);
            }
        }
    }
    hash
}

fn field_id(name: &str) -> &'static str {
    match name {
        "Region" => "col:0",
        "Sales" => "col:1",
        "Cost" => "col:2",
        "OrderID" => "col:3",
        _ => "col:0",
    }
}

impl Workbook {
    pub fn new() -> Self {
        Self {
            worksheets: vec![("Sheet1".to_string(), shared_source())],
            entries: Vec::new(),
            requests: Vec::new(),
            active_index: 0,
            render_count: 0,
            status_message: String::new(),
            status_error: false,
            busy: false,
            fail_next: false,
            defer_next: false,
            deferred_bodies: Vec::new(),
            editing: None,
            name_buffer: String::new(),
            deleted: None,
        }
    }

    pub fn config(&self, name: &str) -> PivotConfig {
        PivotConfig {
            name: name.to_string(),
            rows: vec!["Region".into()],
            values: vec![("Sales".into(), "SUM".into())],
            source_range: "A1:D4".into(),
            destination: Destination {
                kind: "new".into(),
                worksheet_index: None,
                start_cell: "A1".into(),
                overwrite: false,
            },
        }
    }

    pub fn run_preview(&mut self) -> usize {
        self.entries.len()
    }

    pub fn saved_labels(&self) -> Vec<String> {
        if self.entries.is_empty() {
            return vec!["No saved pivots in this workbook yet.".to_string()];
        }
        let current_source = fingerprint(&self.worksheets[0].1);
        let mut labels = Vec::new();
        for entry in &self.entries {
            labels.push(entry.name.clone());
            if entry.static_copy {
                labels.push("Static copy".to_string());
            }
            if entry.fingerprint != current_source {
                labels.push("Source data changed".to_string());
            }
        }
        labels
    }

    fn build_body(&self, config: &PivotConfig) -> Value {
        let mode = if self.editing.is_some() { "update" } else { "insert" };
        let dest = &config.destination;
        let destination = json!({
            "type": dest.kind,
            "worksheet_index": dest.worksheet_index,
            "start_cell": dest.start_cell,
            "overwrite": dest.overwrite,
            "preserve_formatting": true
        });
        let row_fields: Vec<Value> = config
            .rows
            .iter()
            .map(|field| json!({ "field": field, "field_id": field_id(field) }))
            .collect();
        let values: Vec<Value> = config
            .values
            .iter()
            .map(|(field, agg)| json!({ "field": field, "agg": agg }))
            .collect();
        let name = if self.editing.is_some() && !self.name_buffer.is_empty() {
            self.name_buffer.clone()
        } else {
            config.name.clone()
        };
        json!({
            "sheet_id": "book-4216",
            "source_range": config.source_range,
            "rows": config.rows,
            "row_fields": row_fields,
            "values": values,
            "mode": mode,
            "preview": false,
            "commit": true,
            "destination": destination,
            "preserve_formatting": true,
            "source_version": 7,
            "pivot_id": self.editing.as_ref().map(|entry| entry.id.clone()).unwrap_or_default(),
            "name": name
        })
    }

    fn commit_body(&mut self, body: &Value) -> InsertOutcome {
        let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("");
        let dest = body.get("destination");
        let dest_type = dest.and_then(|v| v.get("type")).and_then(|v| v.as_str()).unwrap_or("new");
        let dest_index_value = dest.and_then(|v| v.get("worksheet_index")).and_then(|v| v.as_u64());
        let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("Pivot").to_string();
        let pivot_id = body.get("pivot_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let rows: Vec<String> = body
            .get("rows")
            .and_then(|v| v.as_array())
            .map(|items| items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let values: Vec<(String, String)> = body
            .get("values")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        (
                            item.get("field").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            item.get("agg").and_then(|v| v.as_str()).unwrap_or("SUM").to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let source_range = body
            .get("source_range")
            .and_then(|v| v.as_str())
            .unwrap_or("A1:D4")
            .to_string();
        let current_fp = fingerprint(&self.worksheets[0].1);
        match mode {
            "insert" => {
                let index = if dest_type == "new" {
                    self.worksheets.push((
                        name.clone(),
                        vec![
                            vec!["Region".into(), "Sales".into()],
                            vec!["East".into(), "20".into()],
                            vec!["West".into(), "80".into()],
                        ],
                    ));
                    self.active_index = self.worksheets.len() - 1;
                    self.render_count += 1;
                    self.worksheets.len() - 1
                } else {
                    dest_index_value.unwrap_or(0) as usize
                };
                let id = if pivot_id.is_empty() {
                    format!("pivot-{index}")
                } else {
                    pivot_id
                };
                self.entries.push(Entry {
                    id,
                    name,
                    rows,
                    values,
                    source_range,
                    dest_index: index,
                    fingerprint: current_fp,
                    static_copy: true,
                });
                self.status_message = format!("Pivot saved ({} sheets)", self.worksheets.len());
                self.status_error = false;
            }
            "update" => {
                for entry in &mut self.entries {
                    if entry.id == pivot_id {
                        entry.name = name.clone();
                        entry.rows = rows.clone();
                        entry.values = values.clone();
                        entry.source_range = source_range.clone();
                        entry.dest_index = dest_index_value.unwrap_or(entry.dest_index as u64) as usize;
                    }
                }
                self.status_message = "Pivot updated".to_string();
                self.status_error = false;
            }
            "refresh" => {
                for entry in &mut self.entries {
                    if entry.id == pivot_id {
                        entry.dest_index = dest_index_value.unwrap_or(entry.dest_index as u64) as usize;
                        entry.fingerprint = current_fp;
                    }
                }
                self.status_message = "Pivot refreshed".to_string();
                self.status_error = false;
            }
            "delete" => {
                let index = dest_index_value.unwrap_or(0) as usize;
                let entry_index = self.entries.iter().position(|entry| entry.id == pivot_id);
                if let Some(entry_index) = entry_index {
                    let entry = self.entries.remove(entry_index);
                    if self.worksheets.len() > 1 && index < self.worksheets.len() {
                        let removed = self.worksheets.remove(index);
                        self.deleted = Some((entry, index, removed));
                    }
                    if self.active_index >= self.worksheets.len() {
                        self.active_index = self.worksheets.len().saturating_sub(1);
                    }
                }
                self.status_message = "Pivot deleted".to_string();
                self.status_error = false;
            }
            _ => {}
        }
        InsertOutcome::Committed
    }

    pub fn insert_click(&mut self, config: &PivotConfig) -> InsertOutcome {
        if self.busy {
            return InsertOutcome::Ignored;
        }
        if config.destination.kind == "existing" && !config.destination.overwrite {
            self.status_message =
                "The destination contains data. Enable overwrite or choose another location."
                    .to_string();
            self.status_error = true;
            return InsertOutcome::Blocked;
        }
        let body = self.build_body(config);
        self.requests.push(Request {
            url: "/api/sheet/pivot".to_string(),
            body: body.clone(),
        });
        if self.fail_next {
            self.fail_next = false;
            self.status_message = "Could not save the pivot: disk full".to_string();
            self.status_error = true;
            self.busy = false;
            return InsertOutcome::Failed;
        }
        if self.defer_next {
            self.defer_next = false;
            self.busy = true;
            self.deferred_bodies.push(body);
            return InsertOutcome::Pending;
        }
        let outcome = self.commit_body(&body);
        self.busy = false;
        outcome
    }

    pub fn resolve_deferred(&mut self) -> InsertOutcome {
        let Some(body) = self.deferred_bodies.pop() else {
            return InsertOutcome::Ignored;
        };
        let outcome = self.commit_body(&body);
        self.busy = false;
        outcome
    }

    pub fn refresh_entry(&mut self, index: usize) -> InsertOutcome {
        let Some(entry) = self.entries.get(index).cloned() else {
            return InsertOutcome::Ignored;
        };
        let body = json!({
            "sheet_id": "book-4216",
            "pivot_id": entry.id,
            "source_range": entry.source_range,
            "rows": entry.rows,
            "values": entry.values.iter().map(|(field, agg)| json!({"field": field, "agg": agg})).collect::<Vec<Value>>(),
            "mode": "refresh",
            "preserve_formatting": true,
            "destination": {
                "type": "existing",
                "worksheet_index": entry.dest_index,
                "start_cell": "A1",
                "overwrite": true,
                "preserve_formatting": true
            }
        });
        self.requests.push(Request { url: "/api/sheet/pivot".to_string(), body: body.clone() });
        self.commit_body(&body)
    }

    pub fn begin_edit(&mut self, index: usize) {
        if let Some(entry) = self.entries.get(index).cloned() {
            self.name_buffer = entry.name.clone();
            self.editing = Some(entry);
        }
    }

    pub fn set_name(&mut self, name: &str) {
        self.name_buffer = name.to_string();
    }

    pub fn delete_entry(&mut self, index: usize) -> InsertOutcome {
        let Some(entry) = self.entries.get(index).cloned() else {
            return InsertOutcome::Ignored;
        };
        let body = json!({
            "sheet_id": "book-4216",
            "pivot_id": entry.id,
            "name": entry.name,
            "worksheet_index": entry.dest_index,
            "mode": "delete",
            "action": "delete",
            "destination": {
                "type": "existing",
                "worksheet_index": entry.dest_index,
                "worksheet_name": entry.name
            }
        });
        self.requests.push(Request { url: "/api/sheet/pivot".to_string(), body: body.clone() });
        self.commit_body(&body)
    }

    pub fn undo_delete(&mut self) -> bool {
        let Some((entry, index, worksheet)) = self.deleted.take() else {
            return false;
        };
        let insert_at = index.min(self.worksheets.len());
        self.worksheets.insert(insert_at, worksheet);
        self.entries.push(entry);
        true
    }

    pub fn region_totals(&self) -> (BTreeMap<String, f64>, f64) {
        let rows = &self.worksheets[0].1;
        let mut totals = BTreeMap::new();
        let mut grand = 0.0;
        for row in rows.iter().skip(1) {
            if row.len() < 2 {
                continue;
            }
            let value: f64 = row[1].parse().unwrap_or(0.0);
            *totals.entry(row[0].clone()).or_insert(0.0) += value;
            grand += value;
        }
        (totals, grand)
    }
}
