//! Rust mirror of `slides/modules/69_analytics_polls.js`.

use super::analytics_compute_model::csv_row;
use super::analytics_state_model::{
    format_number, js_round, num_value, pseudonym, uid, POLL_RESPONSE_BUDGET_MS,
};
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

fn poll_index(state: &Value, id: &str) -> Option<usize> {
    let rows = state.get("polls").and_then(Value::as_array)?;
    for (index, row) in rows.iter().enumerate() {
        if row.get("id").and_then(Value::as_str) == Some(id) {
            return Some(index);
        }
    }
    None
}

pub fn poll_get(state: &Value, id: &str) -> Option<Value> {
    let rows = state.get("polls").and_then(Value::as_array)?;
    for row in rows {
        if row.get("id").and_then(Value::as_str) == Some(id) {
            return Some(row.clone());
        }
    }
    None
}

fn options_of(input: &Value) -> Vec<String> {
    if let Some(rows) = input.get("options").and_then(Value::as_array) {
        return rows
            .iter()
            .map(|value| text_of(Some(value)).trim().to_string())
            .filter(|value| !value.is_empty())
            .collect();
    }
    if input.get("type").and_then(Value::as_str) == Some("rating") {
        return ["1", "2", "3", "4", "5"]
            .iter()
            .map(|value| (*value).to_string())
            .collect();
    }
    text_of(input.get("options"))
        .split(',')
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

pub fn poll_create(state: &mut Value, input: &Value) -> Option<String> {
    let question = text_of(input.get("question")).trim().to_string();
    let kind = if input.get("type").and_then(Value::as_str) == Some("rating") {
        "rating"
    } else {
        "choice"
    };
    let options = options_of(input);
    if question.is_empty() || options.len() < 2 {
        return None;
    }
    let id = uid("poll");
    let poll = json!({
        "id": id,
        "question": question,
        "type": kind,
        "options": options,
        "status": "draft",
        "createdAt": num_value(input.get("createdAt"), 0.0),
        "launchedAt": 0,
        "closedAt": 0,
        "responses": []
    });
    if let Some(obj) = state.as_object_mut() {
        let entry = obj.entry("polls".to_string()).or_insert_with(|| json!([]));
        if !entry.is_array() {
            *entry = json!([]);
        }
        if let Some(rows) = entry.as_array_mut() {
            rows.push(poll);
        }
    }
    Some(id)
}

pub fn poll_launch(state: &mut Value, id: &str, ts: f64) -> bool {
    let index = match poll_index(state, id) {
        Some(index) => index,
        None => return false,
    };
    let rows = match state.get_mut("polls").and_then(Value::as_array_mut) {
        Some(rows) => rows,
        None => return false,
    };
    if rows[index].get("status").and_then(Value::as_str) != Some("draft") {
        return false;
    }
    set_field(&mut rows[index], "status", json!("live"));
    set_field(&mut rows[index], "launchedAt", json!(ts));
    true
}

pub fn poll_close(state: &mut Value, id: &str, ts: f64) -> bool {
    let index = match poll_index(state, id) {
        Some(index) => index,
        None => return false,
    };
    let rows = match state.get_mut("polls").and_then(Value::as_array_mut) {
        Some(rows) => rows,
        None => return false,
    };
    if rows[index].get("status").and_then(Value::as_str) != Some("live") {
        return false;
    }
    set_field(&mut rows[index], "status", json!("closed"));
    set_field(&mut rows[index], "closedAt", json!(ts));
    true
}

pub fn poll_respond(state: &mut Value, id: &str, input: &Value) -> bool {
    let index = match poll_index(state, id) {
        Some(index) => index,
        None => return false,
    };
    let value = text_of(input.get("value"));
    let allowed = match state
        .get("polls")
        .and_then(Value::as_array)
        .and_then(|rows| rows.get(index))
        .and_then(|poll| poll.get("options"))
        .and_then(Value::as_array)
    {
        Some(options) => options.iter().any(|opt| opt.as_str() == Some(value.as_str())),
        None => false,
    };
    if !allowed {
        return false;
    }
    let rows = match state.get_mut("polls").and_then(Value::as_array_mut) {
        Some(rows) => rows,
        None => return false,
    };
    let poll = &mut rows[index];
    if poll.get("status").and_then(Value::as_str) != Some("live") {
        return false;
    }
    if !field_is_array(poll, "responses") {
        set_field(poll, "responses", json!([]));
    }
    if let Some(responses) = poll.get_mut("responses").and_then(Value::as_array_mut) {
        responses.push(json!({
            "id": uid("resp"),
            "viewerId": text_of(input.get("viewerId")),
            "value": value,
            "ts": num_value(input.get("ts"), 0.0)
        }));
    }
    true
}

pub fn poll_results(state: &Value, id: &str) -> Option<Value> {
    let poll = poll_get(state, id)?;
    let responses: &[Value] = match poll.get("responses").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    let total = responses.len();
    let options: &[Value] = match poll.get("options").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    let mut out_options: Vec<Value> = Vec::new();
    for option in options {
        let label = text_of(Some(option));
        let count = responses
            .iter()
            .filter(|response| response.get("value").and_then(Value::as_str) == Some(label.as_str()))
            .count();
        let percent = if total > 0 {
            js_round((count as f64 / total as f64) * 10_000.0) / 100.0
        } else {
            0.0
        };
        out_options.push(json!({
            "label": label,
            "count": count as i64,
            "percent": percent
        }));
    }
    let mut first_ts: Option<f64> = None;
    for response in responses {
        let ts = num_value(response.get("ts"), 0.0);
        first_ts = Some(match first_ts {
            Some(current) if current <= ts => current,
            _ => ts,
        });
    }
    let launched_at = num_value(poll.get("launchedAt"), 0.0);
    let latency = match first_ts {
        Some(ts) if total > 0 && launched_at != 0.0 => (ts - launched_at).max(0.0),
        _ => 0.0,
    };
    let within_budget = total > 0 && latency <= POLL_RESPONSE_BUDGET_MS;
    Some(json!({
        "id": text_of(poll.get("id")),
        "question": text_of(poll.get("question")),
        "type": text_of(poll.get("type")),
        "status": text_of(poll.get("status")),
        "options": out_options,
        "total": total as i64,
        "latencyMs": latency,
        "withinBudget": within_budget,
        "renderMs": 0,
        "renderWithinBudget": true
    }))
}

pub fn poll_by_status(state: &Value, status: &str) -> Vec<Value> {
    let rows: &[Value] = match state.get("polls").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    rows.iter()
        .filter(|poll| poll.get("status").and_then(Value::as_str) == Some(status))
        .cloned()
        .collect()
}

pub fn poll_results_csv(state: &Value, id: &str) -> String {
    let result = match poll_results(state, id) {
        Some(result) => result,
        None => return String::new(),
    };
    let mut out = csv_row(&[
        "poll_id".to_string(),
        "question".to_string(),
        "option".to_string(),
        "count".to_string(),
        "percent".to_string(),
    ]);
    let options: &[Value] = match result.get("options").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    for option in options {
        out.push_str(&csv_row(&[
            text_of(result.get("id")),
            text_of(result.get("question")),
            text_of(option.get("label")),
            text_of(option.get("count")),
            text_of(option.get("percent")),
        ]));
    }
    out
}

pub fn poll_responses_csv(state: &Value, id: &str, anonymise: Option<bool>) -> String {
    let poll = match poll_get(state, id) {
        Some(poll) => poll,
        None => return String::new(),
    };
    let strip = match anonymise {
        Some(value) => value,
        None => match state
            .get("options")
            .and_then(|opts| opts.get("anonymise"))
            .and_then(Value::as_bool)
        {
            Some(value) => value,
            None => true,
        },
    };
    let mut out = if strip {
        csv_row(&[
            "poll_id".to_string(),
            "pseudonym".to_string(),
            "value".to_string(),
            "ts".to_string(),
        ])
    } else {
        csv_row(&[
            "poll_id".to_string(),
            "viewer_id".to_string(),
            "value".to_string(),
            "ts".to_string(),
        ])
    };
    let responses: &[Value] = match poll.get("responses").and_then(Value::as_array) {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    for response in responses {
        let viewer = text_of(response.get("viewerId"));
        let shown = if strip { pseudonym(&viewer) } else { viewer };
        out.push_str(&csv_row(&[
            text_of(poll.get("id")),
            shown,
            text_of(response.get("value")),
            text_of(response.get("ts")),
        ]));
    }
    out
}
