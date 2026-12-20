use regex::Regex;
use serde_json::{json, Value};

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().map(|n| n != 0.0).unwrap_or(false),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}

fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.as_object().and_then(|map| map.get(name))
}

pub fn is_save_request(url: &str) -> bool {
    match Regex::new(r"/api/slides/save(?:[/?]|$)") {
        Ok(re) => re.is_match(url),
        Err(_) => false,
    }
}

pub fn is_deck_write(input: &str, method: &str) -> bool {
    if input.is_empty() || !input.contains("/api/slides/") {
        return false;
    }
    let upper = method.to_uppercase();
    if upper == "GET" || upper == "HEAD" {
        return false;
    }
    let pattern = r"/api/slides/(?:save|rename|delete|new|import|theme|transition|media|slide/(?:add|delete|duplicate|reorder|notes)|element/(?:add|update|delete))(?:[/?]|$)";
    match Regex::new(pattern) {
        Ok(re) => re.is_match(input),
        Err(_) => false,
    }
}

pub fn is_durable_save(body: Option<&Value>) -> bool {
    let body = match body {
        Some(value) if value.is_object() => value,
        _ => return false,
    };
    if field(body, "success") == Some(&Value::Bool(false))
        || field(body, "ok") == Some(&Value::Bool(false))
    {
        return false;
    }
    if field(body, "durable") == Some(&Value::Bool(true))
        || truthy(field(body, "server_id"))
        || truthy(field(body, "serverId"))
    {
        return true;
    }
    if field(body, "fidelity").and_then(Value::as_str) == Some("not_written") {
        return true;
    }
    let target = field(body, "target").or_else(|| field(body, "save_target"));
    if let Some(target) = target {
        if truthy(field(target, "path")) || truthy(field(target, "bucket")) {
            return true;
        }
    }
    if let Some(write_back) = field(body, "write_back") {
        if field(write_back, "state").and_then(Value::as_str) == Some("ok")
            && (truthy(field(write_back, "path")) || truthy(field(write_back, "bucket")))
        {
            return true;
        }
    }
    false
}

pub fn target_from_body(body: Option<&Value>) -> Option<Value> {
    let body = body?;
    let mut target = field(body, "target")
        .or_else(|| field(body, "save_target"))
        .cloned();
    if target.is_none() {
        if let Some(write_back) = field(body, "write_back") {
            if field(write_back, "state").and_then(Value::as_str) == Some("ok") {
                target = Some(json!({
                    "bucket": field(write_back, "bucket").cloned().unwrap_or(Value::Null),
                    "path": field(write_back, "path").cloned().unwrap_or(Value::Null),
                    "in_place": field(write_back, "in_place") == Some(&Value::Bool(true)),
                }));
            }
        }
    }
    let target = target?;
    if !target.is_object() {
        return None;
    }
    if !truthy(field(&target, "path")) && !truthy(field(&target, "bucket")) {
        return None;
    }
    Some(json!({
        "bucket": field(&target, "bucket").and_then(Value::as_str).unwrap_or(""),
        "path": field(&target, "path").and_then(Value::as_str).unwrap_or(""),
        "in_place": field(&target, "in_place") == Some(&Value::Bool(true)),
    }))
}

pub fn save_failure(status: u16, code: Option<&str>) -> Value {
    if status == 0 {
        return json!({
            "ok": false,
            "reason": "offline",
            "retryable": true,
            "message": "You appear to be offline. Your edits are still on this device — reconnect and try again.",
        });
    }
    if status == 401 || status == 403 {
        return json!({
            "ok": false,
            "reason": "denied",
            "retryable": false,
            "message": "You do not have permission to save this presentation. Nothing was overwritten.",
        });
    }
    if code == Some("slides_save_unavailable") || status >= 500 || status == 408 || status == 429 {
        return json!({
            "ok": false,
            "reason": "temporary",
            "retryable": true,
            "message": "Presentation storage is temporarily unavailable. Your edits are safe here — try again.",
        });
    }
    if status == 404 {
        return json!({
            "ok": false,
            "reason": "deleted",
            "retryable": false,
            "message": "This presentation is no longer available. Your edits are kept here — choose a destination to save a new copy.",
        });
    }
    json!({
        "ok": false,
        "reason": "failed",
        "retryable": true,
        "message": "The presentation could not be saved. Your edits are kept — try again.",
    })
}

pub struct SlidesHarness {
    pub requests: Vec<(String, String)>,
    pub confirm_calls: Vec<Value>,
    pub confirm_answer: bool,
    pub pending: i32,
    pub failures: i32,
    pub title_dirty: bool,
    pub not_persisted: bool,
    pub last_save_body: Option<Value>,
    pub mode_fail: bool,
    pub host_mounted: bool,
    pub host_inert: bool,
    pub host_closing: bool,
    pub app_bound: bool,
    pub fetch_tracked: bool,
    pub presentation_id: String,
}

impl SlidesHarness {
    pub fn new() -> Self {
        Self {
            requests: Vec::new(),
            confirm_calls: Vec::new(),
            confirm_answer: false,
            pending: 0,
            failures: 0,
            title_dirty: false,
            not_persisted: false,
            last_save_body: None,
            mode_fail: false,
            host_mounted: true,
            host_inert: false,
            host_closing: false,
            app_bound: false,
            fetch_tracked: false,
            presentation_id: "deck1".to_string(),
        }
    }
    pub fn load_save_close(&mut self) {
        self.app_bound = true;
        if !self.fetch_tracked {
            self.fetch_tracked = true;
        }
    }
    pub fn start_fetch(&mut self, url: &str, method: &str) {
        self.requests.push((url.to_string(), method.to_string()));
        if self.fetch_tracked && is_deck_write(url, method) {
            self.pending += 1;
        }
    }
    pub fn finish_fetch(&mut self, url: &str, method: &str, ok: bool) {
        if !self.fetch_tracked || !is_deck_write(url, method) {
            return;
        }
        self.pending = (self.pending - 1).max(0);
        if !ok && !is_save_request(url) {
            self.failures += 1;
        }
    }
    pub fn request_close_slides(&mut self) -> bool {
        if !self.app_bound || !self.host_mounted {
            return true;
        }
        if self.host_closing {
            return true;
        }
        self.host_inert = true;
        self.host_closing = true;
        true
    }
    pub fn finish_close_slides(&mut self) -> bool {
        if !self.host_mounted {
            self.host_closing = false;
            return true;
        }
        if self.pending > 0 {
            self.host_inert = false;
            self.host_closing = false;
            return false;
        }
        if self.failures == 0 && !self.title_dirty && !self.not_persisted {
            self.host_mounted = false;
            self.host_inert = false;
            self.host_closing = false;
            return true;
        }
        self.confirm_calls.push(json!({
            "message": "You have unsaved changes. Are you sure you want to discard them?",
            "options": {
                "title": "Unsaved changes",
                "destructive": true,
                "confirmLabel": "Discard changes",
                "cancelLabel": "Keep open",
            }
        }));
        if !self.confirm_answer {
            self.host_inert = false;
            self.host_closing = false;
            return false;
        }
        self.failures = 0;
        self.title_dirty = false;
        self.not_persisted = false;
        self.host_mounted = false;
        self.host_inert = false;
        self.host_closing = false;
        true
    }
    pub fn request_urls(&self) -> Vec<String> {
        self.requests.iter().map(|(url, _)| url.clone()).collect()
    }
}

impl Default for SlidesHarness {
    fn default() -> Self {
        Self::new()
    }
}
