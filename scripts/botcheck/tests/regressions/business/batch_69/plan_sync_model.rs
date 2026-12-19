use serde_json::{json, Value};

pub const SERVER_PLAN_ID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    AppRefused,
    Malformed,
    Denied,
    Lost,
}

#[derive(Clone, Debug)]
pub struct HttpReply {
    pub status: u16,
    pub body: Option<Value>,
}

#[derive(Debug)]
pub struct TestService {
    pub plan_id: String,
    pub tasks: Vec<Value>,
    pub create_calls: Vec<Value>,
    pub update_calls: Vec<Value>,
    next_id: u64,
}

impl Default for TestService {
    fn default() -> Self {
        Self::new()
    }
}

impl TestService {
    pub fn new() -> Self {
        Self {
            plan_id: SERVER_PLAN_ID.to_string(),
            tasks: Vec::new(),
            create_calls: Vec::new(),
            update_calls: Vec::new(),
            next_id: 1,
        }
    }

    fn mint_id(&mut self) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("00000000-0000-4000-8000-{id:012}")
    }

    pub fn create_task_with(&mut self, payload: &Value, fault: Fault) -> HttpReply {
        self.create_calls.push(payload.clone());
        if fault == Fault::AppRefused {
            return HttpReply {
                status: 200,
                body: Some(json!({"ok": false, "error": "create refused"})),
            };
        }
        if fault == Fault::Denied {
            return HttpReply {
                status: 403,
                body: None,
            };
        }
        let client_id = payload
            .get("task_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(existing) = self
            .tasks
            .iter()
            .find(|task| {
                task.get("client_task_id").and_then(Value::as_str) == Some(client_id.as_str())
            })
            .cloned()
        {
            return match fault {
                Fault::Malformed => HttpReply {
                    status: 200,
                    body: Some(json!({"ok": true})),
                },
                Fault::Lost => HttpReply {
                    status: 0,
                    body: None,
                },
                _ => HttpReply {
                    status: 200,
                    body: Some(json!({"ok": true, "task": existing})),
                },
            };
        }
        let id = self.mint_id();
        let task = json!({
            "id": id,
            "client_task_id": client_id,
            "title": payload.get("title").cloned().unwrap_or_else(|| json!("")),
            "status": payload.get("status").cloned().unwrap_or_else(|| json!("todo")),
            "priority": payload.get("priority").cloned().unwrap_or_else(|| json!("medium")),
            "assignee": payload.get("assignee").cloned().unwrap_or(Value::Null),
            "start": payload.get("start").cloned().unwrap_or(Value::Null),
            "end": payload.get("end").cloned().unwrap_or(Value::Null),
            "progress": payload
                .get("progress")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(100),
            "tags": payload.get("tags").cloned().unwrap_or_else(|| json!([])),
            "depends_on": [],
        });
        self.tasks.push(task.clone());
        match fault {
            Fault::Malformed => HttpReply {
                status: 200,
                body: Some(json!({"ok": true})),
            },
            Fault::Lost => HttpReply {
                status: 0,
                body: None,
            },
            _ => HttpReply {
                status: 200,
                body: Some(json!({"ok": true, "task": task})),
            },
        }
    }

    pub fn update_task_with(&mut self, payload: &Value, fault: Fault) -> HttpReply {
        self.update_calls.push(payload.clone());
        if fault == Fault::AppRefused {
            return HttpReply {
                status: 200,
                body: Some(json!({"ok": false, "error": "task not found"})),
            };
        }
        if fault == Fault::Denied {
            return HttpReply {
                status: 403,
                body: None,
            };
        }
        let task_id = payload.get("task_id").and_then(Value::as_str).unwrap_or("");
        let found = self
            .tasks
            .iter()
            .position(|task| task.get("id").and_then(Value::as_str) == Some(task_id));
        let index = match found {
            Some(value) => value,
            None => {
                return HttpReply {
                    status: 200,
                    body: Some(json!({"ok": false, "error": "task not found"})),
                };
            }
        };
        if let Some(task) = self.tasks[index].as_object_mut() {
            if let Some(value) = payload.get("title").filter(|value| value.is_string()) {
                task.insert("title".to_string(), value.clone());
            }
            if let Some(value) = payload.get("status").filter(|value| value.is_string()) {
                task.insert("status".to_string(), value.clone());
            }
            if let Some(value) = payload.get("priority").filter(|value| value.is_string()) {
                task.insert("priority".to_string(), value.clone());
            }
            if let Some(value) = payload.get("progress").and_then(Value::as_u64) {
                task.insert("progress".to_string(), json!(value.min(100)));
            }
            if let Some(value) = payload.get("tags").filter(|value| value.is_array()) {
                task.insert("tags".to_string(), value.clone());
            }
            if let Some(value) = payload.get("assignee").filter(|value| !value.is_null()) {
                task.insert("assignee".to_string(), value.clone());
            }
            if let Some(value) = payload.get("start").filter(|value| !value.is_null()) {
                task.insert("start".to_string(), value.clone());
            }
            if let Some(value) = payload.get("end").filter(|value| !value.is_null()) {
                task.insert("end".to_string(), value.clone());
            }
        }
        let updated = self.tasks[index].clone();
        match fault {
            Fault::Malformed => HttpReply {
                status: 200,
                body: Some(json!({"ok": true})),
            },
            Fault::Lost => HttpReply {
                status: 0,
                body: None,
            },
            _ => HttpReply {
                status: 200,
                body: Some(json!({"ok": true, "task": updated})),
            },
        }
    }

    pub fn persisted_tasks(&self) -> Vec<Value> {
        self.tasks.clone()
    }
}

pub fn task_payload(plan_id: &str, task: &Value) -> Value {
    let progress = task
        .get("progress")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 100);
    json!({
        "plan_id": plan_id,
        "task_id": task.get("id").cloned().unwrap_or(Value::Null),
        "title": task.get("title").cloned().unwrap_or(Value::Null),
        "status": task.get("status").cloned().unwrap_or(Value::Null),
        "priority": task.get("priority").cloned().unwrap_or(Value::Null),
        "assignee": task.get("assignee").filter(|value| {
            value.as_str().map(|text| !text.is_empty()).unwrap_or(false)
        }).cloned().unwrap_or(Value::Null),
        "start": task.get("start").cloned().unwrap_or(Value::Null),
        "end": task.get("end").cloned().unwrap_or(Value::Null),
        "progress": progress,
        "tags": task.get("tags").cloned().unwrap_or_else(|| json!([])),
    })
}
