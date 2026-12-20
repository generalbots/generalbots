use super::support::{require_text, suite};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default)]
struct Fields {
    entries: Vec<(String, Value)>,
}

impl Fields {
    fn from_pairs(pairs: &[(&str, Value)]) -> Self {
        let mut fields = Fields::default();
        for (key, value) in pairs {
            fields.set(key, value.clone());
        }
        fields
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    fn set(&mut self, key: &str, value: Value) {
        if let Some(entry) = self.entries.iter_mut().find(|(name, _)| name == key) {
            entry.1 = value;
            return;
        }
        self.entries.push((key.to_string(), value));
    }

    fn stringify(&self) -> String {
        let parts: Vec<String> = self
            .entries
            .iter()
            .map(|(key, value)| format!("{}:{}", json_text(&Value::String(key.clone())), json_text(value)))
            .collect();
        format!("{{{}}}", parts.join(","))
    }
}

fn json_text(value: &Value) -> String {
    match serde_json::to_string(value) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "null".to_string(),
        other => json_text(other),
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|n| n != 0.0).unwrap_or(true),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

fn label(fields: &Fields) -> String {
    for key in ["title", "name", "summary"] {
        if let Some(value) = fields.get(key) {
            if truthy(value) {
                return value_text(value);
            }
        }
    }
    fields.stringify()
}

#[derive(Clone, Debug)]
struct RecordEl {
    id: String,
    fields: Fields,
    has_fields: bool,
    text: String,
}

impl RecordEl {
    fn dataset_fields(&self) -> String {
        if self.has_fields {
            self.fields.stringify()
        } else {
            String::new()
        }
    }
}

#[derive(Default, Debug)]
struct Container {
    children: Vec<RecordEl>,
}

impl Container {
    fn find_index(&self, id: &str) -> Option<usize> {
        self.children.iter().position(|child| child.id == id)
    }

    fn child(&self, id: &str) -> Option<&RecordEl> {
        self.find_index(id).map(|index| &self.children[index])
    }

    fn upsert(&mut self, id: &str, fields: Option<Fields>, title: Option<&str>, text: Option<&str>) {
        let index = match self.find_index(id) {
            Some(index) => index,
            None => {
                self.children.push(RecordEl {
                    id: id.to_string(),
                    fields: Fields::default(),
                    has_fields: false,
                    text: String::new(),
                });
                self.children.len() - 1
            }
        };
        let el = &mut self.children[index];
        match fields {
            Some(fields) => {
                el.text = label(&fields);
                el.fields = fields;
                el.has_fields = true;
            }
            None => {
                el.text = title
                    .or(text)
                    .unwrap_or(id)
                    .to_string();
            }
        }
    }

    fn patch_field(&mut self, id: &str, field: &str, value: Value) {
        let index = match self.find_index(id) {
            Some(index) => index,
            None => return,
        };
        let mut fields = if self.children[index].has_fields {
            self.children[index].fields.clone()
        } else {
            Fields::default()
        };
        fields.set(field, value);
        let el = &mut self.children[index];
        el.text = label(&fields);
        el.fields = fields;
        el.has_fields = true;
    }

    fn delete_record(&mut self, id: &str) {
        if let Some(index) = self.find_index(id) {
            self.children.remove(index);
        }
    }
}

#[test]
fn delta_record_upsert_patch_and_delete_keep_visible_label_in_sync() {
    let source = suite("js/delta-records.js");
    require_text(&source, "function label(fields){", "label helper defined");
    require_text(
        &source,
        "return fields ? (fields.title || fields.name || fields.summary || JSON.stringify(fields)) : \"\";",
        "titled/name/summary/JSON label fallback",
    );
    require_text(
        &source,
        "el2.dataset.fields=JSON.stringify(f); el2.textContent=label(f);",
        "patch_field refreshes model and label together",
    );
    require_text(
        &source,
        "if(op.op===\"delete_record\" && op.id)",
        "delete_record handled",
    );
    require_text(
        &source,
        "window.GBDeltaRecords = { applyToContainer: applyToContainer",
        "renderer exported",
    );

    let mut titled = Container::default();
    titled.upsert(
        "t1",
        Some(Fields::from_pairs(&[
            ("title", json!("Widget Pro")),
            ("price", json!(19.99)),
        ])),
        None,
        None,
    );
    assert_eq!(
        titled.child("t1").map(|el| el.text.as_str()),
        Some("Widget Pro")
    );

    let mut json_row = Container::default();
    json_row.upsert(
        "j1",
        Some(Fields::from_pairs(&[
            ("sku", json!("X1")),
            ("qty", json!(3)),
        ])),
        None,
        None,
    );
    assert_eq!(
        json_row.child("j1").map(|el| el.text.as_str()),
        Some("{\"sku\":\"X1\",\"qty\":3}")
    );

    let mut patched_json = Container::default();
    patched_json.upsert(
        "p1",
        Some(Fields::from_pairs(&[
            ("sku", json!("X1")),
            ("qty", json!(3)),
        ])),
        None,
        None,
    );
    patched_json.patch_field("p1", "qty", json!(5));
    let row = patched_json.child("p1");
    assert_eq!(
        row.map(|el| el.dataset_fields()),
        Some("{\"sku\":\"X1\",\"qty\":5}".to_string()),
        "model updated"
    );
    assert_eq!(
        row.map(|el| el.text.clone()),
        Some("{\"sku\":\"X1\",\"qty\":5}".to_string()),
        "visible label tracks model"
    );

    let mut patched_title = Container::default();
    patched_title.upsert(
        "t2",
        Some(Fields::from_pairs(&[
            ("title", json!("Widget Pro")),
            ("price", json!(19.99)),
        ])),
        None,
        None,
    );
    patched_title.patch_field("t2", "title", json!("Widget Max"));
    assert_eq!(
        patched_title.child("t2").map(|el| el.text.as_str()),
        Some("Widget Max")
    );

    let mut missing = Container::default();
    missing.patch_field("missing", "qty", json!(5));
    assert_eq!(missing.children.len(), 0, "unknown id is a no-op");

    let mut deleted = Container::default();
    deleted.upsert(
        "d1",
        Some(Fields::from_pairs(&[("title", json!("Gone"))])),
        None,
        None,
    );
    deleted.delete_record("d1");
    assert!(deleted.child("d1").is_none(), "delete_record removes row");
}
