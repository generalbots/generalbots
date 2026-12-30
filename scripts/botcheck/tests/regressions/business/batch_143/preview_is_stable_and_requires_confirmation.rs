use serde_json::{json, Map, Value};

fn field_str<'a>(value: &'a Value, key: &str) -> &'a str {
    match value.get(key) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    }
}

fn trim_field(value: &Value, key: &str) -> String {
    field_str(value, key).trim().to_string()
}

fn value_to_f64(value: Option<&Value>, default: f64) -> f64 {
    match value {
        Some(Value::Number(number)) => match number.as_f64() {
            Some(number) if number.is_finite() => number,
            _ => f64::NAN,
        },
        Some(Value::String(text)) => {
            if text.trim().is_empty() {
                0.0
            } else {
                match text.trim().parse::<f64>() {
                    Ok(number) if number.is_finite() => number,
                    _ => f64::NAN,
                }
            }
        }
        Some(Value::Bool(flag)) => {
            if *flag {
                1.0
            } else {
                0.0
            }
        }
        Some(Value::Null) => 0.0,
        Some(_) => f64::NAN,
        None => default,
    }
}

fn json_number(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 {
        json!(value as i64)
    } else {
        match serde_json::Number::from_f64(value) {
            Some(number) => Value::Number(number),
            None => Value::Null,
        }
    }
}

fn js_number_text(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn display_number(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "—".to_string(),
        Some(Value::String(text)) if text.is_empty() => "—".to_string(),
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) if value.is_finite() => {
                let rounded = (value * 100.0).round() / 100.0;
                js_number_text(rounded)
            }
            _ => number.to_string(),
        },
        Some(Value::String(text)) => match text.parse::<f64>() {
            Ok(value) if value.is_finite() => js_number_text(value),
            _ => text.clone(),
        },
        Some(other) => other.to_string(),
    }
}

fn join_part(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(_) => String::new(),
    }
}

fn base36(mut value: u32) -> String {
    if value == 0 {
        return "0".to_string();
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while value > 0 {
        let index = (value % 36) as usize;
        out.push(digits[index]);
        value /= 36;
    }
    out.reverse();
    match String::from_utf8(out) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

fn stable_hash(seed: u32, source: &str) -> String {
    let mut value = seed;
    for unit in source.encode_utf16() {
        value ^= u32::from(unit);
        value = value.wrapping_mul(16_777_619);
    }
    base36(value)
}

fn stable_key(key_result_id: &str, draft: &Value) -> String {
    let source = format!(
        "{}|{}|{}|{}|{}|{}",
        key_result_id,
        join_part(draft.get("assignee_id")),
        join_part(draft.get("due_date")),
        join_part(draft.get("action")),
        join_part(draft.get("expected_value")),
        join_part(draft.get("expected_change"))
    );
    format!(
        "followup-{}{}",
        stable_hash(2_166_136_261, &source),
        stable_hash(374_761_393, &source)
    )
}

fn string_id(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

fn build_assignment_preview(context: &Value, draft: &Value, keep_key: Option<&str>) -> Value {
    let kr = match context.get("key_result") {
        Some(value) => value.clone(),
        None => json!({}),
    };
    let default_expected = value_to_f64(kr.get("target"), f64::NAN);
    let expected = match draft.get("expected_value") {
        None | Some(Value::Null) => default_expected,
        Some(Value::String(text)) if text.is_empty() => default_expected,
        Some(value) => value_to_f64(Some(value), f64::NAN),
    };
    let baseline = value_to_f64(kr.get("baseline"), f64::NAN);
    let current = value_to_f64(kr.get("current"), f64::NAN);
    let direction = if expected >= baseline { "increase" } else { "decrease" };
    let title = trim_field(draft, "action");
    let expected_change = trim_field(draft, "expected_change");
    let evidence_note = trim_field(draft, "evidence_note");
    let due_date = match draft.get("due_date") {
        Some(Value::String(text)) if !text.is_empty() => Value::String(text.clone()),
        Some(value) if !value.is_null() && value != &json!("") => value.clone(),
        _ => Value::Null,
    };
    let idempotency_key = match keep_key {
        Some(key) if !key.is_empty() => key.to_string(),
        _ => stable_key(field_str(&kr, "id"), draft),
    };
    let mode = match draft.get("mode") {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        _ => "task".to_string(),
    };
    let assignee_id = match draft.get("assignee_id") {
        Some(value) => value.clone(),
        None => Value::Null,
    };
    let mut payload = Map::new();
    payload.insert("title".to_string(), Value::String(title.clone()));
    payload.insert("action".to_string(), Value::String(title.clone()));
    payload.insert("assignee_id".to_string(), assignee_id.clone());
    payload.insert("due_date".to_string(), due_date.clone());
    payload.insert("expected_value".to_string(), json_number(expected));
    payload.insert("expected_change".to_string(), Value::String(expected_change.clone()));
    payload.insert("evidence_note".to_string(), Value::String(evidence_note));
    payload.insert("idempotency_key".to_string(), Value::String(idempotency_key));
    payload.insert("mode".to_string(), Value::String(mode.clone()));
    payload.insert("confirmed".to_string(), Value::Bool(false));

    let assignee_id_text = string_id(&assignee_id);
    let assignee = match context.get("assignees") {
        Some(Value::Array(entries)) => entries
            .iter()
            .find(|entry| match entry.get("id") {
                Some(value) => string_id(value) == assignee_id_text,
                None => false,
            })
            .cloned(),
        _ => None,
    };
    let expected_json = json_number(expected);
    let expected_change_text = if expected_change.is_empty() {
        format!(
            "Reach {} {}",
            display_number(Some(&expected_json)),
            field_str(&kr, "unit")
        )
    } else {
        expected_change
    };
    let mut evidence = Map::new();
    for key in [
        "current",
        "target",
        "baseline",
        "last_evidence_at",
        "last_evidence_source",
        "trend",
    ] {
        evidence.insert(
            key.to_string(),
            match kr.get(key) {
                Some(value) => value.clone(),
                None => Value::Null,
            },
        );
    }
    let mut summary = Map::new();
    summary.insert(
        "title".to_string(),
        Value::String(if title.is_empty() {
            "Recover key result".to_string()
        } else {
            title
        }),
    );
    summary.insert(
        "assignee".to_string(),
        match assignee {
            Some(value) => value,
            None => Value::Null,
        },
    );
    summary.insert("expected_value".to_string(), expected_json);
    summary.insert(
        "expected_delta".to_string(),
        json_number(expected - current),
    );
    summary.insert("direction".to_string(), Value::String(direction.to_string()));
    summary.insert(
        "expected_change".to_string(),
        Value::String(expected_change_text),
    );
    summary.insert("due_date".to_string(), due_date);
    summary.insert("supporting_evidence".to_string(), Value::Object(evidence));
    summary.insert("requires_preview".to_string(), Value::Bool(true));
    summary.insert(
        "requires_approval".to_string(),
        Value::Bool(mode != "task"),
    );
    let mut preview = Map::new();
    preview.insert("payload".to_string(), Value::Object(payload));
    preview.insert("summary".to_string(), Value::Object(summary));
    Value::Object(preview)
}

fn verification_label(verification: &Value) -> String {
    let status = field_str(verification, "status");
    let observed = display_number(verification.get("observed_value"));
    let expected = display_number(verification.get("expected_value"));
    match status {
        "verified" => format!(
            "Verified by a trusted reading of {} on {}",
            observed,
            field_str(verification, "verified_at")
        ),
        "not_verified" => format!(
            "A trusted reading of {} did not reach the expected {}",
            observed, expected
        ),
        "pending_reading" => format!(
            "Waiting for a subsequent trusted reading; expected {}",
            expected
        ),
        "unverifiable" => "This follow-up has no measurable target to verify.".to_string(),
        _ => "In progress — completing the task alone does not verify impact".to_string(),
    }
}

#[test]
fn issue_4222_preview_is_stable_and_requires_confirmation() {
    let context = json!({
        "key_result": {
            "id": "kr-1",
            "title": "Stock cover",
            "unit": "days",
            "baseline": 45,
            "current": 45,
            "target": 30,
            "last_evidence_at": "2026-12-10T10:00:00Z",
            "last_evidence_source": "auto",
            "trend": 0
        },
        "assignees": [{"id": "user-2", "name": "Grace"}]
    });
    let draft = json!({
        "action": "Reduce stock cover",
        "assignee_id": "user-2",
        "due_date": "2026-12-20",
        "expected_value": "30"
    });
    let first_preview = build_assignment_preview(&context, &draft, None);
    assert_eq!(
        first_preview["payload"]["confirmed"],
        json!(false),
        "preview is not yet confirmed"
    );
    assert_eq!(
        first_preview["payload"]["expected_value"],
        json!(30),
        "expected measurable value is carried into the preview"
    );
    assert_eq!(
        first_preview["summary"]["direction"],
        json!("decrease"),
        "a lower target keeps its direction"
    );
    let first_key = match first_preview
        .get("payload")
        .and_then(|payload| payload.get("idempotency_key"))
        .and_then(Value::as_str)
    {
        Some(key) => key.to_string(),
        None => String::new(),
    };
    let retry_preview = build_assignment_preview(&context, &draft, Some(&first_key));
    assert_eq!(
        retry_preview["payload"]["idempotency_key"].as_str(),
        first_preview["payload"]["idempotency_key"].as_str(),
        "a retry reuses the same idempotency key"
    );

    let verified = verification_label(&json!({
        "status": "verified",
        "observed_value": 30,
        "verified_at": "2026-12-12T10:00:00Z"
    }));
    assert!(
        verified.starts_with("Verified"),
        "a verified outcome names the trusted reading"
    );
    let pending = verification_label(&json!({
        "status": "pending_reading",
        "expected_value": 30
    }));
    assert!(
        pending.contains("trusted reading"),
        "a pending reading is not announced as verified"
    );
}
