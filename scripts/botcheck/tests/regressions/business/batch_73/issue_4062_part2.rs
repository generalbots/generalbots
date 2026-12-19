use super::*;
use super::super::inspection_model::{
    add_observation, add_source, create_draft, mark_at, Draft, Mark, Source,
};
use serde_json::{json, Value};

pub(super) fn build(fixture: &Value) -> (Draft, Vec<Source>, Vec<Mark>) {
    let mut draft = create_draft("insp-test", &field_str(fixture, "reference"), None);
    let mut sources: Vec<Source> = Vec::new();
    let mut views: Vec<Value> = Vec::new();
    if let Some(list) = fixture.get("views").and_then(Value::as_array) {
        for view in list {
            views.push(view.clone());
            let source = add_source(
                &mut draft,
                &field_str(view, "name"),
                &field_str(view, "role"),
                &field_str(view, "data_url"),
                field_f64(view, "width"),
                field_f64(view, "height"),
            );
            if let Some(value) = source {
                sources.push(value);
            }
        }
    }
    let mut marks: Vec<Mark> = Vec::new();
    if let Some(list) = fixture.get("marks").and_then(Value::as_array) {
        for mark in list {
            let role = field_str(mark, "view");
            let source_index = match views
                .iter()
                .position(|view| field_str(view, "role") == role)
            {
                Some(index) => index,
                None => continue,
            };
            let source_id = match sources.get(source_index) {
                Some(source) => source.id.clone(),
                None => continue,
            };
            let rect = match mark.get("rect") {
                Some(value) => value.clone(),
                None => Value::Null,
            };
            let options = json!({"label": field_str(mark, "label")});
            if let Some(created) = mark_at(&mut draft, &source_id, &rect, Some(&options)) {
                marks.push(created);
            }
        }
    }
    if let Some(list) = fixture.get("observations").and_then(Value::as_array) {
        for entry in list {
            let role = field_str(entry, "view");
            let source_index = match views
                .iter()
                .position(|view| field_str(view, "role") == role)
            {
                Some(index) => index,
                None => continue,
            };
            let source_id = match sources.get(source_index) {
                Some(source) => source.id.clone(),
                None => continue,
            };
            let mark_index = match entry.get("mark").and_then(Value::as_u64) {
                Some(value) => value as usize,
                None => continue,
            };
            let mark_id = match marks.get(mark_index) {
                Some(mark) => mark.id.clone(),
                None => continue,
            };
            let _ = add_observation(
                &mut draft,
                Some(&source_id),
                Some(&mark_id),
                &field_str(entry, "text"),
                "Receiver",
            );
        }
    }
    (draft, sources, marks)
}

