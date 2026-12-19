//! Slides close/retry state machine for the #4140 port.

use crate::apps_ui::batch_80::batch_common::common::Checks;
use serde_json::{json, Value};

fn is_durable_save(body: &Value) -> bool {
    let map = match body.as_object() {
        Some(map) => map,
        None => return false,
    };
    if matches!(map.get("success"), Some(Value::Bool(false)))
        || matches!(map.get("ok"), Some(Value::Bool(false)))
    {
        return false;
    }
    if matches!(map.get("durable"), Some(Value::Bool(true))) {
        return true;
    }
    for key in ["server_id", "serverId"] {
        let truthy = match map.get(key) {
            Some(Value::String(text)) => !text.is_empty(),
            Some(Value::Number(number)) => number.as_i64().map_or(true, |n| n != 0),
            Some(Value::Bool(flag)) => *flag,
            _ => false,
        };
        if truthy {
            return true;
        }
    }
    if map.get("fidelity").and_then(Value::as_str) == Some("not_written") {
        return true;
    }
    let target = map.get("target").or_else(|| map.get("save_target"));
    if let Some(Value::Object(target)) = target {
        for key in ["path", "bucket"] {
            if let Some(Value::String(text)) = target.get(key) {
                if !text.is_empty() {
                    return true;
                }
            }
        }
    }
    if let Some(Value::Object(write_back)) = map.get("write_back") {
        if write_back.get("state").and_then(Value::as_str) == Some("ok") {
            for key in ["path", "bucket"] {
                if let Some(Value::String(text)) = write_back.get(key) {
                    if !text.is_empty() {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn parse_body(text: &str) -> Value {
    match serde_json::from_str::<Value>(text) {
        Ok(value) => value,
        Err(_) => Value::Object(serde_json::Map::new()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveMode {
    Durable,
    Refuse,
    Legacy,
}

struct RetryButton {
    class_name: String,
    min_height: String,
}

struct StatusRegion {
    hidden: bool,
    text: String,
    buttons: Vec<RetryButton>,
}

struct SlidesCloseModel {
    mode: SaveMode,
    title_dirty: bool,
    not_persisted: bool,
    failures: usize,
    pending: usize,
    waiters: usize,
    requests: Vec<String>,
    prompts: usize,
    prompt_answer: bool,
    status: StatusRegion,
}

impl SlidesCloseModel {
    fn new() -> Self {
        Self {
            mode: SaveMode::Durable,
            title_dirty: false,
            not_persisted: false,
            failures: 0,
            pending: 0,
            waiters: 0,
            requests: Vec::new(),
            prompts: 0,
            prompt_answer: false,
            status: StatusRegion {
                hidden: true,
                text: String::new(),
                buttons: Vec::new(),
            },
        }
    }

    fn mark_dirty(&mut self) {
        self.title_dirty = true;
    }

    fn mark_refused(&mut self) {
        self.not_persisted = true;
        self.status.text =
            "Not saved — this presentation has no server copy yet. Your edits are kept; try again."
                .to_string();
        self.status.hidden = false;
        self.status
            .buttons
            .retain(|button| button.class_name != "save-status-retry");
        self.status.buttons.push(RetryButton {
            class_name: "save-status-retry".to_string(),
            min_height: "44px".to_string(),
        });
    }

    fn save_title(&mut self) -> bool {
        self.requests.push("/api/slides/save".to_string());
        match self.mode {
            SaveMode::Durable => {
                self.title_dirty = false;
                self.not_persisted = false;
                true
            }
            SaveMode::Refuse | SaveMode::Legacy => {
                self.title_dirty = true;
                self.mark_refused();
                false
            }
        }
    }

    fn flush(&mut self) {
        if self.title_dirty {
            self.save_title();
        }
    }

    fn before_close(&mut self) -> bool {
        self.flush();
        if self.pending == 0
            && self.failures == 0
            && !self.title_dirty
            && !self.not_persisted
        {
            return true;
        }
        self.prompts += 1;
        if self.prompt_answer {
            self.failures = 0;
            self.title_dirty = false;
            self.not_persisted = false;
            true
        } else {
            false
        }
    }

    fn clear_status(&mut self) {
        self.status.text.clear();
        self.status.hidden = true;
        self.status.buttons.clear();
    }

    fn retry(&mut self) -> bool {
        self.not_persisted = false;
        self.title_dirty = true;
        self.flush();
        if !self.not_persisted && !self.title_dirty {
            self.clear_status();
            true
        } else {
            false
        }
    }

    fn has_unsaved(&self) -> bool {
        self.failures > 0 || self.title_dirty || self.pending > 0 || self.not_persisted
    }

    fn htmx_before_request(&mut self, path: &str) {
        if path.starts_with("/api/slides/") {
            if path == "/api/slides/save" {
                self.title_dirty = false;
            }
            self.pending += 1;
            self.waiters += 1;
        }
    }

    fn htmx_after_request(&mut self, path: &str, successful: bool, response_text: &str) {
        if !path.starts_with("/api/slides/") {
            return;
        }
        self.pending = self.pending.saturating_sub(1);
        if path == "/api/slides/save" {
            let body = parse_body(response_text);
            if !successful || !is_durable_save(&body) {
                self.title_dirty = true;
                self.mark_refused();
            } else {
                self.title_dirty = false;
                self.not_persisted = false;
                self.clear_status();
            }
        } else if !successful {
            self.failures += 1;
        }
        if self.waiters > 0 {
            self.waiters -= 1;
        }
    }

    fn save_requests(&self) -> usize {
        self.requests
            .iter()
            .filter(|url| url.as_str() == "/api/slides/save")
            .count()
    }
}

pub fn run(checks: &mut Checks) {
    let legacy = json!({
        "success": true,
        "id": "deck1",
        "fidelity": "model_only",
        "message": "Presentation saved successfully"
    });

    let mut close = SlidesCloseModel::new();
    close.mark_dirty();
    let saved_close = close.before_close();
    checks.check(
        saved_close,
        "a save with a durable identity closes without a prompt",
    );
    checks.check(close.prompts == 0, "a durable save never asks to discard");
    checks.check(
        close.save_requests() == 1,
        "the title is flushed through /api/slides/save",
    );
    checks.check(
        !close.has_unsaved(),
        "a durable save clears the unsaved state",
    );
    checks.check(!close.not_persisted, "a durable save is not local-only");

    close.mode = SaveMode::Refuse;
    close.mark_dirty();
    let kept_open = close.before_close();
    checks.check(!kept_open, "a refused save keeps the editor open");
    checks.check(
        close.prompts == 1,
        "the close hook asks before discarding an unsaved deck",
    );
    checks.check(close.not_persisted, "the refused save is marked not persisted");
    checks.check(close.has_unsaved(), "the refused save stays unsaved");
    checks.check(!close.status.hidden, "the status region is visible after a refusal");
    checks.check(
        close.status.text.contains("Not saved"),
        "the status says the presentation was not saved",
    );
    let retry_button = close.status.buttons.last();
    checks.check(
        retry_button.map_or(false, |button| button.class_name == "save-status-retry"),
        "the status offers a retry action",
    );
    checks.check(
        retry_button.map_or(false, |button| button.min_height == "44px"),
        "the retry action keeps a 44 px touch target",
    );
    checks.check(
        close.save_requests() == 2,
        "the refusal reached the save endpoint",
    );

    close.mode = SaveMode::Durable;
    let retried = close.retry();
    checks.check(retried, "retry succeeds once the server can persist the deck");
    checks.check(close.save_requests() == 3, "retry posts the title again");
    checks.check(!close.not_persisted, "a successful retry clears not-persisted");
    checks.check(
        !close.has_unsaved(),
        "a successful retry clears the unsaved state",
    );
    checks.check(close.status.hidden, "the retry status is cleared after success");
    let after_retry = close.before_close();
    checks.check(
        after_retry,
        "the retried deck closes without another prompt",
    );
    checks.check(
        close.prompts == 1,
        "the successful retry does not ask to discard",
    );

    close.mode = SaveMode::Legacy;
    close.mark_dirty();
    close.htmx_before_request("/api/slides/save");
    close.htmx_after_request("/api/slides/save", true, &legacy.to_string());
    checks.check(
        close.not_persisted,
        "a 200 model-only receipt without a target is not treated as saved",
    );
    checks.check(
        close.status.text.contains("Not saved"),
        "the legacy local-only receipt renders the not-saved status",
    );
    close.mode = SaveMode::Durable;
    let retried_legacy = close.retry();
    checks.check(retried_legacy, "the legacy refusal is retryable");
    checks.check(
        !close.not_persisted,
        "the retry clears the legacy local-only state",
    );
}
