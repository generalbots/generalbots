use super::plan_sync_model::{task_payload, Fault, HttpReply, TestService};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn parse_i64(value: Option<&String>, fallback: i64) -> i64 {
    match value.and_then(|text| text.parse::<i64>().ok()) {
        Some(number) => number,
        None => fallback,
    }
}

fn clamp_progress(value: Option<&String>) -> u8 {
    let parsed = match value.and_then(|text| text.parse::<i64>().ok()) {
        Some(number) => number,
        None => 0,
    };
    parsed.clamp(0, 100) as u8
}

#[derive(Clone, Debug)]
pub struct ClientView {
    pub tasks: Vec<Value>,
    pub selected_id: Option<String>,
    pub preview_id: Option<String>,
    pub collab_sends: Vec<Value>,
    pub save_status: String,
    pub save_state: Option<String>,
    pub modal_error: Option<String>,
    pub open: bool,
    pub draft_id: Option<String>,
    pub fields: BTreeMap<String, String>,
    draft_counter: usize,
}

impl Default for ClientView {
    fn default() -> Self {
        Self::empty()
    }
}

impl ClientView {
    pub fn empty() -> Self {
        Self {
            tasks: Vec::new(),
            selected_id: None,
            preview_id: None,
            collab_sends: Vec::new(),
            save_status: "All saved".to_string(),
            save_state: None,
            modal_error: None,
            open: false,
            draft_id: None,
            fields: BTreeMap::new(),
            draft_counter: 0,
        }
    }

    pub fn reload(service: &TestService) -> Self {
        let mut view = Self::empty();
        view.tasks = service.persisted_tasks();
        view
    }

    pub fn open_draft(&mut self, status: &str) -> String {
        self.draft_counter += 1;
        let id = format!("t_draft_{}", self.draft_counter);
        self.open = true;
        self.draft_id = Some(id.clone());
        self.modal_error = None;
        self.fields.clear();
        self.fields.insert("title".to_string(), String::new());
        self.fields.insert(
            "status".to_string(),
            if status.is_empty() {
                "todo".to_string()
            } else {
                status.to_string()
            },
        );
        self.fields.insert("priority".to_string(), "medium".to_string());
        self.fields.insert("assignee".to_string(), String::new());
        self.fields.insert("start".to_string(), "1000".to_string());
        self.fields.insert("end".to_string(), "2000".to_string());
        self.fields.insert("progress".to_string(), "0".to_string());
        self.fields.insert("tags".to_string(), String::new());
        id
    }

    pub fn set_field(&mut self, key: &str, value: &str) {
        if self.open {
            self.fields.insert(key.to_string(), value.to_string());
        }
    }

    fn draft_task(&self) -> Option<Value> {
        let id = self.draft_id.clone()?;
        Some(json!({
            "id": id,
            "title": self.fields.get("title").cloned().unwrap_or_default(),
            "status": self.fields.get("status").cloned().unwrap_or_else(|| "todo".to_string()),
            "priority": self.fields.get("priority").cloned().unwrap_or_else(|| "medium".to_string()),
            "assignee": self.fields.get("assignee").cloned().unwrap_or_default(),
            "start": parse_i64(self.fields.get("start"), 0),
            "end": parse_i64(self.fields.get("end"), 0),
            "progress": clamp_progress(self.fields.get("progress")),
            "tags": [],
            "depends": [],
        }))
    }

    fn accept_reply(&self, reply: &HttpReply, mode: &str, task: &Value) -> Result<Value, ()> {
        if reply.status != 200 {
            return Err(());
        }
        let body = match reply.body.as_ref() {
            Some(value) => value,
            None => return Err(()),
        };
        if body.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(());
        }
        let server = match body.get("task") {
            Some(value) if value.is_object() => value,
            _ => return Err(()),
        };
        let id = match server.get("id").and_then(Value::as_str) {
            Some(value) if !value.trim().is_empty() => value,
            _ => return Err(()),
        };
        if mode != "create" && task.get("id").and_then(Value::as_str) != Some(id) {
            return Err(());
        }
        Ok(server.clone())
    }

    fn mark_saved(&mut self) {
        self.save_status = "All saved".to_string();
        self.save_state = None;
    }

    fn mark_unsaved(&mut self, create: bool) {
        self.save_status =
            "Not saved — changes are kept here. Check your connection and try again.".to_string();
        self.save_state = Some("error".to_string());
        if create {
            self.modal_error = Some(
                "Could not create the task. Your draft is kept — check your connection and try Create task again."
                    .to_string(),
            );
        }
    }

    fn reconcile(&mut self, old_id: &str, server: &Value) {
        let server_id = match server.get("id").and_then(Value::as_str) {
            Some(value) => value.to_string(),
            None => return,
        };
        let old_index = self
            .tasks
            .iter()
            .position(|task| task.get("id").and_then(Value::as_str) == Some(old_id));
        let server_index = self
            .tasks
            .iter()
            .position(|task| task.get("id").and_then(Value::as_str) == Some(server_id.as_str()));
        let index = old_index.or(server_index);
        let mut next = match index {
            Some(position) => self.tasks[position].clone(),
            None => json!({}),
        };
        if !next.is_object() {
            next = json!({});
        }
        if let (Some(target), Some(source)) = (next.as_object_mut(), server.as_object()) {
            for (key, value) in source {
                target.insert(key.clone(), value.clone());
            }
            target.insert("id".to_string(), json!(server_id));
        }
        if !next.get("depends").map(Value::is_array).unwrap_or(false) {
            next["depends"] = json!([]);
        }
        match index {
            Some(position) => self.tasks[position] = next.clone(),
            None => self.tasks.push(next.clone()),
        }
        let renamed = old_id != server_id;
        if renamed {
            for task in &mut self.tasks {
                if let Some(deps) = task.get_mut("depends").and_then(Value::as_array_mut) {
                    for entry in deps.iter_mut() {
                        if entry.as_str() == Some(old_id) {
                            *entry = json!(server_id);
                        } else if let Some(object) = entry.as_object_mut() {
                            for key in ["id", "task_id", "predecessor_id", "depends_on"] {
                                if object.get(key).and_then(Value::as_str) == Some(old_id) {
                                    object.insert(key.to_string(), json!(server_id));
                                }
                            }
                        }
                    }
                }
            }
            if self.selected_id.as_deref() == Some(old_id) {
                self.selected_id = Some(server_id.clone());
            }
            if self.preview_id.as_deref() == Some(old_id) {
                self.preview_id = Some(server_id.clone());
            }
            self.collab_sends.push(json!({
                "type": "plan_update",
                "id": server_id,
                "title": next.get("title").cloned().unwrap_or(Value::Null),
            }));
        }
    }

    pub fn submit_create(&mut self, service: &mut TestService, fault: Fault) -> bool {
        let task = match self.draft_task() {
            Some(value) => value,
            None => return false,
        };
        if task
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .is_empty()
        {
            self.modal_error = Some("Give the task a title.".to_string());
            return false;
        }
        let payload = task_payload(&service.plan_id, &task);
        let old_id = task.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let reply = service.create_task_with(&payload, fault);
        let server = match self.accept_reply(&reply, "create", &task) {
            Ok(value) => value,
            Err(()) => {
                self.mark_unsaved(true);
                return false;
            }
        };
        self.reconcile(&old_id, &server);
        self.mark_saved();
        self.open = false;
        self.draft_id = None;
        self.fields.clear();
        self.modal_error = None;
        true
    }

    pub fn edit_task(
        &mut self,
        service: &mut TestService,
        id: &str,
        title: &str,
        progress: u8,
        fault: Fault,
    ) -> bool {
        let index = match self
            .tasks
            .iter()
            .position(|task| task.get("id").and_then(Value::as_str) == Some(id))
        {
            Some(value) => value,
            None => return false,
        };
        if let Some(task) = self.tasks[index].as_object_mut() {
            task.insert("title".to_string(), json!(title));
            task.insert("progress".to_string(), json!(progress.min(100)));
        }
        let task = self.tasks[index].clone();
        let payload = task_payload(&service.plan_id, &task);
        let reply = service.update_task_with(&payload, fault);
        match self.accept_reply(&reply, "update", &task) {
            Ok(server) => {
                self.reconcile(id, &server);
                self.mark_saved();
                self.modal_error = None;
                true
            }
            Err(()) => {
                self.mark_unsaved(false);
                false
            }
        }
    }

    pub fn task_by_id(&self, id: &str) -> Option<&Value> {
        self.tasks
            .iter()
            .find(|task| task.get("id").and_then(Value::as_str) == Some(id))
    }

    pub fn task_ids(&self) -> Vec<String> {
        self.tasks
            .iter()
            .filter_map(|task| task.get("id").and_then(Value::as_str).map(str::to_string))
            .collect()
    }
}
