use super::session_core::{current_scope, write_allowed};
use super::support::MemoryStorage;
use serde_json::{json, Value};
use std::collections::BTreeMap;

// ── offline draft model ─────────────────────────────────────────────────────
const DRAFT_PREFIX: &str = "gb-offline-draft:";
const RECORD_VERSION: u64 = 2;
const DEFAULT_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;

pub struct OfflineDraft {
    captured_scope: String,
}

impl OfflineDraft {
    pub fn load(local: &MemoryStorage) -> Self {
        Self {
            captured_scope: current_scope(local),
        }
    }

    fn scope_is_current(&mut self, local: &MemoryStorage) -> bool {
        let scope = current_scope(local);
        if self.captured_scope.is_empty() {
            self.captured_scope = scope;
            return true;
        }
        if scope.is_empty() {
            return false;
        }
        write_allowed(local, &self.captured_scope)
    }

    fn reader_scope(&mut self, local: &MemoryStorage) -> String {
        if self.captured_scope.is_empty() {
            self.captured_scope = current_scope(local);
        }
        self.captured_scope.clone()
    }

    pub fn save(&mut self, local: &mut MemoryStorage, key: &str, content: &str, now_ms: i64) -> bool {
        if content.len() > 4 * 1024 * 1024 {
            return false;
        }
        if !self.scope_is_current(local) {
            return false;
        }
        if self.captured_scope.is_empty() {
            return false;
        }
        let record = json!({
            "v": RECORD_VERSION,
            "t": now_ms,
            "c": content,
            "s": self.captured_scope,
        });
        local.set_item(
            &format!("{DRAFT_PREFIX}{key}"),
            &record.to_string(),
        );
        true
    }

    pub fn load_draft(&mut self, local: &mut MemoryStorage, key: &str, now_ms: i64) -> Option<Value> {
        let full = format!("{DRAFT_PREFIX}{key}");
        let raw = local.get_item(&full)?;
        let record: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => {
                local.remove_item(&full);
                return None;
            }
        };
        if !record.is_object() || !record.get("c").map(Value::is_string).unwrap_or(false) {
            local.remove_item(&full);
            return None;
        }
        let written = record.get("t").and_then(Value::as_i64).unwrap_or(0);
        if written > 0 && now_ms > written + DEFAULT_TTL_MS {
            local.remove_item(&full);
            return None;
        }
        let scope = match record.get("s").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => return None,
        };
        if record.get("v").and_then(Value::as_u64).unwrap_or(0) > RECORD_VERSION {
            return None;
        }
        if scope != self.reader_scope(local) {
            return None;
        }
        Some(record)
    }
}

pub fn draft_keys(local: &MemoryStorage) -> Vec<String> {
    local
        .keys()
        .into_iter()
        .filter(|k| k.starts_with(DRAFT_PREFIX))
        .collect()
}

// ── notification sync model ─────────────────────────────────────────────────
pub struct NotificationsSync {
    captured_scope: String,
    delivered: BTreeMap<String, i64>,
}

impl NotificationsSync {
    pub fn load(local: &MemoryStorage) -> Self {
        Self {
            captured_scope: current_scope(local),
            delivered: BTreeMap::new(),
        }
    }

    fn scope_is_current(&mut self, local: &MemoryStorage) -> bool {
        let scope = current_scope(local);
        if self.captured_scope.is_empty() {
            self.captured_scope = scope;
            return true;
        }
        if scope.is_empty() {
            return false;
        }
        write_allowed(local, &self.captured_scope)
    }

    pub fn poll(&mut self, local: &mut MemoryStorage, feed: &Value, now_ms: i64) -> bool {
        let items = match feed.get("items").and_then(Value::as_array) {
            Some(items) => items,
            None => return false,
        };
        let mut fresh_ids = Vec::new();
        for item in items {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("");
            let state = item.get("state").and_then(Value::as_str).unwrap_or("");
            let seen = item.get("seen").and_then(Value::as_bool).unwrap_or(false);
            let acted = item.get("acted").and_then(Value::as_bool).unwrap_or(false);
            if !id.is_empty()
                && state == "delivered"
                && !seen
                && !acted
                && !self.delivered.contains_key(id)
            {
                fresh_ids.push(id.to_string());
            }
        }
        if fresh_ids.is_empty() {
            return false;
        }
        for id in fresh_ids {
            self.delivered.insert(id, now_ms);
        }
        if !self.scope_is_current(local) {
            return false;
        }
        let map: serde_json::Map<String, Value> = self
            .delivered
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect();
        local.set_item("gb-notifications-delivered", &Value::Object(map).to_string());
        true
    }
}
