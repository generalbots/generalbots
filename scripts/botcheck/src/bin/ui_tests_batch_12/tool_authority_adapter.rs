use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub const STATUS_PROPOSED: &str = "proposed";
pub const STATUS_APPROVED: &str = "approved";
pub const STATUS_COMPLETED: &str = "completed";
pub const STATUS_DECLINED: &str = "declined";
pub const STATUS_EXPIRED: &str = "expired";

pub(super) fn canonical(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            let parts: Vec<String> = sorted
                .into_iter()
                .map(|(k, v)| format!("{}:{}", json_string(k), canonical(v)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => json_string(s),
    }
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

#[derive(Clone)]
struct Record {
    id: String,
    status: String,
    action: String,
    target: Value,
    actor: Option<String>,
    approved_target: Option<Value>,
    approved_actor: Option<String>,
    correlation_id: String,
    expires_at: i64,
    review_required: bool,
}

#[derive(Clone)]
pub struct AuditEntry {
    pub id: String,
    pub status: String,
    pub actor: Option<String>,
    pub correlation_id: String,
}

pub struct ProposeInput {
    pub action: Option<String>,
    pub target: Option<Value>,
    pub actor: Option<String>,
    pub correlation_id: Option<String>,
    pub ttl_ms: Option<i64>,
}

#[derive(Default)]
pub struct OperationResult {
    pub ok: bool,
    pub reason: Option<String>,
    pub proposal: Option<Value>,
    pub requires_review: bool,
    pub status: Option<String>,
    pub execution: Option<Value>,
}

pub struct RecordingToolAdapter {
    pub clock: i64,
    default_ttl: i64,
    sequence: u64,
    records: HashMap<String, Record>,
    executions: Vec<Value>,
    audit: Vec<AuditEntry>,
}

impl RecordingToolAdapter {
    pub fn new(clock: i64, default_ttl: i64) -> Self {
        Self {
            clock,
            default_ttl,
            sequence: 0,
            records: HashMap::new(),
            executions: Vec::new(),
            audit: Vec::new(),
        }
    }

    fn record_status(&mut self, record: &Record, status: &str, actor: Option<String>) {
        self.audit.push(AuditEntry {
            id: record.id.clone(),
            status: status.to_string(),
            actor,
            correlation_id: record.correlation_id.clone(),
        });
    }

    fn snapshot(record: &Record) -> Value {
        json!({
            "id": record.id.clone(),
            "status": record.status.clone(),
            "action": record.action.clone(),
            "target": record.target.clone(),
            "actor": record.actor.clone(),
            "approvedTarget": record.approved_target.clone(),
            "approvedActor": record.approved_actor.clone(),
            "correlationId": record.correlation_id.clone(),
            "expiresAt": record.expires_at,
            "reviewRequired": record.review_required,
        })
    }

    fn find(&mut self, id: &str) -> Option<Record> {
        let mut record = self.records.get(id)?.clone();
        if (record.status == STATUS_PROPOSED || record.status == STATUS_APPROVED)
            && self.clock >= record.expires_at
        {
            record.status = STATUS_EXPIRED.to_string();
            record.review_required = false;
            if let Some(stored) = self.records.get_mut(id) {
                stored.status = STATUS_EXPIRED.to_string();
                stored.review_required = false;
            }
            self.record_status(&record, STATUS_EXPIRED, None);
        }
        Some(record)
    }

    fn store(&mut self, record: Record) {
        self.records.insert(record.id.clone(), record);
    }

    pub fn propose(&mut self, input: ProposeInput) -> OperationResult {
        let Some(action) = input.action.filter(|s| !s.is_empty()) else {
            return OperationResult {
                reason: Some("action_required".to_string()),
                ..Default::default()
            };
        };
        let Some(target) = input.target.filter(|v| !v.is_null()) else {
            return OperationResult {
                reason: Some("target_required".to_string()),
                ..Default::default()
            };
        };
        let Some(correlation_id) = input.correlation_id.filter(|s| !s.is_empty()) else {
            return OperationResult {
                reason: Some("correlation_required".to_string()),
                ..Default::default()
            };
        };
        self.sequence += 1;
        let ttl = input.ttl_ms.unwrap_or(self.default_ttl);
        let record = Record {
            id: format!("proposal-{}", self.sequence),
            status: STATUS_PROPOSED.to_string(),
            action,
            target,
            actor: input.actor,
            approved_target: None,
            approved_actor: None,
            correlation_id,
            expires_at: self.clock + ttl,
            review_required: false,
        };
        let snapshot = Self::snapshot(&record);
        let actor = record.actor.clone();
        self.record_status(&record, STATUS_PROPOSED, actor);
        self.store(record);
        OperationResult {
            ok: true,
            proposal: Some(snapshot),
            ..Default::default()
        }
    }

    pub fn approve(
        &mut self,
        id: &str,
        target: Option<Value>,
        actor: Option<String>,
    ) -> OperationResult {
        let Some(record) = self.find(id) else {
            return fail_reason("unknown");
        };
        match record.status.as_str() {
            STATUS_COMPLETED => return fail_reason("already_completed"),
            STATUS_DECLINED => return fail_reason("declined"),
            STATUS_EXPIRED => return fail_reason("expired"),
            STATUS_APPROVED => return fail_reason("already_approved"),
            _ => {}
        }
        if let Some(ref requested) = target {
            if canonical(requested) != canonical(&record.target) {
                if let Some(stored) = self.records.get_mut(id) {
                    stored.review_required = true;
                }
                let mut updated = record;
                updated.review_required = true;
                return OperationResult {
                    ok: false,
                    reason: Some("target_changed".to_string()),
                    requires_review: true,
                    proposal: Some(Self::snapshot(&updated)),
                    ..Default::default()
                };
            }
        }
        let Some(actor) = actor.filter(|s| !s.is_empty()) else {
            return fail_reason("actor_required");
        };
        let mut updated = record;
        updated.status = STATUS_APPROVED.to_string();
        updated.approved_target = Some(updated.target.clone());
        updated.approved_actor = Some(actor.clone());
        updated.review_required = false;
        let snapshot = Self::snapshot(&updated);
        self.record_status(&updated, STATUS_APPROVED, Some(actor));
        self.store(updated);
        OperationResult {
            ok: true,
            proposal: Some(snapshot),
            ..Default::default()
        }
    }

    pub fn decline(&mut self, id: &str, actor: Option<String>) -> OperationResult {
        let Some(record) = self.find(id) else {
            return fail_reason("unknown");
        };
        match record.status.as_str() {
            STATUS_COMPLETED => return fail_reason("already_completed"),
            STATUS_DECLINED => {
                return OperationResult {
                    ok: true,
                    proposal: Some(Self::snapshot(&record)),
                    ..Default::default()
                }
            }
            STATUS_EXPIRED => return fail_reason("expired"),
            _ => {}
        }
        let mut updated = record;
        updated.status = STATUS_DECLINED.to_string();
        updated.review_required = false;
        let snapshot = Self::snapshot(&updated);
        self.record_status(&updated, STATUS_DECLINED, actor);
        self.store(updated);
        OperationResult {
            ok: true,
            proposal: Some(snapshot),
            ..Default::default()
        }
    }

    pub fn expire(&mut self, id: &str) -> OperationResult {
        let Some(record) = self.find(id) else {
            return fail_reason("unknown");
        };
        if record.status == STATUS_PROPOSED || record.status == STATUS_APPROVED {
            let mut updated = record;
            updated.status = STATUS_EXPIRED.to_string();
            updated.review_required = false;
            let snapshot = Self::snapshot(&updated);
            self.record_status(&updated, STATUS_EXPIRED, None);
            self.store(updated);
            return OperationResult {
                ok: true,
                proposal: Some(snapshot),
                ..Default::default()
            };
        }
        OperationResult {
            ok: true,
            proposal: Some(Self::snapshot(&record)),
            ..Default::default()
        }
    }

    pub fn execute(
        &mut self,
        id: &str,
        target: Option<Value>,
        actor: Option<String>,
    ) -> OperationResult {
        let Some(record) = self.find(id) else {
            return fail_reason("unknown");
        };
        match record.status.as_str() {
            STATUS_COMPLETED => return fail_reason("already_completed"),
            STATUS_DECLINED => return fail_reason("declined"),
            STATUS_EXPIRED => return fail_reason("expired"),
            STATUS_PROPOSED => return fail_reason("not_approved"),
            _ => {}
        }
        if let Some(ref requested) = target {
            let approved = record.approved_target.clone().unwrap_or(Value::Null);
            if canonical(requested) != canonical(&approved) {
                if let Some(stored) = self.records.get_mut(id) {
                    stored.review_required = true;
                }
                let mut updated = record;
                updated.review_required = true;
                return OperationResult {
                    ok: false,
                    reason: Some("target_changed".to_string()),
                    requires_review: true,
                    proposal: Some(Self::snapshot(&updated)),
                    ..Default::default()
                };
            }
        }
        if let Some(ref requested_actor) = actor {
            if Some(requested_actor) != record.approved_actor.as_ref() {
                return fail_reason("actor_mismatch");
            }
        }
        let mut updated = record;
        updated.status = STATUS_COMPLETED.to_string();
        let execution = json!({
            "id": updated.id.clone(),
            "action": updated.action.clone(),
            "target": updated.approved_target.clone(),
            "actor": updated.approved_actor.clone(),
            "correlationId": updated.correlation_id.clone(),
            "executedAt": self.clock,
        });
        let snapshot = Self::snapshot(&updated);
        let approved_actor = updated.approved_actor.clone();
        self.executions.push(execution.clone());
        self.record_status(&updated, STATUS_COMPLETED, approved_actor);
        self.store(updated);
        OperationResult {
            ok: true,
            status: Some(STATUS_COMPLETED.to_string()),
            execution: Some(execution),
            proposal: Some(snapshot),
            ..Default::default()
        }
    }

    pub fn get(&mut self, id: &str) -> Option<Value> {
        self.find(id).map(|r| Self::snapshot(&r))
    }

    pub fn get_audit(&self) -> &[AuditEntry] {
        &self.audit
    }

    pub fn get_executions(&self) -> &[Value] {
        &self.executions
    }
}

fn fail_reason(reason: &str) -> OperationResult {
    OperationResult {
        ok: false,
        reason: Some(reason.to_string()),
        ..Default::default()
    }
}
