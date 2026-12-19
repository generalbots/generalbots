//! Shared fixture/accessor helpers for the analytics runtime ports.

use super::analytics_polls_model::poll_create;
use super::analytics_state_model::{fresh_state, num_value, seed_state, BASE_TS};
use super::analytics_qa_model::qa_submit;
use serde_json::{json, Value};

pub fn event(kind: &str, viewer: &str, ts: f64, slide: i64, duration: i64) -> Value {
    json!({
        "type": kind,
        "viewerId": viewer,
        "ts": ts,
        "slide": slide,
        "duration": duration
    })
}

pub fn fixed_stream() -> Vec<Value> {
    let base = BASE_TS;
    vec![
        event("open", "viewer-a", base, 0, 0),
        event("enter", "viewer-a", base + 100.0, 0, 0),
        event("dwell", "viewer-a", base + 1100.0, 0, 1000),
        event("leave", "viewer-a", base + 1100.0, 0, 0),
        event("open", "viewer-b", base + 200.0, 0, 0),
        event("enter", "viewer-b", base + 300.0, 1, 0),
        event("dwell", "viewer-b", base + 1300.0, 1, 1000),
        event("open", "viewer-a", base + 2000.0, 0, 0),
    ]
}

pub fn with_events(events: Vec<Value>) -> Value {
    let mut state = fresh_state();
    if let Some(obj) = state.as_object_mut() {
        obj.insert("events".to_string(), Value::Array(events));
    }
    state
}

pub fn seeded() -> Value {
    let mut state = fresh_state();
    seed_state(&mut state, 20);
    state
}

pub fn field_num(value: &Value, key: &str) -> f64 {
    num_value(value.get(key), f64::NAN)
}

pub fn field_text(value: &Value, key: &str) -> String {
    match value.get(key).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

pub fn rows_of<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    match value.get(key).and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    }
}

pub fn json_string(value: &Value) -> String {
    match serde_json::to_string(value) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

pub fn ids_csv(rows: &[Value]) -> String {
    rows.iter()
        .map(|row| field_text(row, "id"))
        .collect::<Vec<String>>()
        .join(",")
}

pub fn choice_poll() -> (Value, String) {
    let mut state = fresh_state();
    let input = json!({
        "question": "poll-question",
        "options": ["opt-a", "opt-b", "opt-c"],
        "createdAt": 1000
    });
    match poll_create(&mut state, &input) {
        Some(id) => (state, id),
        None => {
            assert!(false, "choice poll fixture created");
            (state, String::new())
        }
    }
}

pub fn push_raw_response(state: &mut Value, poll_id: &str, response: Value) {
    if let Some(polls) = state.get_mut("polls").and_then(Value::as_array_mut) {
        for poll in polls {
            if poll.get("id").and_then(Value::as_str) == Some(poll_id) {
                if let Some(rows) = poll.get_mut("responses").and_then(Value::as_array_mut) {
                    rows.push(response);
                }
                break;
            }
        }
    }
}

pub fn qa_state() -> (Value, String, String) {
    let mut state = fresh_state();
    let first = qa_submit(
        &mut state,
        &json!({
            "text": "first-question", "viewerId": "viewer-1",
            "name": "name-1", "email": "mail-1", "ts": 100
        }),
    );
    let second = qa_submit(
        &mut state,
        &json!({ "text": "second-question", "policy": "anonymous", "ts": 200 }),
    );
    let first_id = match first {
        Some(row) => field_text(&row, "id"),
        None => String::new(),
    };
    let second_id = match second {
        Some(row) => field_text(&row, "id"),
        None => String::new(),
    };
    (state, first_id, second_id)
}
