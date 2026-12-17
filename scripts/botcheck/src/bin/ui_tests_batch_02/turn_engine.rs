use serde_json::{json, Value};

use super::turn_core::{Ended, Engine, Turn, TurnOpts, DEDUPE_MS, DONE_LINGER_MS};

impl Engine {
    pub(super) fn start(&mut self, text: &str, opts: &TurnOpts) -> String {
        let tab_id = opts.tab_id();
        if let Some(previous) = self.turns.remove(&tab_id) {
            let mut previous = previous;
            self.remove_turn_el(&mut previous);
        }
        self.seq += 1;
        let id = format!("turn-{}-{}", self.seq, self.now_ms);
        let session_id = opts
            .session_id
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| self.current_session_id.clone());
        let container = self.resolve_container(opts);
        self.lingering
            .retain(|entry| entry.container != container);
        let mut turn = Turn {
            id: id.clone(),
            tab_id: tab_id.clone(),
            session_id,
            text: text.to_string(),
            state: "queued".to_string(),
            frames: 0,
            container,
            el: None,
        };
        self.last_started_at = self.now_ms;
        self.turns.insert(tab_id.clone(), turn.clone());
        self.paint(&mut turn, "Sending…", None);
        if let Some(active) = self.turns.get_mut(&tab_id) {
            active.el = turn.el;
        }
        id
    }

    pub(super) fn thinking(&mut self, opts: &TurnOpts) -> bool {
        let tab = opts.tab_id();
        if !self.turns.contains_key(&tab) {
            let ended = self
                .last_ended
                .as_ref()
                .map(|last| last.tab_id == tab && self.now_ms.saturating_sub(last.at) < DONE_LINGER_MS)
                .unwrap_or(false);
            if ended {
                return false;
            }
            self.start("", opts);
        }
        if !self.turns.contains_key(&tab) {
            return false;
        }
        self.note(&tab);
        let should_stream = {
            let turn = match self.turns.get(&tab) {
                Some(turn) => turn,
                None => return false,
            };
            !["queued", "thinking", "tool"].contains(&turn.state.as_str())
                && turn.state == "streaming"
        };
        let inactive = self
            .turns
            .get(&tab)
            .map(|turn| !["queued", "thinking", "tool"].contains(&turn.state.as_str()))
            .unwrap_or(false);
        if inactive {
            return should_stream;
        }
        let mut turn = match self.turns.get(&tab).cloned() {
            Some(turn) => turn,
            None => return false,
        };
        turn.state = "thinking".to_string();
        self.paint(&mut turn, "Thinking…", None);
        if let Some(active) = self.turns.get_mut(&tab) {
            active.state = "thinking".to_string();
            active.frames = turn.frames;
            active.el = turn.el;
        }
        true
    }

    pub(super) fn progress(&mut self, step_text: &str, opts: &TurnOpts) -> bool {
        let tab = opts.tab_id();
        let mut turn = match self.turns.get(&tab).cloned() {
            Some(turn) => turn,
            None => return false,
        };
        if ["done", "error", "cancelled"].contains(&turn.state.as_str()) {
            return false;
        }
        self.note(&tab);
        turn.frames += 1;
        turn.state = "tool".to_string();
        let text = if step_text.is_empty() {
            "Working…"
        } else {
            step_text
        };
        self.paint(&mut turn, text, None);
        if let Some(active) = self.turns.get_mut(&tab) {
            active.state = "tool".to_string();
            active.frames = turn.frames;
            active.el = turn.el;
        }
        true
    }

    pub(super) fn visible(&mut self, opts: &TurnOpts) -> bool {
        let tab = opts.tab_id();
        let mut turn = match self.turns.get(&tab).cloned() {
            Some(turn) => turn,
            None => return false,
        };
        if ["done", "error", "cancelled"].contains(&turn.state.as_str()) {
            return false;
        }
        self.note(&tab);
        turn.frames += 1;
        turn.state = "streaming".to_string();
        self.remove_turn_el(&mut turn);
        if let Some(container) = turn.container {
            self.dom.nodes[container]
                .dataset
                .insert("turnState".to_string(), "streaming".to_string());
        }
        if let Some(active) = self.turns.get_mut(&tab) {
            active.state = "streaming".to_string();
            active.frames = turn.frames;
            active.el = None;
        }
        true
    }

    pub(super) fn content_of(frame: Option<&Value>) -> String {
        frame
            .and_then(|value| value.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    pub(super) fn reasoning_of(frame: Option<&Value>) -> String {
        frame
            .and_then(|value| value.get("reasoning"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    pub(super) fn stale(&self, frame: &Value, opts: &TurnOpts) -> bool {
        let turn = match self.active(opts) {
            Some(turn) => turn,
            None => return false,
        };
        if turn.state == "done" || turn.state == "cancelled" {
            return true;
        }
        let session = frame.get("session_id").and_then(Value::as_str).unwrap_or("");
        if !session.is_empty() && !turn.session_id.is_empty() && session != turn.session_id {
            return true;
        }
        let untouched = turn.frames == 0;
        if untouched {
            if let Some(last) = &self.last_ended {
                let recent = self.now_ms.saturating_sub(last.at) < DEDUPE_MS;
                let same_content = Self::content_of(Some(frame)) == last.content
                    && Self::reasoning_of(Some(frame)) == last.reasoning
                    && (!last.content.is_empty() || !last.reasoning.is_empty());
                if last.tab_id == turn.tab_id && recent && same_content {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn complete(&mut self, frame: Option<&Value>, opts: &TurnOpts) -> bool {
        let tab = opts.tab_id();
        let mut turn = match self.turns.get(&tab).cloned() {
            Some(turn) => turn,
            None => return false,
        };
        if turn.state == "done" || turn.state == "cancelled" {
            return false;
        }
        turn.state = "done".to_string();
        let answer = opts
            .content
            .clone()
            .unwrap_or_else(|| Self::content_of(frame));
        let reason = opts
            .reasoning
            .clone()
            .unwrap_or_else(|| Self::reasoning_of(frame));
        self.last_ended = Some(Ended {
            tab_id: turn.tab_id.clone(),
            content: answer,
            reasoning: reason,
            at: self.now_ms,
        });
        self.turns.remove(&tab);
        self.paint(&mut turn, "Done", Some("thinking-done"));
        self.lingering.push(turn);
        true
    }

    pub(super) fn fail(&mut self, message: &str, opts: &TurnOpts) -> bool {
        let tab = opts.tab_id();
        let mut turn = match self.turns.get(&tab).cloned() {
            Some(turn) => turn,
            None => return false,
        };
        if turn.state == "done" || turn.state == "cancelled" {
            return false;
        }
        turn.state = "error".to_string();
        let text = if message.is_empty() {
            "The model did not answer."
        } else {
            message
        };
        self.paint(&mut turn, text, Some("thinking-error"));
        if let Some(active) = self.turns.get_mut(&tab) {
            active.state = "error".to_string();
            active.el = turn.el;
        }
        true
    }

    pub(super) fn cancel(&mut self, opts: &TurnOpts) -> bool {
        let tab = opts.tab_id();
        let mut turn = match self.turns.get(&tab).cloned() {
            Some(turn) => turn,
            None => return false,
        };
        if self.ws_ready {
            let session = if turn.session_id.is_empty() {
                self.current_session_id.clone()
            } else {
                turn.session_id.clone()
            };
            self.sent.push(json!({"type": "run_cancel", "session_id": session}));
        }
        self.cancelled_at = Some(self.now_ms);
        turn.state = "cancelled".to_string();
        self.last_ended = Some(Ended {
            tab_id: turn.tab_id.clone(),
            content: String::new(),
            reasoning: String::new(),
            at: self.now_ms,
        });
        self.turns.remove(&tab);
        self.paint(&mut turn, "Stopped", None);
        self.lingering.push(turn);
        true
    }

    pub(super) fn force_hide(&mut self, opts: &TurnOpts) {
        let only = opts.tab_id.clone();
        let keys = self.turns.keys().cloned().collect::<Vec<_>>();
        for tab in keys {
            if let Some(only) = &only {
                if only != &tab {
                    continue;
                }
            }
            if let Some(mut turn) = self.turns.remove(&tab) {
                self.remove_turn_el(&mut turn);
                if let Some(container) = turn.container {
                    self.dom.nodes[container]
                        .dataset
                        .insert("turnState".to_string(), "idle".to_string());
                }
            }
        }
        let mut remaining = Vec::new();
        let lingering = std::mem::take(&mut self.lingering);
        for mut turn in lingering {
            if let Some(only) = &only {
                if only != &turn.tab_id {
                    remaining.push(turn);
                    continue;
                }
            }
            self.remove_turn_el(&mut turn);
            if let Some(container) = turn.container {
                self.dom.nodes[container]
                    .dataset
                    .insert("turnState".to_string(), "idle".to_string());
            }
        }
        self.lingering = remaining;
        self.cancelled_at = Some(self.now_ms);
    }

    pub(super) fn observe(&mut self, frame: &Value, opts: &TurnOpts) -> bool {
        if !frame.is_object() {
            return false;
        }
        if frame.get("queued").and_then(Value::as_bool).unwrap_or(false) {
            let tab = opts.tab_id();
            if let Some(mut turn) = self.turns.get(&tab).cloned() {
                self.note(&tab);
                turn.state = "queued".to_string();
                self.paint(&mut turn, "Waiting for a local model slot…", None);
                if let Some(active) = self.turns.get_mut(&tab) {
                    active.state = "queued".to_string();
                    active.el = turn.el;
                }
            }
            return true;
        }
        if frame.get("thinking").and_then(Value::as_bool).unwrap_or(false) {
            return self.thinking(opts);
        }
        let tab = opts.tab_id();
        if !self.turns.contains_key(&tab) {
            return false;
        }
        if frame.get("message_type").and_then(Value::as_i64) == Some(2) {
            self.note(&tab);
        }
        let event = frame
            .get("type")
            .or_else(|| frame.get("event_type"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let data = frame.get("data").cloned().unwrap_or_else(|| json!({}));
        if event == "TOOL_CALL_START" {
            let name = data
                .get("name")
                .or_else(|| data.get("call_id"))
                .and_then(Value::as_str)
                .unwrap_or("tool");
            return self.progress(&format!("Running {name}…"), opts);
        }
        if event == "STEP_STARTED" {
            let detail = data
                .get("detail")
                .or_else(|| data.get("name"))
                .or_else(|| data.get("step"))
                .or_else(|| data.get("step_id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let text = if detail.is_empty() {
                String::new()
            } else {
                format!("Working: {detail}")
            };
            return self.progress(&text, opts);
        }
        if event == "TOOL_CALL_RESULT" || event == "STEP_FINISHED" {
            self.note(&tab);
            return self.settle(&tab);
        }
        if event == "CUSTOM"
            && data.get("name").and_then(Value::as_str) == Some("gb.tool_progress")
        {
            let payload = data.get("payload").cloned().unwrap_or_else(|| json!({}));
            if payload.get("phase").and_then(Value::as_str) == Some("start") {
                let tool = payload
                    .get("tool")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                return self.progress(&format!("Running {tool}…"), opts);
            }
            self.note(&tab);
            return self.settle(&tab);
        }
        if event == "CUSTOM" && data.get("name").and_then(Value::as_str) == Some("gb.question") {
            return self.progress("Waiting for your answer", opts);
        }
        false
    }

    pub(super) fn settle(&mut self, tab: &str) -> bool {
        let mut turn = match self.turns.get(tab).cloned() {
            Some(turn) => turn,
            None => return true,
        };
        if turn.state != "tool" {
            return true;
        }
        turn.state = "thinking".to_string();
        self.paint(&mut turn, "Thinking…", None);
        if let Some(active) = self.turns.get_mut(tab) {
            active.state = "thinking".to_string();
            active.el = turn.el;
        }
        true
    }
}
