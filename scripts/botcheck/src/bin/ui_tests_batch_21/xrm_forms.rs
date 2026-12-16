//! Port of botui/ui/suite/tests/issue_3327_offline.js
#![cfg(test)]

use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Step {
    pub op: String,
    pub selector: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct SubmitPlan {
    pub allowed: bool,
    pub requires_confirmation: bool,
    pub mode: String,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub run_id: String,
    pub url: String,
    pub auto_submit: bool,
    pub steps: Vec<Step>,
    pub submit: SubmitPlan,
    pub submit_selector: Option<String>,
}

impl Plan {
    fn to_json(&self) -> Value {
        json!({
            "run_id": &self.run_id,
            "url": &self.url,
            "auto_submit": self.auto_submit,
            "steps": self.steps.iter().map(|s| json!({ "op": &s.op, "selector": &s.selector, "text": &s.text })).collect::<Vec<_>>(),
            "submit": {
                "allowed": self.submit.allowed,
                "requires_confirmation": self.submit.requires_confirmation,
                "mode": &self.submit.mode,
                "reasons": &self.submit.reasons,
            },
            "submit_selector": &self.submit_selector,
        })
    }

    fn from_json(value: &Value) -> Self {
        let steps = value["steps"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|s| Step {
                        op: s["op"].as_str().unwrap_or("").to_string(),
                        selector: s["selector"].as_str().unwrap_or("").to_string(),
                        text: s["text"].as_str().unwrap_or("").to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let submit = &value["submit"];
        let reasons = submit["reasons"]
            .as_array()
            .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        Self {
            run_id: value["run_id"].as_str().unwrap_or("").to_string(),
            url: value["url"].as_str().unwrap_or("").to_string(),
            auto_submit: value["auto_submit"].as_bool().unwrap_or(false),
            steps,
            submit: SubmitPlan {
                allowed: submit["allowed"].as_bool().unwrap_or(false),
                requires_confirmation: submit["requires_confirmation"].as_bool().unwrap_or(false),
                mode: submit["mode"].as_str().unwrap_or("").to_string(),
                reasons,
            },
            submit_selector: value["submit_selector"].as_str().map(str::to_string),
        }
    }
}

#[derive(Clone, Debug)]
pub struct TaskPayload {
    pub run_id: String,
    pub url: String,
    pub field_map: Value,
    pub screenshot_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub id: String,
    pub browser_session_id: Option<String>,
    pub payload: TaskPayload,
}

fn task() -> Task {
    Task {
        id: "task-1".to_string(),
        browser_session_id: Some("session-1".to_string()),
        payload: TaskPayload {
            run_id: "run-1".to_string(),
            url: "https://apply.example.com/form".to_string(),
            field_map: json!({ "fields": [] }),
            screenshot_url: None,
        },
    }
}

fn plan() -> Plan {
    Plan {
        run_id: "run-1".to_string(),
        url: "https://apply.example.com/form".to_string(),
        auto_submit: false,
        steps: vec![Step {
            op: "fill".to_string(),
            selector: "#email".to_string(),
            text: "user@example.com".to_string(),
        }],
        submit: SubmitPlan {
            allowed: true,
            requires_confirmation: true,
            mode: "confirmed".to_string(),
            reasons: Vec::new(),
        },
        submit_selector: Some("#send".to_string()),
    }
}

#[derive(Clone, Debug)]
pub struct Call {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<Value>,
}

#[derive(Clone, Debug, Default)]
struct ExecOptions {
    submit: bool,
    session_id: Option<String>,
    capability: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct ExecResult {
    submitted: bool,
    cancelled: bool,
}

struct Harness {
    plan: Plan,
    confirm_answer: bool,
    calls: Vec<Call>,
    session: BTreeMap<String, String>,
}

impl Harness {
    fn new(plan: Plan, confirm_answer: bool) -> Self {
        Self {
            plan,
            confirm_answer,
            calls: Vec::new(),
            session: BTreeMap::new(),
        }
    }

    fn confirm(&mut self, _message: &str) -> bool {
        self.calls.push(Call {
            url: "confirm-dialog".to_string(),
            method: "UI".to_string(),
            headers: BTreeMap::new(),
            body: None,
        });
        self.confirm_answer
    }

    fn fetch(&mut self, url: &str, method: &str, mut headers: BTreeMap<String, String>, body: Option<Value>) -> Value {
        headers
            .entry("Content-Type".to_string())
            .or_insert_with(|| "application/json".to_string());
        self.calls.push(Call {
            url: url.to_string(),
            method: method.to_string(),
            headers,
            body: body.clone(),
        });
        match url {
            "/api/xrm/forms/runs/run-1/execute" => self.plan.to_json(),
            "/api/browser/session/session-1/fill" => json!({ "status": "filled" }),
            "/api/browser/session/session-1/click" => json!({ "status": "clicked" }),
            "/api/xrm/forms/runs/run-1/confirm" => json!({ "status": "submitted", "submitted": true }),
            _ => json!({ "error": "not found" }),
        }
    }

    fn capability_for(&self, session_id: &str) -> String {
        self.session
            .get(&format!("xrm-browser-capability:{session_id}"))
            .cloned()
            .unwrap_or_default()
    }

    fn apply_step(&mut self, session_id: &str, capability: &str, step: &Step) -> Result<(), String> {
        if step.op != "fill" || step.selector.is_empty() {
            return Ok(());
        }
        let mut headers = BTreeMap::new();
        if !capability.is_empty() {
            headers.insert("X-Browser-Capability".to_string(), capability.to_string());
        }
        let url = format!("/api/browser/session/{}/fill", encode_component(session_id));
        let _ = self.fetch(
            &url,
            "POST",
            headers,
            Some(json!({ "selector": step.selector, "text": step.text })),
        );
        Ok(())
    }

    fn click_submit(&mut self, session_id: &str, capability: &str, selector: &str) -> Result<(), String> {
        let mut headers = BTreeMap::new();
        if !capability.is_empty() {
            headers.insert("X-Browser-Capability".to_string(), capability.to_string());
        }
        let url = format!("/api/browser/session/{}/click", encode_component(session_id));
        let _ = self.fetch(
            &url,
            "POST",
            headers,
            Some(json!({ "selector": selector })),
        );
        Ok(())
    }

    fn record_run_outcome(&mut self, task: &Task, submitted: bool, extra: Value) -> Result<Value, String> {
        let run_id = task.payload.run_id.as_str();
        if run_id.is_empty() {
            return Err("This task has no fill run".to_string());
        }
        let mut evidence = json!({
            "url": &task.payload.url,
            "browser_session_id": &task.browser_session_id,
            "screenshot_url": &task.payload.screenshot_url,
            "confirmed_in": "browser",
        });
        if let (Some(target), Some(extra_obj)) = (evidence.as_object_mut(), extra.as_object()) {
            for (key, value) in extra_obj {
                target.insert(key.clone(), value.clone());
            }
        }
        let url = format!("/api/xrm/forms/runs/{}/confirm", encode_component(run_id));
        Ok(self.fetch(
            &url,
            "POST",
            BTreeMap::new(),
            Some(json!({
                "submitted": submitted,
                "field_map": &task.payload.field_map,
                "evidence": evidence,
            })),
        ))
    }

    fn execute_run(&mut self, task: &Task, opts: &ExecOptions) -> Result<ExecResult, String> {
        let run_id = task.payload.run_id.as_str();
        let session_id = opts
            .session_id
            .clone()
            .or_else(|| task.browser_session_id.clone())
            .unwrap_or_default();
        if run_id.is_empty() {
            return Err("This task has no fill run".to_string());
        }
        if session_id.is_empty() {
            return Err("Open the form in the Browser first".to_string());
        }
        let raw_plan = self.fetch(
            &format!("/api/xrm/forms/runs/{}/execute", encode_component(run_id)),
            "POST",
            BTreeMap::new(),
            None,
        );
        let plan = Plan::from_json(&raw_plan);
        let capability = opts.capability.clone().unwrap_or_default();
        for step in &plan.steps {
            self.apply_step(&session_id, &capability, step)?;
        }
        if !opts.submit {
            return Ok(ExecResult { submitted: false, cancelled: false });
        }
        if !plan.submit.allowed {
            let reasons = plan.submit.reasons.join("; ");
            let message = if reasons.is_empty() {
                "This form is not ready to submit".to_string()
            } else {
                format!("This form is not ready to submit: {reasons}")
            };
            return Err(message);
        }
        if !self.confirm("Fill the page and submit it in the Browser? Check consent first.") {
            return Ok(ExecResult { submitted: false, cancelled: true });
        }
        let selector = match plan.submit_selector.clone() {
            Some(s) if !s.is_empty() => s,
            _ => return Err("Could not find the submit button".to_string()),
        };
        self.click_submit(&session_id, &capability, &selector)?;
        let _ = self.record_run_outcome(
            task,
            true,
            json!({ "submitted_in": "browser", "submit_selector": selector }),
        )?;
        Ok(ExecResult { submitted: true, cancelled: false })
    }

    fn submit_run(&mut self, task: &Task) -> Result<ExecResult, String> {
        let session_id = task.browser_session_id.clone().unwrap_or_default();
        let capability = self.capability_for(&session_id);
        self.execute_run(
            task,
            &ExecOptions {
                submit: true,
                session_id: None,
                capability: if capability.is_empty() { None } else { Some(capability) },
            },
        )
    }

    fn confirm_run(&mut self, task: &Task, submitted: bool) -> Result<Option<Value>, String> {
        let message = if submitted {
            "Mark this form as submitted?"
        } else {
            "Mark this form as not submitted?"
        };
        if !self.confirm(message) {
            return Ok(None);
        }
        self.record_run_outcome(task, submitted, json!({})).map(Some)
    }
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}


#[cfg(test)]
#[path = "xrm_forms_tests.rs"]
mod tests;
