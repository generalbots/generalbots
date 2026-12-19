//! Rust mirror of `slides/modules/68_analytics_qa.js`.

use super::analytics_state_model::{format_number, num_value, pseudonym, uid};
use serde_json::{json, Value};


fn text_of(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Some(Value::Number(n)) => match n.as_f64() {
            Some(v) => format_number(v),
            None => String::new(),
        },
        Some(other) => other.to_string(),
    }
}

fn set_field(target: &mut Value, key: &str, value: Value) {
    if let Some(obj) = target.as_object_mut() {
        obj.insert(key.to_string(), value);
    }
}

fn field_is_array(target: &Value, key: &str) -> bool {
    matches!(target.get(key), Some(Value::Array(_)))
}

fn find_question_index(state: &Value, id: &str) -> Option<usize> {
    let rows = state.get("questions").and_then(Value::as_array)?;
    for (index, row) in rows.iter().enumerate() {
        if row.get("id").and_then(Value::as_str) == Some(id) {
            return Some(index);
        }
    }
    None
}

pub fn qa_get(state: &Value, id: &str) -> Option<Value> {
    let rows = state.get("questions").and_then(Value::as_array)?;
    for row in rows {
        if row.get("id").and_then(Value::as_str) == Some(id) {
            return Some(row.clone());
        }
    }
    None
}

pub fn qa_submit(state: &mut Value, input: &Value) -> Option<Value> {
    let text = text_of(input.get("text")).trim().to_string();
    if text.is_empty() {
        return None;
    }
    let anonymous = input.get("policy").and_then(Value::as_str) == Some("anonymous");
    let submitted_by = if anonymous {
        Value::Null
    } else {
        json!({
            "viewerId": text_of(input.get("viewerId")),
            "name": text_of(input.get("name")),
            "email": text_of(input.get("email"))
        })
    };
    let question = json!({
        "id": uid("qa"),
        "text": text,
        "ts": num_value(input.get("ts"), 0.0),
        "votes": 0,
        "voters": [],
        "status": "pending",
        "answer": "",
        "anonymous": anonymous,
        "submittedBy": submitted_by
    });
    if let Some(obj) = state.as_object_mut() {
        let entry = obj.entry("questions".to_string()).or_insert_with(|| json!([]));
        if !entry.is_array() {
            *entry = json!([]);
        }
        if let Some(rows) = entry.as_array_mut() {
            rows.push(question.clone());
        }
    }
    Some(question)
}

pub fn qa_upvote(state: &mut Value, id: &str, viewer_id: &str) -> bool {
    let index = match find_question_index(state, id) {
        Some(index) => index,
        None => return false,
    };
    let rows = match state.get_mut("questions").and_then(Value::as_array_mut) {
        Some(rows) => rows,
        None => return false,
    };
    let question = &mut rows[index];
    if question.get("status").and_then(Value::as_str) == Some("rejected") {
        return false;
    }
    let voter = pseudonym(viewer_id);
    if !field_is_array(question, "voters") {
        set_field(question, "voters", json!([]));
    }
    let absent = match question.get("voters").and_then(Value::as_array) {
        Some(items) => !items.iter().any(|row| row.as_str() == Some(voter.as_str())),
        None => false,
    };
    if !absent {
        return false;
    }
    if let Some(items) = question.get_mut("voters").and_then(Value::as_array_mut) {
        items.push(Value::String(voter));
    }
    let votes = num_value(question.get("votes"), 0.0) + 1.0;
    set_field(question, "votes", json!(votes));
    true
}

pub fn qa_moderate(state: &mut Value, id: &str, decision: &str) -> bool {
    if decision != "approve" && decision != "reject" {
        return false;
    }
    let index = match find_question_index(state, id) {
        Some(index) => index,
        None => return false,
    };
    let rows = match state.get_mut("questions").and_then(Value::as_array_mut) {
        Some(rows) => rows,
        None => return false,
    };
    set_field(
        &mut rows[index],
        "status",
        json!(if decision == "approve" { "approved" } else { "rejected" }),
    );
    true
}

pub fn qa_answer(state: &mut Value, id: &str, answer: &str) -> bool {
    let index = match find_question_index(state, id) {
        Some(index) => index,
        None => return false,
    };
    let rows = match state.get_mut("questions").and_then(Value::as_array_mut) {
        Some(rows) => rows,
        None => return false,
    };
    let question = &mut rows[index];
    if question.get("status").and_then(Value::as_str) == Some("rejected") {
        return false;
    }
    set_field(question, "answer", json!(answer));
    set_field(question, "status", json!("answered"));
    true
}

pub fn qa_filter(state: &Value, status: &str) -> Vec<Value> {
    let rows: &[Value] = match state.get("questions").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    rows.iter()
        .filter(|question| question.get("status").and_then(Value::as_str) == Some(status))
        .cloned()
        .collect()
}

pub fn qa_queue(state: &Value) -> Vec<Value> {
    qa_filter(state, "pending")
}

pub fn qa_approved(state: &Value) -> Vec<Value> {
    qa_filter(state, "approved")
}

pub fn qa_archive(state: &Value) -> Vec<Value> {
    qa_filter(state, "answered")
}

pub fn qa_count(state: &Value) -> usize {
    let rows: &[Value] = match state.get("questions").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    rows.iter()
        .filter(|question| question.get("status").and_then(Value::as_str) != Some("rejected"))
        .count()
}

pub fn qa_attribution(question: &Value) -> String {
    let anonymous = question.get("anonymous").and_then(Value::as_bool) == Some(true);
    let submitted_by = match question.get("submittedBy") {
        Some(value @ Value::Object(_)) => value,
        _ => return "Anonymous attendee".to_string(),
    };
    if anonymous {
        return "Anonymous attendee".to_string();
    }
    for key in ["name", "email", "viewerId"] {
        let value = text_of(submitted_by.get(key));
        if !value.is_empty() {
            return value;
        }
    }
    "Anonymous attendee".to_string()
}
