//! Rust model of the shipped offline review queue (`49b_collab_offline.js`)
//! and the review transition flow (`49_review_state.js`, `48_collab_sync.js`).

use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const QUEUED_MESSAGE: &str =
    "Review saved offline — it will sync when the connection returns";
pub const REFUSED_MESSAGE: &str =
    "Your offline review could not be applied: the document moved to another status";
pub const INVALID_TRANSITION_MESSAGE: &str =
    "That review change is not allowed from the current status";
pub const SYNC_FAILED_MESSAGE: &str = "Could not sync with the server";
pub const SYNCED_MESSAGE: &str = "Synced with the server";

#[derive(Clone, Debug, PartialEq)]
pub struct QueueItem {
    pub to: String,
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub url: String,
    pub method: String,
    pub body: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RouteResponse {
    Ok(Value),
    Http { status: u16, body: Option<Value> },
    TransportError,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplayResult {
    pub applied: usize,
    pub refused: usize,
    pub remaining: usize,
    pub code: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct OfflineFixture {
    pub online: bool,
    pub doc_id: String,
    pub store: BTreeMap<String, String>,
    pub server_status: String,
    pub server_version: i64,
    pub sign_off: String,
    pub current_user: String,
    pub status_text: String,
    pub requests: Vec<Request>,
}

pub fn sign_off_from_status(status: &str) -> &'static str {
    match status {
        "changes_requested" => "changes",
        "approved" | "signed_off" => "approved",
        _ => "pending",
    }
}

pub fn queue_key(doc_id: &str) -> String {
    format!("docs2425:{doc_id}:offline-review")
}

pub fn usable(doc_id: &str) -> bool {
    !doc_id.is_empty() && doc_id != "current"
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    text.chars().take(max).collect()
}

impl OfflineFixture {
    pub fn new(online: bool, doc_id: &str) -> Self {
        Self {
            online,
            doc_id: doc_id.to_string(),
            store: BTreeMap::new(),
            server_status: "draft".to_string(),
            server_version: 0,
            sign_off: "pending".to_string(),
            current_user: "You".to_string(),
            status_text: String::new(),
            requests: Vec::new(),
        }
    }

    pub fn pending(&self, doc_id: &str) -> Vec<QueueItem> {
        if !usable(doc_id) {
            return Vec::new();
        }
        let raw = match self.store.get(&queue_key(doc_id)) {
            Some(value) if !value.is_empty() => value,
            _ => return Vec::new(),
        };
        let parsed: Value = match serde_json::from_str(raw) {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
        let items = match parsed.as_array() {
            Some(items) => items,
            None => return Vec::new(),
        };
        let mut out = Vec::new();
        for item in items {
            let obj = match item.as_object() {
                Some(obj) => obj,
                None => continue,
            };
            let to = match obj.get("to").and_then(Value::as_str) {
                Some(to) if !to.is_empty() => to.to_string(),
                _ => continue,
            };
            let comment = obj
                .get("comment")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            out.push(QueueItem { to, comment });
        }
        out
    }

    fn write_queue(&mut self, doc_id: &str, items: &[QueueItem]) -> bool {
        if !usable(doc_id) {
            return false;
        }
        if items.is_empty() {
            self.store.remove(&queue_key(doc_id));
            return true;
        }
        let values: Vec<Value> = items
            .iter()
            .map(|item| json!({"to": item.to, "comment": item.comment, "queuedAt": 0}))
            .collect();
        let encoded = match serde_json::to_string(&Value::Array(values)) {
            Ok(value) => value,
            Err(_) => return false,
        };
        self.store.insert(queue_key(doc_id), encoded);
        true
    }

    pub fn enqueue(&mut self, doc_id: &str, to: &str, comment: Option<&str>) -> bool {
        if !usable(doc_id) || to.is_empty() {
            return false;
        }
        let note = truncate_chars(comment.unwrap_or(""), 4000);
        let mut items = self.pending(doc_id);
        let mut seen = false;
        for item in items.iter_mut() {
            if item.to == to {
                item.comment = note.clone();
                seen = true;
            }
        }
        if !seen {
            if items.len() >= 20 {
                return false;
            }
            items.push(QueueItem {
                to: to.to_string(),
                comment: note,
            });
        }
        self.write_queue(doc_id, &items)
    }

    pub fn count(&self, doc_id: &str) -> usize {
        self.pending(doc_id).len()
    }

    pub fn clear(&mut self, doc_id: &str) -> bool {
        self.write_queue(doc_id, &[])
    }

    pub fn apply_server_review(&mut self, data: &Value) -> bool {
        let obj = match data.as_object() {
            Some(obj) => obj,
            None => return false,
        };
        self.server_status = obj
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("draft")
            .to_string();
        self.server_version = obj.get("version").and_then(Value::as_i64).unwrap_or(0);
        self.sign_off = sign_off_from_status(&self.server_status).to_string();
        if let Some(reviewer) = obj.get("reviewer").and_then(Value::as_str) {
            if !reviewer.is_empty() {
                self.current_user = reviewer.to_string();
            }
        }
        self.status_text = SYNCED_MESSAGE.to_string();
        true
    }

    pub fn replay<F>(&mut self, doc_id: &str, route: &mut F) -> ReplayResult
    where
        F: FnMut(&Request) -> RouteResponse,
    {
        let target = doc_id;
        let mut result = ReplayResult::default();
        if !usable(target) {
            return result;
        }
        result.remaining = self.count(target);
        if result.remaining == 0 {
            return result;
        }
        if !self.online {
            result.code = "offline".to_string();
            return result;
        }
        loop {
            let items = self.pending(target);
            let head = match items.first() {
                Some(item) => item.clone(),
                None => {
                    result.remaining = 0;
                    break;
                }
            };
            let request = Request {
                url: format!("/api/docs/{}/review/replay", target),
                method: "POST".to_string(),
                body: Some(json!({"to": head.to, "comment": head.comment})),
            };
            self.requests.push(request.clone());
            match route(&request) {
                RouteResponse::Ok(data) => {
                    let applied = data.get("applied").and_then(Value::as_bool) == Some(true)
                        || data.get("code").and_then(Value::as_str) == Some("already_applied");
                    if applied {
                        let mut remaining_items = self.pending(target);
                        if !remaining_items.is_empty() {
                            remaining_items.remove(0);
                        }
                        self.write_queue(target, &remaining_items);
                        result.applied += 1;
                        result.remaining = remaining_items.len();
                        self.apply_server_review(&data);
                    } else {
                        result.refused += 1;
                        result.code = data
                            .get("code")
                            .and_then(Value::as_str)
                            .unwrap_or("refused")
                            .to_string();
                        result.remaining = self.count(target);
                        result.status = data
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        break;
                    }
                }
                RouteResponse::TransportError => {
                    result.remaining = self.count(target);
                    result.code = "offline".to_string();
                    break;
                }
                RouteResponse::Http { .. } => {
                    result.remaining = self.count(target);
                    result.code = "offline".to_string();
                    break;
                }
            }
        }
        result
    }

    pub fn message(result: &ReplayResult) -> String {
        if result.refused > 0 {
            return REFUSED_MESSAGE.to_string();
        }
        if result.applied > 0 {
            return "Offline review synced".to_string();
        }
        String::new()
    }

    pub fn post_transition<F>(&mut self, to: &str, comment: Option<&str>, route: &mut F) -> bool
    where
        F: FnMut(&Request) -> RouteResponse,
    {
        let target_id = self.doc_id.clone();
        if !usable(&target_id) {
            return false;
        }
        let request = Request {
            url: format!("/api/docs/{target_id}/review"),
            method: "POST".to_string(),
            body: Some(json!({
                "from": self.server_status,
                "to": to,
                "base_version": self.server_version,
                "comment": comment.unwrap_or("")
            })),
        };
        self.requests.push(request.clone());
        match route(&request) {
            RouteResponse::Ok(data) => {
                self.apply_server_review(&data);
                true
            }
            RouteResponse::Http { status, body } => {
                if let Some(version) = body
                    .as_ref()
                    .and_then(|b| b.get("current_version"))
                    .and_then(Value::as_i64)
                {
                    self.server_version = version;
                }
                let retryable = status >= 500;
                if retryable && self.enqueue(&target_id, to, comment) {
                    self.sign_off = sign_off_from_status(&self.server_status).to_string();
                    self.status_text = QUEUED_MESSAGE.to_string();
                    return true;
                }
                self.status_text = if status == 400 {
                    INVALID_TRANSITION_MESSAGE.to_string()
                } else {
                    SYNC_FAILED_MESSAGE.to_string()
                };
                false
            }
            RouteResponse::TransportError => {
                if self.enqueue(&target_id, to, comment) {
                    self.sign_off = sign_off_from_status(&self.server_status).to_string();
                    self.status_text = QUEUED_MESSAGE.to_string();
                    return true;
                }
                self.status_text = SYNC_FAILED_MESSAGE.to_string();
                false
            }
        }
    }

    pub fn transition_to<F>(&mut self, to: &str, comment: Option<&str>, route: &mut F) -> bool
    where
        F: FnMut(&Request) -> RouteResponse,
    {
        let mut chain: Vec<&str> = Vec::new();
        if (to == "approved" || to == "changes_requested")
            && (self.server_status == "draft" || self.server_status == "changes_requested")
        {
            chain.push("in_review");
        }
        chain.push(to);
        for step in chain {
            if !self.post_transition(step, comment, route) {
                return false;
            }
        }
        true
    }
}
