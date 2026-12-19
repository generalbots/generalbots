use serde_json::{json, Value};

pub const GOALS_MODULES: &[&str] = &[
    "goals/modules/01_state_utils.js",
    "goals/modules/02_shell.js",
    "goals/modules/03_objectives.js",
    "goals/modules/04_runs.js",
    "goals/modules/05_crud.js",
    "goals/modules/06_boot.js",
];

#[derive(Clone, Debug, PartialEq)]
pub struct GoalRequest {
    pub url: String,
    pub method: String,
    pub body: Value,
}

#[derive(Clone, Debug, Default)]
pub struct GoalsFixture {
    pub calls: Vec<GoalRequest>,
}

impl GoalsFixture {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_key_result(&mut self, objective_id: &str, data: &Value) {
        self.calls.push(GoalRequest {
            url: format!("/api/goals/objectives/{objective_id}/key-results"),
            method: "POST".to_string(),
            body: data.clone(),
        });
    }

    pub fn last_post_key_result(&self) -> Option<&GoalRequest> {
        let mut found: Option<&GoalRequest> = None;
        for request in &self.calls {
            if request.method == "POST" && request.url.ends_with("/key-results") {
                found = Some(request);
            }
        }
        found
    }
}

pub fn goals_stub_payload(url: &str) -> Value {
    if url.ends_with("/dashboard") {
        json!({
            "total_objectives": 0,
            "total_key_results": 0,
            "average_progress": 0,
            "at_risk_objectives": 0,
        })
    } else {
        json!([])
    }
}

pub fn humanize(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(other) => other.to_string(),
    }
}

pub fn humanize_or(value: Option<&Value>, fallback: &str) -> String {
    let text = humanize(value);
    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

pub fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn number_or(value: Option<&Value>, fallback: f64) -> f64 {
    match value.and_then(Value::as_f64) {
        Some(number) => {
            if number == 0.0 {
                fallback
            } else {
                number
            }
        }
        None => fallback,
    }
}

pub fn render_key_results(key_results: &[Value]) -> String {
    if key_results.is_empty() {
        return "<p class=\"empty-message\">No key results defined</p>".to_string();
    }
    let mut html = String::new();
    for kr in key_results {
        let id = humanize(kr.get("id"));
        let title = humanize(kr.get("title"));
        let current_text = humanize_or(kr.get("current_value"), "0");
        let target_text = humanize_or(kr.get("target_value"), "100");
        let unit = match kr.get("unit").and_then(Value::as_str) {
            Some(unit) if !unit.is_empty() => format!(" {unit}"),
            _ => String::new(),
        };
        let current = number_or(kr.get("current_value"), 0.0);
        let target = number_or(kr.get("target_value"), 100.0);
        let ratio = current / target;
        let width = ratio * 100.0;
        let rounded = (width).round() as i64;
        html.push_str(&format!(
            "<div class=\"key-result-item\" role=\"listitem\" data-kr-id=\"{}\" aria-selected=\"false\" tabindex=\"0\">\
             <div class=\"kr-header\"><span class=\"kr-title\">{}</span>\
             <span class=\"kr-progress\">{} / {}{}</span></div>\
             <div class=\"progress-bar small\" role=\"progressbar\" aria-valuemin=\"0\" aria-valuemax=\"100\" aria-valuenow=\"{}\">\
             <div class=\"progress-fill\" style=\"width: {}%\"></div></div></div>",
            escape_html(&id),
            escape_html(&title),
            escape_html(&current_text),
            escape_html(&target_text),
            escape_html(&unit),
            rounded,
            width,
        ));
    }
    html
}
