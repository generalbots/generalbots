use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

type Row = BTreeMap<String, Value>;

#[derive(Clone)]
struct Column {
    name: String,
    data_type: String,
    nullable: bool,
}

impl Column {
    fn new(name: &str, data_type: &str, nullable: bool) -> Self {
        Self {
            name: name.to_string(),
            data_type: data_type.to_string(),
            nullable,
        }
    }
}

#[derive(Clone)]
struct Field {
    value: String,
    checked: bool,
    disabled: bool,
    read_only: bool,
    is_checkbox: bool,
    aria_invalid: Option<String>,
    null_checked: bool,
    null_disabled: bool,
}

#[derive(Clone)]
struct PendingItem {
    col: Column,
    value: Value,
    error: Option<String>,
}

struct WriteCall {
    url: String,
    body: String,
}

struct RowEditor {
    columns: Vec<Column>,
    rows: Vec<Row>,
    current_row: Option<Row>,
    snapshot: Option<Row>,
    fields: BTreeMap<String, Field>,
    modal_display: String,
    stale_hidden: bool,
    errors_hidden: bool,
    errors_text: String,
    writes: Vec<WriteCall>,
    confirm_count: usize,
    confirm_pending: bool,
}

fn value_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(true) => "true".to_string(),
        Value::Bool(false) => "false".to_string(),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn to_text(value: &Value) -> String {
    value_text(value)
}

fn to_bool(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Null => false,
        other => {
            let text = value_text(other).trim().to_lowercase();
            !(text.is_empty()
                || text == "false"
                || text == "0"
                || text == "f"
                || text == "no"
                || text == "off")
        }
    }
}

fn col_is_bool(col: &Column) -> bool {
    col.data_type.to_lowercase().contains("bool")
}

fn col_is_json(col: &Column) -> bool {
    col.data_type.to_lowercase().contains("json")
}

fn col_is_integer(col: &Column) -> bool {
    let kind = col.data_type.to_lowercase();
    let decimal = Regex::new(r"numeric|decimal|float|double|real|money");
    if decimal.map(|re| re.is_match(&kind)).unwrap_or(false) {
        return false;
    }
    Regex::new(r"(^|[^a-z])(smallint|integer|bigint|serial)")
        .map(|re| re.is_match(&kind))
        .unwrap_or(false)
}

fn col_is_generated(col: &Column) -> bool {
    let kind = col.data_type.to_lowercase();
    kind.contains("identity") || kind.contains("serial")
}

fn parse_json_text(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text).ok()
}

fn same_value(editor: &RowEditor, col: &Column, before: &Value, after: &Value) -> bool {
    if before.is_null() {
        return after.is_null();
    }
    if after.is_null() {
        return false;
    }
    if col_is_bool(col) {
        return to_bool(before) == to_bool(after);
    }
    if col_is_json(col) {
        match (parse_json_text(&to_text(before)), parse_json_text(&to_text(after))) {
            (Some(left), Some(right)) => {
                return serde_json::to_string(&left).unwrap_or_default()
                    == serde_json::to_string(&right).unwrap_or_default();
            }
            _ => return to_text(before) == to_text(after),
        }
    }
    if editor.is_numeric_type(&col.name) {
        let left = to_text(before).trim().parse::<f64>().ok();
        let right = to_text(after).trim().parse::<f64>().ok();
        if let (Some(l), Some(r)) = (left, right) {
            return l == r;
        }
    }
    if before.is_object() || before.is_array() || after.is_object() || after.is_array() {
        return to_text(before) == to_text(after);
    }
    to_text(before) == to_text(after)
}

impl RowEditor {
    fn new() -> Self {
        Self {
            columns: Vec::new(),
            rows: Vec::new(),
            current_row: None,
            snapshot: None,
            fields: BTreeMap::new(),
            modal_display: "none".to_string(),
            stale_hidden: true,
            errors_hidden: true,
            errors_text: String::new(),
            writes: Vec::new(),
            confirm_count: 0,
            confirm_pending: false,
        }
    }

    fn reset(&mut self, columns: Vec<Column>, row: Row) {
        self.columns = columns;
        self.rows = vec![row.clone()];
        self.current_row = Some(row);
        self.snapshot = None;
        self.fields.clear();
        self.modal_display = "none".to_string();
        self.stale_hidden = true;
        self.errors_hidden = true;
        self.errors_text.clear();
        self.writes.clear();
        self.confirm_count = 0;
        self.confirm_pending = false;
    }

    fn set_current(&mut self, row: Row) {
        self.current_row = Some(row);
    }

    fn is_pk(&self, name: &str) -> bool {
        name == "id"
    }

    fn is_nullable(&self, name: &str) -> bool {
        match self.columns.iter().find(|col| col.name == name) {
            Some(col) => col.nullable,
            None => true,
        }
    }

    fn is_numeric_type(&self, name: &str) -> bool {
        let kind = self
            .columns
            .iter()
            .find(|col| col.name == name)
            .map(|col| col.data_type.to_lowercase())
            .unwrap_or_default();
        Regex::new(r"int|numeric|decimal|float|double|real|serial|money")
            .map(|re| re.is_match(&kind))
            .unwrap_or(false)
    }

    fn raw_text(&self, value: &Value) -> String {
        to_text(value)
    }

    fn render_editor(&mut self, snapshot: &Row) {
        self.fields.clear();
        let columns = self.columns.clone();
        for col in columns {
            let read_only = self.is_pk(&col.name) || col_is_generated(&col);
            let current = snapshot
                .get(&col.name)
                .cloned()
                .unwrap_or(Value::Null);
            let is_checkbox = !read_only && col_is_bool(&col);
            let raw = self.raw_text(&current);
            let mut field = Field {
                value: raw,
                checked: is_checkbox && to_bool(&current),
                disabled: false,
                read_only,
                is_checkbox,
                aria_invalid: None,
                null_checked: !read_only && current.is_null(),
                null_disabled: read_only || !self.is_nullable(&col.name) || col_is_bool(&col),
            };
            if field.null_checked && !field.is_checkbox {
                field.disabled = true;
            }
            self.fields.insert(col.name.clone(), field);
        }
        self.errors_hidden = true;
        self.errors_text.clear();
        self.stale_hidden = true;
    }

    fn open_row_editor(&mut self, index: usize) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        if self.columns.is_empty() {
            return;
        }
        self.snapshot = Some(row.clone());
        self.render_editor(&row);
        self.modal_display = "flex".to_string();
    }

    fn read_value(&self, col: &Column, field: &Field) -> (Value, Option<String>) {
        if field.null_checked {
            if !self.is_nullable(&col.name) {
                return (Value::Null, Some(format!("{} is required.", col.name)));
            }
            return (Value::Null, None);
        }
        if field.is_checkbox {
            return (Value::Bool(field.checked), None);
        }
        let text = field.value.clone();
        if self.is_numeric_type(&col.name) {
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                if self.is_nullable(&col.name) {
                    return (Value::Null, None);
                }
                return (Value::Null, Some(format!("{} is required.", col.name)));
            }
            let valid = Regex::new(r"^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$")
                .map(|re| re.is_match(&trimmed))
                .unwrap_or(false);
            let numeric = trimmed.parse::<f64>().ok();
            let Some(number) = numeric.filter(|n| n.is_finite() && valid) else {
                return (
                    Value::String(text),
                    Some(format!("{} must be a number.", col.name)),
                );
            };
            if col_is_integer(col) && number.fract() != 0.0 {
                return (
                    Value::String(text),
                    Some(format!("{} must be a whole number.", col.name)),
                );
            }
            return (json!(number), None);
        }
        if col_is_json(col) {
            let raw = text.trim().to_string();
            if raw.is_empty() {
                if self.is_nullable(&col.name) {
                    return (Value::Null, None);
                }
                return (Value::Null, Some(format!("{} is required.", col.name)));
            }
            match parse_json_text(&raw) {
                Some(parsed) => {
                    if parsed.is_null() || parsed.is_string() {
                        let encoded = serde_json::to_string(&parsed).unwrap_or_default();
                        return (Value::String(encoded), None);
                    }
                    return (parsed, None);
                }
                None => {
                    return (
                        Value::String(text),
                        Some(format!("{} must be valid JSON.", col.name)),
                    );
                }
            }
        }
        (Value::String(text), None)
    }

    fn collect_pending(&self, snapshot: &Row) -> Vec<PendingItem> {
        let mut pending = Vec::new();
        for col in self.columns.clone() {
            if self.is_pk(&col.name) || col_is_generated(&col) {
                continue;
            }
            let Some(field) = self.fields.get(&col.name) else {
                continue;
            };
            let (value, error) = self.read_value(&col, field);
            if let Some(message) = error {
                pending.push(PendingItem {
                    col,
                    value,
                    error: Some(message),
                });
                continue;
            }
            let before = snapshot.get(&col.name).cloned().unwrap_or(Value::Null);
            if !same_value(self, &col, &value, &before) {
                pending.push(PendingItem {
                    col,
                    value,
                    error: None,
                });
            }
        }
        pending
    }

    fn show_errors(&mut self, items: &[PendingItem]) {
        for field in self.fields.values_mut() {
            field.aria_invalid = None;
        }
        let mut messages = Vec::new();
        for item in items {
            let Some(message) = &item.error else {
                continue;
            };
            messages.push(message.clone());
            if let Some(field) = self.fields.get_mut(&item.col.name) {
                field.aria_invalid = Some("true".to_string());
            }
        }
        self.errors_text = messages.join(" ");
        self.errors_hidden = messages.is_empty();
    }

    fn apply_pending(&mut self, pending: &[PendingItem]) {
        for item in pending {
            if item.error.is_some() {
                continue;
            }
            let Some(field) = self.fields.get_mut(&item.col.name) else {
                continue;
            };
            if item.value.is_null() {
                field.null_checked = true;
                if !field.is_checkbox {
                    field.disabled = true;
                    field.value.clear();
                }
            } else if field.is_checkbox {
                field.checked = to_bool(&item.value);
            } else {
                field.disabled = false;
                field.value = to_text(&item.value);
            }
        }
    }

    fn close_now(&mut self) {
        self.modal_display = "none".to_string();
        self.snapshot = None;
        self.confirm_pending = false;
    }

    fn hide_cell_edit(&mut self, force: bool) {
        if !force && self.modal_display != "none" {
            if let Some(snapshot) = self.snapshot.clone() {
                let changed = self.collect_pending(&snapshot);
                if !changed.is_empty() {
                    self.confirm_count += 1;
                    self.confirm_pending = true;
                    return;
                }
            }
        }
        self.close_now();
    }

    fn confirm_discard(&mut self) {
        if self.confirm_pending {
            self.close_now();
        }
    }

    fn save_row_edit(&mut self) {
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        if self.modal_display == "none" {
            return;
        }
        let pk_value = snapshot
            .get("id")
            .cloned()
            .unwrap_or(Value::Null);
        if pk_value.is_null() {
            return;
        }
        let pending = self.collect_pending(&snapshot);
        if pending.iter().any(|item| item.error.is_some()) {
            self.show_errors(&pending);
            return;
        }
        self.show_errors(&[]);
        if pending.is_empty() {
            self.hide_cell_edit(true);
            return;
        }
        let Some(current) = self.current_row.clone() else {
            return;
        };
        let stale = pending.iter().any(|item| {
            let current_value = current.get(&item.col.name).cloned().unwrap_or(Value::Null);
            let before = snapshot.get(&item.col.name).cloned().unwrap_or(Value::Null);
            !same_value(self, &item.col, &current_value, &before)
        });
        if stale {
            self.snapshot = Some(current.clone());
            self.render_editor(&current);
            self.apply_pending(&pending);
            self.stale_hidden = false;
            return;
        }
        let mut data = Map::new();
        for item in &pending {
            data.insert(item.col.name.clone(), item.value.clone());
        }
        let body = json!({
            "pk_value": to_text(&pk_value),
            "data": Value::Object(data),
        });
        let body_text = serde_json::to_string(&body).unwrap_or_default();
        self.writes.push(WriteCall {
            url: "/api/database/table/items/row".to_string(),
            body: body_text,
        });
        self.close_now();
    }

    fn field(&self, name: &str) -> Option<&Field> {
        self.fields.get(name)
    }

    fn field_mut(&mut self, name: &str) -> Option<&mut Field> {
        self.fields.get_mut(name)
    }
}

fn fixture_columns() -> Vec<Column> {
    vec![
        Column::new("id", "UUID", false),
        Column::new("name", "VARCHAR(255)", false),
        Column::new("price", "NUMERIC(10,2)", true),
        Column::new("active", "BOOLEAN", false),
        Column::new("meta", "JSONB", true),
    ]
}

fn fixture_row() -> Row {
    let mut row = Row::new();
    row.insert("id".to_string(), json!("1"));
    row.insert("name".to_string(), json!("old"));
    row.insert("price".to_string(), json!("10.50"));
    row.insert("active".to_string(), json!("false"));
    row.insert("meta".to_string(), json!("{\"a\":1}"));
    row
}

fn set_field(editor: &mut RowEditor, name: &str, value: &str) {
    if let Some(field) = editor.field_mut(name) {
        field.value = value.to_string();
    }
}

fn field_value(editor: &RowEditor, name: &str) -> String {
    editor
        .field(name)
        .map(|field| field.value.clone())
        .unwrap_or_default()
}

fn field_checked(editor: &RowEditor, name: &str) -> bool {
    editor
        .field(name)
        .map(|field| field.checked)
        .unwrap_or(false)
}

fn parse_body(write: &WriteCall) -> Value {
    serde_json::from_str::<Value>(&write.body).unwrap_or(Value::Null)
}

#[test]
fn issue_3499_typed_row_editor_contract() {
    let mut editor = RowEditor::new();
    editor.reset(fixture_columns(), fixture_row());
    editor.open_row_editor(0);
    assert_eq!(
        editor.snapshot.as_ref().and_then(|row| row.get("id")),
        Some(&json!("1"))
    );
    assert_eq!(editor.modal_display, "flex");
    assert!(!field_checked(&editor, "active"));
    assert_eq!(field_value(&editor, "price"), "10.50");
    assert_eq!(field_value(&editor, "meta"), "{\"a\":1}");

    set_field(&mut editor, "name", "new");
    set_field(&mut editor, "price", "12.5");
    if let Some(field) = editor.field_mut("active") {
        field.checked = true;
    }
    set_field(&mut editor, "meta", "{\"b\":2}");
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 1);
    assert_eq!(editor.writes[0].url, "/api/database/table/items/row");
    let body = parse_body(&editor.writes[0]);
    assert_eq!(body["pk_value"], json!("1"));
    assert_eq!(body["data"]["name"], json!("new"));
    assert_eq!(body["data"]["price"], json!(12.5));
    assert_eq!(body["data"]["active"], json!(true));
    assert_eq!(body["data"]["meta"], json!({"b": 2}));
    let mut keys: Vec<String> = body["data"]
        .as_object()
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    assert_eq!(keys, vec!["active", "meta", "name", "price"]);
    assert_eq!(editor.modal_display, "none");

    let mut editor = RowEditor::new();
    editor.reset(fixture_columns(), fixture_row());
    editor.open_row_editor(0);
    set_field(&mut editor, "price", "not-a-number");
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 0);
    assert_eq!(editor.modal_display, "flex");
    assert!(!editor.errors_hidden);
    assert!(editor.errors_text.contains("price must be a number"));
    assert_eq!(
        editor
            .field("price")
            .and_then(|f| f.aria_invalid.as_deref()),
        Some("true")
    );

    let mut editor = RowEditor::new();
    let mut columns = fixture_columns();
    columns.push(Column::new("qty", "INTEGER", false));
    let mut row = fixture_row();
    row.insert("qty".to_string(), json!("1"));
    editor.reset(columns, row);
    editor.open_row_editor(0);
    set_field(&mut editor, "qty", "1.5");
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 0);
    assert!(editor.errors_text.contains("whole number"));
    set_field(&mut editor, "qty", "2");
    set_field(&mut editor, "meta", "{oops");
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 0);
    assert!(editor.errors_text.contains("valid JSON"));

    let mut editor = RowEditor::new();
    let mut row = fixture_row();
    row.insert("meta".to_string(), json!("null"));
    editor.reset(fixture_columns(), row);
    editor.open_row_editor(0);
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 0);
    editor.open_row_editor(0);
    set_field(&mut editor, "meta", "\"hello\"");
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 1);
    assert_eq!(
        parse_body(&editor.writes[0])["data"]["meta"],
        json!("\"hello\"")
    );

    let mut editor = RowEditor::new();
    editor.reset(fixture_columns(), fixture_row());
    editor.open_row_editor(0);
    set_field(&mut editor, "name", "mine");
    let mut theirs = fixture_row();
    theirs.insert("name".to_string(), json!("theirs"));
    editor.set_current(theirs);
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 0);
    assert_eq!(
        editor
            .snapshot
            .as_ref()
            .and_then(|row| row.get("name"))
            .and_then(|value| value.as_str()),
        Some("theirs")
    );
    assert!(!editor.stale_hidden);
    assert_eq!(field_value(&editor, "name"), "mine");

    let mut editor = RowEditor::new();
    editor.reset(fixture_columns(), fixture_row());
    editor.open_row_editor(0);
    set_field(&mut editor, "name", "changed");
    editor.hide_cell_edit(false);
    assert_eq!(editor.confirm_count, 1);
    assert_eq!(editor.modal_display, "flex");
    editor.confirm_discard();
    assert_eq!(editor.modal_display, "none");
    assert_eq!(editor.writes.len(), 0);
    editor.open_row_editor(0);
    if let Some(field) = editor.field_mut("price") {
        field.null_checked = true;
    }
    editor.save_row_edit();
    assert_eq!(editor.writes.len(), 1);
    assert_eq!(parse_body(&editor.writes[0])["data"]["price"], Value::Null);
}
