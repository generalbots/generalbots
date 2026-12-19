use super::suggestions_api::{
    clean, is_kind, ActiveRequest, LocalBudget, ProviderMode, Shared, UserBudget,
};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::rc::Rc;

pub use super::suggestions_api::{
    Api, Edit, Limits, Outcome, PendingToken, RequestCall, KINDS, STORAGE_KEY,
};

struct RequestSnapshot {
    prompt: String,
    key: String,
    format: String,
    provider_mode: ProviderMode,
}

pub struct Surface {
    shared: Rc<RefCell<Shared>>,
    index: usize,
    id: String,
    kind: String,
    locale: String,
    limits: Limits,
    now: f64,
    enabled: bool,
    user: String,
    budget: LocalBudget,
    last_request: Option<RequestSnapshot>,
    undo_stack: Vec<(Box<dyn FnMut()>, String)>,
    pub last_provider_input: String,
}

impl Api {
    pub fn create_surface(
        &mut self,
        id: &str,
        user: &str,
        kind: &str,
        locale: &str,
        limits: Limits,
        now: f64,
        enabled: Option<bool>,
    ) -> Surface {
        let mut shared = self.shared.borrow_mut();
        let index = shared.next_surface;
        shared.next_surface += 1;
        let clean_id = clean(id, 80);
        let clean_user = clean(user, 80);
        let clean_kind = if is_kind(kind) { kind } else { "chip" };
        shared
            .surface_meta
            .insert(index, (clean_id.clone(), clean_kind.to_string()));
        if !shared.user_budgets.contains_key(&clean_user) {
            shared.user_budgets.insert(
                clean_user.clone(),
                UserBudget {
                    minute_start: now,
                    minute_count: 0,
                    session_count: 0,
                },
            );
        }
        let default_enabled = match enabled {
            Some(value) => value,
            None => match shared.store.get(STORAGE_KEY) {
                Some(value) => value != "0",
                None => true,
            },
        };
        drop(shared);
        Surface {
            shared: Rc::clone(&self.shared),
            index,
            id: clean_id,
            kind: clean_kind.to_string(),
            locale: clean(locale, 20),
            limits,
            now,
            enabled: default_enabled,
            user: clean_user,
            budget: LocalBudget {
                last_at: 0.0,
                failures: 0,
                backoff_until: 0.0,
            },
            last_request: None,
            undo_stack: Vec::new(),
            last_provider_input: String::new(),
        }
    }
}

impl Surface {
    pub fn set_now(&mut self, now: f64) {
        self.now = now;
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn locale(&self) -> &str {
        &self.locale
    }

    fn emit_shared(shared: &mut Shared, index: usize, event_type: &str, extra: Value) {
        let (surface, kind) = match shared.surface_meta.get(&index) {
            Some((surface, kind)) => (surface.clone(), kind.clone()),
            None => (String::new(), String::new()),
        };
        let mut detail = Map::new();
        detail.insert("surface".to_string(), Value::String(surface));
        detail.insert("kind".to_string(), Value::String(kind));
        detail.insert("type".to_string(), Value::String(event_type.to_string()));
        if let Value::Object(extra_map) = extra {
            for (key, value) in extra_map {
                detail.insert(key, value);
            }
        }
        shared.events.push(Value::Object(detail));
    }

    fn emit(&self, event_type: &str, extra: Value) {
        let mut shared = self.shared.borrow_mut();
        Self::emit_shared(&mut shared, self.index, event_type, extra);
    }

    fn cancel_active(&mut self, reason: &str) -> bool {
        let removed = self.shared.borrow_mut().actives.remove(&self.index);
        if removed.is_none() {
            return false;
        }
        self.emit("cancel", json!({ "reason": reason }));
        true
    }

    fn blocked_reason(&self, at: f64) -> String {
        let mut shared = self.shared.borrow_mut();
        if !self.enabled {
            return "disabled".to_string();
        }
        if shared.document_hidden {
            return "hidden".to_string();
        }
        let local = self.budget.clone();
        if at < local.backoff_until {
            return "backoff".to_string();
        }
        let limits = self.limits.clone();
        if let Some(budget) = shared.user_budgets.get_mut(&self.user) {
            if at - budget.minute_start >= limits.minute_window_ms {
                budget.minute_start = at;
                budget.minute_count = 0;
            }
            if budget.minute_count >= limits.requests_per_minute {
                return "budget".to_string();
            }
            if budget.session_count >= limits.requests_per_session {
                return "budget".to_string();
            }
        }
        if local.last_at != 0.0 && at - local.last_at < limits.min_interval_ms {
            return "throttled".to_string();
        }
        String::new()
    }

    fn consume(&mut self, at: f64) {
        let mut shared = self.shared.borrow_mut();
        if let Some(budget) = shared.user_budgets.get_mut(&self.user) {
            budget.minute_count += 1;
            budget.session_count += 1;
        }
        self.budget.last_at = at;
    }

    fn output(&self, mode: &ProviderMode, format: &str) -> Result<(String, Vec<String>), String> {
        match mode {
            ProviderMode::Text(text) => {
                if format == "list" {
                    return Err("text provider for list".to_string());
                }
                let value = clean(text, self.limits.max_output);
                Ok((value, Vec::new()))
            }
            ProviderMode::List(values) => {
                let refs: Vec<&str> = values.iter().map(String::as_str).collect();
                let cleaned = Api::normalize_suggestions(&refs, 6);
                Ok((String::new(), cleaned))
            }
            ProviderMode::Error | ProviderMode::Deferred => Ok((String::new(), Vec::new())),
        }
    }

    fn finish_success(
        &mut self,
        token: &PendingToken,
        mode: &ProviderMode,
        format: &str,
    ) -> Outcome {
        let active = {
            let mut shared = self.shared.borrow_mut();
            match shared.actives.get(&self.index) {
                Some(active) if active.seq == token.seq => shared.actives.remove(&self.index),
                _ => None,
            }
        };
        let active = match active {
            Some(value) => value,
            None => return Outcome::simple("stale"),
        };
        let latency = (self.now - active.started_at).max(0.0);
        self.budget.failures = 0;
        let extra = json!({
            "seq": token.seq,
            "status": "ok",
            "latencyMs": latency
        });
        self.emit("result", extra);
        match self.output(mode, format) {
            Ok((value, values)) => {
                let ok = if format == "list" {
                    !values.is_empty()
                } else {
                    !value.is_empty()
                };
                if !ok {
                    return Outcome {
                        status: "empty".to_string(),
                        value: String::new(),
                        values: Vec::new(),
                        failures: 0,
                        backoff_ms: 0.0,
                    };
                }
                Outcome {
                    status: "ok".to_string(),
                    value,
                    values,
                    failures: 0,
                    backoff_ms: 0.0,
                }
            }
            Err(_) => Outcome::simple("error"),
        }
    }

    fn finish_error(&mut self, token: &PendingToken) -> Outcome {
        let active = {
            let mut shared = self.shared.borrow_mut();
            match shared.actives.get(&self.index) {
                Some(active) if active.seq == token.seq => shared.actives.remove(&self.index),
                _ => None,
            }
        };
        let active = match active {
            Some(value) => value,
            None => return Outcome::simple("stale"),
        };
        let latency = (self.now - active.started_at).max(0.0);
        self.budget.failures += 1;
        let exponent = (self.budget.failures.saturating_sub(1)) as i32;
        let raw_delay = self.limits.backoff_ms * 2_f64.powi(exponent);
        let delay = raw_delay.min(self.limits.max_backoff_ms);
        self.budget.backoff_until = self.now + delay;
        let failures = self.budget.failures;
        self.emit(
            "error",
            json!({
                "seq": token.seq,
                "failures": failures,
                "backoffMs": delay,
                "latencyMs": latency
            }),
        );
        Outcome {
            status: "error".to_string(),
            value: String::new(),
            values: Vec::new(),
            failures,
            backoff_ms: delay,
        }
    }

    fn start_request(
        &mut self,
        prompt: &str,
        key: &str,
        format: &str,
        mode: ProviderMode,
    ) -> RequestCall {
        let focused_other = {
            let shared = self.shared.borrow();
            shared.focused.filter(|index| *index != self.index)
        };
        if let Some(other) = focused_other {
            let removed = self.shared.borrow_mut().actives.remove(&other);
            if removed.is_some() {
                let mut shared = self.shared.borrow_mut();
                Self::emit_shared(
                    &mut shared,
                    other,
                    "cancel",
                    json!({ "reason": "superseded" }),
                );
            }
        }
        self.shared.borrow_mut().focused = Some(self.index);
        self.cancel_active("superseded");
        let at = self.now;
        let reason = self.blocked_reason(at);
        if !reason.is_empty() {
            self.emit("blocked", json!({ "reason": reason }));
            return RequestCall::Completed(Outcome::simple(&reason));
        }
        let cleaned = clean(prompt, self.limits.max_input);
        if cleaned.is_empty() {
            return RequestCall::Completed(Outcome::simple("empty"));
        }
        let clean_key = clean(key, 160);
        let seq = {
            let mut shared = self.shared.borrow_mut();
            shared.sequence += 1;
            shared.sequence
        };
        self.consume(at);
        self.shared
            .borrow_mut()
            .actives
            .insert(self.index, ActiveRequest { seq, started_at: at });
        self.last_request = Some(RequestSnapshot {
            prompt: cleaned.clone(),
            key: clean_key.clone(),
            format: format.to_string(),
            provider_mode: mode.clone(),
        });
        self.emit(
            "request",
            json!({
                "seq": seq,
                "key": clean_key,
                "inputLength": cleaned.chars().count(),
                "locale": self.locale
            }),
        );
        self.last_provider_input = cleaned;
        let token = PendingToken {
            surface_index: self.index,
            seq,
        };
        match mode {
            ProviderMode::Deferred => RequestCall::Pending(token),
            ProviderMode::Error => {
                let outcome = self.finish_error(&token);
                RequestCall::Completed(outcome)
            }
            _ => {
                let outcome = self.finish_success(&token, &mode, format);
                RequestCall::Completed(outcome)
            }
        }
    }

    pub fn request_text(&mut self, prompt: &str, provider: &str) -> RequestCall {
        self.start_request(prompt, "", "text", ProviderMode::Text(provider.to_string()))
    }

    pub fn request_list(&mut self, prompt: &str, provider: Vec<String>) -> RequestCall {
        self.start_request(prompt, "", "list", ProviderMode::List(provider))
    }

    pub fn request_deferred(&mut self, prompt: &str) -> RequestCall {
        self.start_request(prompt, "", "text", ProviderMode::Deferred)
    }

    pub fn request_error(&mut self, prompt: &str) -> RequestCall {
        self.start_request(prompt, "", "text", ProviderMode::Error)
    }

    pub fn resolve_text(&mut self, token: &PendingToken, provider: &str) -> Outcome {
        if token.surface_index != self.index {
            return Outcome::simple("stale");
        }
        self.finish_success(token, &ProviderMode::Text(provider.to_string()), "text")
    }

    pub fn resolve_error(&mut self, token: &PendingToken) -> Outcome {
        if token.surface_index != self.index {
            return Outcome::simple("stale");
        }
        self.finish_error(token)
    }

    pub fn budget_failures(&self) -> usize {
        self.budget.failures
    }

    pub fn apply(&mut self, mut edit: Edit) -> bool {
        if !(edit.apply)() {
            return false;
        }
        let label = clean(&edit.label, 80);
        self.undo_stack.push((edit.revert, label.clone()));
        if self.undo_stack.len() > 20 {
            self.undo_stack.remove(0);
        }
        self.emit("apply", json!({ "label": label }));
        true
    }

    pub fn undo(&mut self) -> bool {
        let (mut revert, label) = match self.undo_stack.pop() {
            Some(entry) => entry,
            None => return false,
        };
        revert();
        self.emit("undo", json!({ "label": label }));
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn is_active(&self) -> bool {
        self.shared.borrow().actives.contains_key(&self.index)
    }

    pub fn dismiss(&mut self) -> bool {
        self.cancel_active("dismissed")
    }

    pub fn set_enabled(&mut self, value: bool) -> bool {
        self.enabled = value;
        if !value {
            self.cancel_active("disabled");
        }
        value
    }
}
