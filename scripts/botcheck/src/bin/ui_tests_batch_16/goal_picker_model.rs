//! Model half of the Rust port of
//! botui/ui/suite/goals/tests/3218_goal_picker_test.js
//! (mirrors goals/modules/10_goal_picker_model.js).

use serde_json::{json, Value};

use super::common::js_encode_uri_component;

pub const TTL_MS: u64 = 60_000;
const MAX_TITLE: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub kind: String,
    pub id: String,
    pub app: String,
    pub value: String,
}

pub fn kind_app(kind: &str) -> Option<&'static str> {
    match kind {
        "contact" | "deal" | "lead" | "account" => Some("xrm"),
        "person" => Some("people"),
        "task" => Some("tasks"),
        "ticket" => Some("tickets"),
        "message" => Some("mail"),
        "event" => Some("calendar"),
        "document" => Some("docs"),
        "sheet" => Some("sheet"),
        "project" => Some("project"),
        "product" => Some("pos"),
        "branch" | "supplier" => Some("retail"),
        _ => None,
    }
}

fn alias(kind: &str) -> &str {
    match kind {
        "mail" => "message",
        "doc" | "docs" => "document",
        "calendar" => "event",
        "objective" => "goal",
        other => other,
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'@' | b'-')
        })
}

/// `<kind>:<id>` and `gb://<kind>/<id>` name the same activity.
pub fn parse_subject(raw: &str) -> Option<Subject> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    let (kind_raw, id) = if let Some(rest) = value.strip_prefix("gb://") {
        let slash = rest.find('/')?;
        if slash == 0 {
            return None;
        }
        (&rest[..slash], &rest[slash + 1..])
    } else {
        let colon = value.find(':')?;
        if colon == 0 {
            return None;
        }
        (&value[..colon], &value[colon + 1..])
    };
    let kind = alias(&kind_raw.to_lowercase()).to_string();
    let app = kind_app(&kind)?;
    if !valid_id(id) || id.contains("..") {
        return None;
    }
    Some(Subject {
        value: format!("{kind}:{id}"),
        kind,
        id: id.to_string(),
        app: app.to_string(),
    })
}

fn truthy_text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) if number.as_f64() != Some(0.0) => Some(number.to_string()),
        Value::Bool(true) => Some("true".to_string()),
        _ => None,
    }
}

fn goal_id(goal: &Value) -> Option<String> {
    truthy_text(goal.get("id"))
}

fn goal_title(goal: &Value) -> Option<String> {
    truthy_text(goal.get("title"))
}

/// Exactly what the server returned, then filtered locally.
pub fn filter_objectives(list: &[Value], query: &str) -> Vec<Value> {
    let items: Vec<Value> = list
        .iter()
        .filter(|goal| goal_id(goal).is_some() && goal_title(goal).is_some())
        .cloned()
        .collect();
    let term = query.trim().to_lowercase();
    if term.is_empty() {
        return items;
    }
    items
        .into_iter()
        .filter(|goal| {
            goal_title(goal)
                .map(|title| title.to_lowercase().contains(&term))
                .unwrap_or(false)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub id: String,
    pub title: String,
    pub link: String,
}

pub fn chip_model(goal: &Value) -> Chip {
    let id = goal_id(goal).unwrap_or_default();
    let title: String = goal_title(goal)
        .unwrap_or_default()
        .chars()
        .take(MAX_TITLE)
        .collect();
    Chip {
        link: format!("gb://goal/{id}"),
        id,
        title,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerState {
    pub goals: Vec<Value>,
    pub objectives: Vec<Value>,
    pub objectives_loaded: bool,
    pub query: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerModel {
    pub chips: Vec<Chip>,
    pub options: Vec<Chip>,
    pub empty: String,
    pub query: String,
}

pub fn picker_model(state: &PickerState) -> PickerModel {
    let mut seen: Vec<String> = Vec::new();
    let mut chips: Vec<Chip> = Vec::new();
    for goal in &state.goals {
        let chip = chip_model(goal);
        if chip.id.is_empty() || seen.contains(&chip.id) {
            continue;
        }
        seen.push(chip.id.clone());
        chips.push(chip);
    }
    let options: Vec<Chip> = filter_objectives(&state.objectives, &state.query)
        .iter()
        .map(chip_model)
        .collect();
    let empty = if state.objectives_loaded {
        if !state.objectives.is_empty() {
            if options.is_empty() {
                "no-match".to_string()
            } else {
                String::new()
            }
        } else {
            "no-goals".to_string()
        }
    } else {
        String::new()
    };
    PickerModel {
        chips,
        options,
        empty,
        query: state.query.clone(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RequestSpec {
    pub url: String,
    pub method: String,
    pub body: Option<Value>,
}

pub fn attach_request(subject: &str, objective_id: &str) -> RequestSpec {
    RequestSpec {
        url: "/api/goals/links".to_string(),
        method: "POST".to_string(),
        body: Some(json!({
            "subject": subject,
            "objective_id": objective_id
        })),
    }
}

pub fn detach_request(subject: &str, objective_id: &str) -> RequestSpec {
    RequestSpec {
        url: format!(
            "/api/goals/links?subject={}&objective_id={}",
            js_encode_uri_component(subject),
            js_encode_uri_component(objective_id)
        ),
        method: "DELETE".to_string(),
        body: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOAL_A: &str = r#"{"id":"11111111-1111-4111-8111-111111111111","title":"Grow ARR to 5M","visibility":"team"}"#;
    const GOAL_B: &str = r#"{"id":"22222222-2222-4222-8222-222222222222","title":"Hire two engineers","visibility":"organization"}"#;

    fn parse(text: &str) -> Value {
        match serde_json::from_str(text) {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "fixture JSON: {error}");
                Value::Null
            }
        }
    }

    #[test]
    fn subject_spellings_and_validation() {
        assert_eq!(
            parse_subject("gb://ticket/T-1"),
            parse_subject("ticket:T-1")
        );
        assert_eq!(
            parse_subject("ticket:T-1"),
            Some(Subject {
                kind: "ticket".to_string(),
                id: "T-1".to_string(),
                app: "tickets".to_string(),
                value: "ticket:T-1".to_string(),
            })
        );
        assert!(parse_subject("goal:abc").is_none());
        assert!(parse_subject("http://example.test/x").is_none());
        assert!(parse_subject("ticket:../etc").is_none());
        assert_eq!(
            parse_subject("mail:m-1").map(|subject| subject.kind),
            Some("message".to_string())
        );
    }

    #[test]
    fn filter_is_case_insensitive_and_drops_unaddressable_rows() {
        let a = parse(GOAL_A);
        let b = parse(GOAL_B);
        let items = vec![a.clone(), b.clone(), parse("{}"), parse(r#"{"id":"x"}"#)];
        assert_eq!(filter_objectives(&items, "").len(), 2);
        assert_eq!(filter_objectives(&items, "arr"), vec![a]);
        assert_eq!(filter_objectives(&items, "hire"), vec![b]);
        assert!(filter_objectives(&items, "zzz").is_empty());
    }

    #[test]
    fn picker_model_dedupes_chips_and_reports_empty_states() {
        let a = parse(GOAL_A);
        let b = parse(GOAL_B);
        let no_goals = PickerState {
            goals: Vec::new(),
            objectives: Vec::new(),
            objectives_loaded: true,
            query: String::new(),
        };
        assert_eq!(picker_model(&no_goals).empty, "no-goals");
        let no_match = PickerState {
            goals: vec![a.clone(), a.clone()],
            objectives: vec![a.clone(), b],
            objectives_loaded: true,
            query: "zzz".to_string(),
        };
        let model = picker_model(&no_match);
        assert_eq!(model.chips.len(), 1);
        assert_eq!(model.empty, "no-match");
    }
}
