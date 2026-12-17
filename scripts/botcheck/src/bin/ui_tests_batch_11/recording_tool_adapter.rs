use std::collections::HashMap;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Proposed,
    Approved,
    Completed,
    Declined,
    Expired,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Proposed => "proposed",
            Status::Approved => "approved",
            Status::Completed => "completed",
            Status::Declined => "declined",
            Status::Expired => "expired",
        }
    }
}

pub struct AdapterOptions {
    pub now: Option<Rc<dyn Fn() -> f64>>,
    pub ttl_ms: Option<f64>,
}

impl Default for AdapterOptions {
    fn default() -> Self {
        Self {
            now: None,
            ttl_ms: None,
        }
    }
}

#[derive(Clone)]
struct Record {
    id: String,
    status: Status,
    action: String,
    target: Value,
    actor: Option<String>,
    approved_target: Option<Value>,
    approved_actor: Option<String>,
    correlation_id: String,
    expires_at: f64,
    review_required: bool,
}

pub struct RecordingToolAdapter {
    clock: Rc<dyn Fn() -> f64>,
    default_ttl: f64,
    sequence: u64,
    records: HashMap<String, Record>,
    executions: Vec<Value>,
    audit: Vec<Value>,
}

fn default_clock() -> f64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_millis() as f64,
        Err(_) => 0.0,
    }
}

fn error(reason: &str) -> Value {
    json!({"ok": false, "reason": reason})
}

fn canonical(value: Option<&Value>) -> String {
    match value {
        None => "null".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Bool(flag)) => {
            if *flag {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string()),
        Some(Value::Array(items)) => {
            let parts: Vec<String> = items.iter().map(|item| canonical(Some(item))).collect();
            format!("[{}]", parts.join(","))
        }
        Some(Value::Object(map)) => canonical_object(map),
    }
}

fn canonical_object(map: &Map<String, Value>) -> String {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    let parts: Vec<String> = keys
        .into_iter()
        .map(|key| {
            let encoded = serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_string());
            format!("{}:{}", encoded, canonical(map.get(key)))
        })
        .collect();
    format!("{{{}}}", parts.join(","))
}

fn finite_ttl(value: Option<&Value>, fallback: f64) -> f64 {
    match value.and_then(Value::as_f64) {
        Some(number) if number.is_finite() => number,
        _ => fallback,
    }
}

fn normalize_actor(actor: Option<&str>) -> Option<&str> {
    actor.filter(|value| !value.is_empty())
}

impl RecordingToolAdapter {
    pub fn new(options: AdapterOptions) -> Self {
        let clock: Rc<dyn Fn() -> f64> = match options.now {
            Some(now) => now,
            None => {
                let fallback: Rc<dyn Fn() -> f64> = Rc::new(default_clock);
                fallback
            }
        };
        let default_ttl = match options.ttl_ms {
            Some(value) if value.is_finite() => value,
            _ => 60_000.0,
        };
        Self {
            clock,
            default_ttl,
            sequence: 0,
            records: HashMap::new(),
            executions: Vec::new(),
            audit: Vec::new(),
        }
    }

    fn now(&self) -> f64 {
        (self.clock)()
    }

    fn push_audit(&mut self, record: &Record, status: Status, actor: Option<&str>) {
        let actor_value = match normalize_actor(actor) {
            Some(value) => Value::String(value.to_string()),
            None => Value::Null,
        };
        self.audit.push(json!({
            "id": record.id,
            "status": status.as_str(),
            "actor": actor_value,
            "correlationId": record.correlation_id,
        }));
    }

    fn snapshot(record: &Record) -> Value {
        json!({
            "id": record.id,
            "status": record.status.as_str(),
            "action": record.action,
            "target": record.target,
            "actor": record.actor,
            "approvedTarget": record.approved_target,
            "approvedActor": record.approved_actor,
            "correlationId": record.correlation_id,
            "expiresAt": record.expires_at,
            "reviewRequired": record.review_required,
        })
    }

    fn refresh(&mut self, id: &str) {
        let now = self.now();
        let expired = match self.records.get_mut(id) {
            Some(record) => {
                if (record.status == Status::Proposed || record.status == Status::Approved)
                    && now >= record.expires_at
                {
                    record.status = Status::Expired;
                    record.review_required = false;
                    true
                } else {
                    false
                }
            }
            None => false,
        };
        if expired {
            let snapshot = match self.records.get(id) {
                Some(record) => record.clone(),
                None => return,
            };
            self.push_audit(&snapshot, Status::Expired, None);
        }
    }

    fn find(&mut self, id: &str) -> Option<Record> {
        if !self.records.contains_key(id) {
            return None;
        }
        self.refresh(id);
        self.records.get(id).cloned()
    }

    fn snapshot_by_id(&self, id: &str) -> Value {
        match self.records.get(id) {
            Some(record) => Self::snapshot(record),
            None => Value::Null,
        }
    }

    fn proposal_snapshot(record: &Record) -> Value {
        Self::snapshot(record)
    }

    pub fn propose(&mut self, input: Option<&Value>) -> Value {
        let empty = json!({});
        let proposal = match input {
            Some(value) if value.is_object() => value,
            _ => &empty,
        };
        let action = match proposal.get("action").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value,
            _ => return error("action_required"),
        };
        let target = match proposal.get("target") {
            Some(Value::Null) | None => return error("target_required"),
            Some(value) => value.clone(),
        };
        let correlation = match proposal.get("correlationId").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value,
            _ => return error("correlation_required"),
        };
        self.sequence += 1;
        let record = Record {
            id: format!("proposal-{}", self.sequence),
            status: Status::Proposed,
            action: action.to_string(),
            target,
            actor: proposal
                .get("actor")
                .and_then(Value::as_str)
                .map(str::to_string),
            approved_target: None,
            approved_actor: None,
            correlation_id: correlation.to_string(),
            expires_at: self.now()
                + finite_ttl(proposal.get("ttlMs"), self.default_ttl),
            review_required: false,
        };
        let audit_record = record.clone();
        let result = json!({"ok": true, "proposal": Self::snapshot(&record)});
        self.records.insert(record.id.clone(), record);
        self.push_audit(&audit_record, Status::Proposed, audit_record.actor.as_deref());
        result
    }

    pub fn approve(&mut self, id: &str, decision: Option<&Value>) -> Value {
        let empty = json!({});
        let input = match decision {
            Some(value) if value.is_object() => value,
            _ => &empty,
        };
        let record = match self.find(id) {
            Some(record) => record,
            None => return error("unknown"),
        };
        match record.status {
            Status::Completed => return error("already_completed"),
            Status::Declined => return error("declined"),
            Status::Expired => return error("expired"),
            Status::Approved => return error("already_approved"),
            Status::Proposed => {}
        }
        if let Some(input_target) = input.get("target") {
            if canonical(Some(input_target)) != canonical(Some(&record.target)) {
                if let Some(stored) = self.records.get_mut(id) {
                    stored.review_required = true;
                }
                return json!({
                    "ok": false,
                    "reason": "target_changed",
                    "requiresReview": true,
                    "proposal": self.snapshot_by_id(id),
                });
            }
        }
        let actor = match input.get("actor").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => return error("actor_required"),
        };
        let approved_target = match input.get("target") {
            Some(value) => value.clone(),
            None => record.target.clone(),
        };
        let updated = {
            let stored = match self.records.get_mut(id) {
                Some(stored) => stored,
                None => return error("unknown"),
            };
            stored.status = Status::Approved;
            stored.approved_target = Some(approved_target);
            stored.approved_actor = Some(actor.clone());
            stored.review_required = false;
            stored.clone()
        };
        self.push_audit(&updated, Status::Approved, Some(actor.as_str()));
        json!({"ok": true, "proposal": Self::snapshot(&updated)})
    }

    pub fn decline(&mut self, id: &str, actor: Option<&str>) -> Value {
        let record = match self.find(id) {
            Some(record) => record,
            None => return error("unknown"),
        };
        match record.status {
            Status::Completed => return error("already_completed"),
            Status::Declined => {
                return json!({"ok": true, "proposal": Self::proposal_snapshot(&record)});
            }
            Status::Expired => return error("expired"),
            Status::Proposed | Status::Approved => {}
        }
        let updated = {
            let stored = match self.records.get_mut(id) {
                Some(stored) => stored,
                None => return error("unknown"),
            };
            stored.status = Status::Declined;
            stored.review_required = false;
            stored.clone()
        };
        self.push_audit(&updated, Status::Declined, actor);
        json!({"ok": true, "proposal": Self::snapshot(&updated)})
    }

    pub fn expire(&mut self, id: &str) -> Value {
        let record = match self.find(id) {
            Some(record) => record,
            None => return error("unknown"),
        };
        if record.status == Status::Proposed || record.status == Status::Approved {
            let updated = {
                let stored = match self.records.get_mut(id) {
                    Some(stored) => stored,
                    None => return error("unknown"),
                };
                stored.status = Status::Expired;
                stored.review_required = false;
                stored.clone()
            };
            self.push_audit(&updated, Status::Expired, None);
            return json!({"ok": true, "proposal": Self::snapshot(&updated)});
        }
        json!({"ok": true, "proposal": Self::proposal_snapshot(&record)})
    }

    pub fn execute(&mut self, id: &str, input: Option<&Value>) -> Value {
        let empty = json!({});
        let request = match input {
            Some(value) if value.is_object() => value,
            _ => &empty,
        };
        let record = match self.find(id) {
            Some(record) => record,
            None => return error("unknown"),
        };
        match record.status {
            Status::Completed => return error("already_completed"),
            Status::Declined => return error("declined"),
            Status::Expired => return error("expired"),
            Status::Approved => {}
            Status::Proposed => return error("not_approved"),
        }
        if let Some(request_target) = request.get("target") {
            if canonical(Some(request_target)) != canonical(record.approved_target.as_ref()) {
                if let Some(stored) = self.records.get_mut(id) {
                    stored.review_required = true;
                }
                return json!({
                    "ok": false,
                    "reason": "target_changed",
                    "requiresReview": true,
                    "proposal": self.snapshot_by_id(id),
                });
            }
        }
        if let Some(request_actor) = request.get("actor") {
            let approved_actor = record
                .approved_actor
                .as_ref()
                .map(|value| Value::String(value.clone()))
                .unwrap_or(Value::Null);
            if request_actor != &approved_actor {
                return error("actor_mismatch");
            }
        }
        let actor = record.approved_actor.clone();
        let execution = json!({
            "id": record.id,
            "action": record.action,
            "target": record.approved_target,
            "actor": actor,
            "correlationId": record.correlation_id,
            "executedAt": self.now(),
        });
        let updated = {
            let stored = match self.records.get_mut(id) {
                Some(stored) => stored,
                None => return error("unknown"),
            };
            stored.status = Status::Completed;
            stored.review_required = false;
            stored.clone()
        };
        self.executions.push(execution.clone());
        self.push_audit(&updated, Status::Completed, actor.as_deref());
        json!({"ok": true, "status": "completed", "execution": execution})
    }

    pub fn get(&mut self, id: &str) -> Value {
        match self.find(id) {
            Some(record) => Self::snapshot(&record),
            None => Value::Null,
        }
    }

    pub fn get_audit(&self) -> Vec<Value> {
        self.audit.clone()
    }

    pub fn get_executions(&self) -> Vec<Value> {
        self.executions.clone()
    }
}

#[cfg(test)]
#[path = "recording_tool_adapter_tests.rs"]
mod tests;
