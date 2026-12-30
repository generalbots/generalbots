use super::*;
use serde_json::{json, Map, Value};

impl RowEditor {
    pub(super) fn close_now(&mut self) {
        self.modal_display = "none".to_string();
        self.snapshot = None;
        self.confirm_pending = false;
    }

    pub(super) fn hide_cell_edit(&mut self, force: bool) {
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

    pub(super) fn confirm_discard(&mut self) {
        if self.confirm_pending {
            self.close_now();
        }
    }

    pub(super) fn save_row_edit(&mut self) {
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

    pub(super) fn field(&self, name: &str) -> Option<&Field> {
        self.fields.get(name)
    }

    pub(super) fn field_mut(&mut self, name: &str) -> Option<&mut Field> {
        self.fields.get_mut(name)
    }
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
