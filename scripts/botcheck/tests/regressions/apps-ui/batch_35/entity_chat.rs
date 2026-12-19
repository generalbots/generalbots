use crate::apps_ui::batch_35::folder_root::support::{between, read};
use regex::Regex;
use std::collections::BTreeMap;
const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
#[derive(Clone, Default)]
struct Store {
    data: BTreeMap<String, String>,
}
impl Store {
    fn new() -> Self {
        Self::default()
    }
    fn get(&self, key: &str) -> Option<&str> {
        self.data.get(key).map(String::as_str)
    }
    fn set(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq)]
struct Payload {
    source: String,
    context: String,
    question: String,
    docs_improve_anchor: Option<String>,
}
#[derive(Clone, Default)]
struct Entity {
    kind: String,
    id: String,
    name: String,
}
#[derive(Clone, Default)]
struct HandoffOptions {
    draft_key: Option<String>,
    draft_store: bool,
    placement: Option<String>,
    entity: Option<Entity>,
    no_mention: bool,
    docs_improve_anchor: Option<String>,
    check_access: Option<String>,
}
#[derive(Clone)]
struct Toast {
    title: String,
    message: String,
    kind: String,
    retry_id: Option<usize>,
}
#[derive(Clone)]
struct RetryAction {
    id: usize,
    source: String,
    context: String,
    question: String,
    options: HandoffOptions,
}
struct UnavailableOffer {
    payload: Payload,
    retry: RetryAction,
}
struct HandoffResult {
    ok: bool,
    reason: Option<String>,
    unavailable: Option<UnavailableOffer>,
}
struct Deferred {
    sequence: usize,
    payload: Payload,
    options: HandoffOptions,
}
struct Input {
    value: String,
    docs_anchor: Option<String>,
}
struct Model {
    window_manager: bool,
    input: Option<Input>,
    input_focused: bool,
    opened: usize,
    opened_with: Option<String>,
    open_windows_chat: bool,
    chat_ask_about: bool,
    toasts: Vec<Toast>,
    dispatched: Vec<Payload>,
    handoff_sequence: usize,
    deferred: Vec<Deferred>,
    bound_key: Option<String>,
    bound_store: bool,
    send_calls: u32,
}
fn take_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}
fn sanitize(text: &str, keep_at_angle: bool) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let code = ch as u32;
        let control = code <= 0x1f || code == 0x7f;
        let bidi = (0x202a..=0x202e).contains(&code) || (0x2066..=0x2069).contains(&code);
        let marked = !keep_at_angle && (ch == '@' || ch == '<' || ch == '>');
        if control || bidi || marked {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn context_line(value: &str) -> String {
    take_chars(&sanitize(value, false), 240)
}
fn valid_anchor(value: &str) -> bool {
    match Regex::new(r"^docs-improve-\d+$") {
        Ok(re) => re.is_match(value),
        Err(_) => false,
    }
}

fn question_line(value: &str) -> String {
    take_chars(&sanitize(value, true), 240)
}
fn valid_reference(kind: &str, id: &str) -> bool {
    let kinds = [
        "app", "account", "contact", "lead", "deal", "opportunity", "person", "employee",
        "quote", "order", "campaign", "event", "approval", "invoice", "product", "price_list",
        "source", "metric", "list", "template",
    ];
    if !kinds.contains(&kind) {
        return false;
    }
    let excluded = ["chat", "vault", "login", "auth", "terminal", "browser"];
    if kind == "app" && excluded.contains(&id) {
        return false;
    }
    !id.is_empty()
        && id.len() <= 120
        && id.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-'))
}
impl Model {
    fn new(chat_open: bool, draft: Option<&str>, window_manager: bool) -> Self {
        let input = if chat_open {
            Some(Input { value: draft.unwrap_or("").to_string(), docs_anchor: None })
        } else {
            None
        };
        Self {
            window_manager,
            input,
            input_focused: false,
            opened: 0,
            opened_with: None,
            open_windows_chat: false,
            chat_ask_about: false,
            toasts: Vec::new(),
            dispatched: Vec::new(),
            handoff_sequence: 0,
            deferred: Vec::new(),
            bound_key: None,
            bound_store: false,
            send_calls: 0,
        }
    }
    fn mount_chat(&mut self, value: &str) {
        if self.input.is_none() {
            self.input = Some(Input { value: value.to_string(), docs_anchor: None });
        }
    }
    fn open_window(&mut self) {
        self.window_manager = true;
        self.open_windows_chat = false;
    }
    fn input_value(&self) -> &str {
        self.input.as_ref().map_or("", |input| input.value.as_str())
    }
    fn input_has_question_once(&self, question: &str) -> bool {
        let value = self.input_value();
        let first = value.find(question);
        let last = value.rfind(question);
        first.is_some() && first == last
    }
    fn set_input_value(&mut self, value: &str) {
        if let Some(input) = self.input.as_mut() {
            input.value = value.to_string();
        }
    }
    fn append_input(&mut self, store: &mut Store, suffix: &str) {
        if let Some(input) = self.input.as_mut() {
            input.value.push_str(suffix);
        }
        self.input_event(store);
    }
    fn input_event(&mut self, store: &mut Store) {
        if !self.bound_store {
            return;
        }
        if let Some(key) = self.bound_key.clone() {
            if let Some(input) = self.input.as_ref() {
                let value = input.value.clone();
                if !value.trim().is_empty() {
                    store.set(&key, &value);
                } else {
                    store.data.remove(&key);
                }
            }
        }
    }
    fn focus_input(&mut self) {
        self.input_focused = true;
    }
    fn focus_chat(&mut self) {
        if !self.window_manager {
            return;
        }
        if !self.open_windows_chat {
            self.opened += 1;
            self.opened_with = Some("chat".to_string());
            self.open_windows_chat = true;
        }
    }
    fn make_reference(&self, entity: &Entity, question: &str, context: &str, no_mention: bool) -> Option<String> {
        if !valid_reference(&entity.kind, &entity.id) {
            return None;
        }
        let raw_name = if entity.name.is_empty() { &entity.id } else { &entity.name };
        let label = take_chars(&sanitize(raw_name, false), 100);
        let label = if label.is_empty() { entity.id.clone() } else { label };
        let marker = if no_mention { String::new() } else { format!("@{}:{}", entity.kind, label) };
        let mut prompt = take_chars(question, 240);
        let context = context_line(context);
        if !context.is_empty() {
            if !prompt.is_empty() {
                prompt.push('\n');
            }
            prompt.push_str(&format!("Context: {context}"));
        }
        let text = if marker.is_empty() { prompt } else { format!("{marker} {prompt}") };
        Some(text)
    }
    fn draft_from_payload(&self, payload: &Payload, opts: &HandoffOptions) -> String {
        let Some(entity) = opts.entity.as_ref() else {
            return String::new();
        };
        self.make_reference(entity, &payload.question, &payload.context, opts.no_mention)
            .unwrap_or_default()
    }
    fn insert_draft(&mut self, store: &mut Store, text: &str, opts: &HandoffOptions) -> bool {
        let key = if opts.draft_store {
            opts.draft_key.as_ref().map(|value| take_chars(value, 120))
        } else {
            None
        };
        if let Some(key_value) = key.clone() {
            self.bound_key = Some(key_value);
            self.bound_store = true;
        }
        let previous = self.input_value().to_string();
        let mut insert = text.to_string();
        if previous.trim().is_empty() {
            if let Some(key_value) = key.as_ref() {
                if let Some(saved) = store.get(key_value) {
                    if !saved.is_empty() {
                        insert = saved.to_string();
                    }
                }
            }
        }
        if insert.is_empty() {
            self.focus_input();
            return false;
        }
        if previous.contains(insert.as_str()) {
            self.focus_input();
            return false;
        }
        let next = if previous.trim().is_empty() {
            insert
        } else {
            let placement = opts.placement.clone().unwrap_or_else(|| {
                if opts.entity.is_some() { "below".to_string() } else { "above".to_string() }
            });
            if placement == "above" {
                format!("{insert}\n{previous}")
            } else {
                format!("{}\n{insert}", previous.trim_end())
            }
        };
        if let Some(input) = self.input.as_mut() {
            input.value = next;
        }
        self.input_event(store);
        if let Some(key_value) = key.as_ref() {
            if opts.draft_store {
                let value = self.input_value().to_string();
                if !value.trim().is_empty() {
                    store.set(key_value, &value);
                }
            }
        }
        self.focus_input();
        true
    }
    fn deliver(&mut self, store: &mut Store, payload: &Payload, opts: &HandoffOptions) -> bool {
        if self.input.is_none() {
            return false;
        }
        if let Some(anchor) = payload.docs_improve_anchor.as_ref() {
            if let Some(input) = self.input.as_mut() {
                input.docs_anchor = Some(anchor.clone());
            }
        }
        if self.chat_ask_about {
            self.dispatched.push(payload.clone());
            self.focus_chat();
            return true;
        }
        let text = self.draft_from_payload(payload, opts);
        let text = if text.is_empty() {
            let line = if payload.context.is_empty() {
                String::new()
            } else {
                format!("Context: {}", payload.context)
            };
            [line, payload.question.clone()]
                .into_iter()
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            text
        };
        if !text.is_empty() {
            self.insert_draft(store, &text, opts);
        } else {
            self.focus_input();
        }
        self.focus_chat();
        true
    }
    fn make_retry(&self, id: usize, source: &str, context: &str, question: &str, opts: &HandoffOptions) -> RetryAction {
        RetryAction {
            id,
            source: source.to_string(),
            context: context.to_string(),
            question: question.to_string(),
            options: opts.clone(),
        }
    }
    fn handoff(
        &mut self,
        store: &mut Store,
        source: &str,
        context: &str,
        question: &str,
        opts: HandoffOptions,
    ) -> HandoffResult {
        let anchor = opts
            .docs_improve_anchor
            .as_ref()
            .filter(|value| valid_anchor(value.as_str()))
            .cloned();
        let payload = Payload {
            source: take_chars(&context_line(source), 120),
            context: context_line(context),
            question: question_line(question),
            docs_improve_anchor: anchor,
        };
        if payload.context.is_empty() && payload.question.is_empty() {
            return HandoffResult {
                ok: false,
                reason: Some("Write a question first.".to_string()),
                unavailable: None,
            };
        }
        if let Some(message) = opts.check_access.as_ref() {
            return HandoffResult {
                ok: false,
                reason: Some(message.clone()),
                unavailable: None,
            };
        }
        self.handoff_sequence += 1;
        let sequence = self.handoff_sequence;
        if self.deliver(store, &payload, &opts) {
            return HandoffResult { ok: true, reason: None, unavailable: None };
        }
        if !self.window_manager {
            let retry = self.make_retry(sequence, source, context, question, &opts);
            self.toasts.push(Toast {
                title: "Chat".to_string(),
                message: "Chat is not available here. Your question was kept.".to_string(),
                kind: "error".to_string(),
                retry_id: Some(retry.id),
            });
            return HandoffResult {
                ok: false,
                reason: Some("Service unavailable".to_string()),
                unavailable: Some(UnavailableOffer { payload, retry }),
            };
        }
        self.focus_chat();
        self.deferred.push(Deferred { sequence, payload, options: opts });
        HandoffResult { ok: true, reason: None, unavailable: None }
    }
    fn flush(&mut self, store: &mut Store) {
        let pending = std::mem::take(&mut self.deferred);
        for item in pending {
            if item.sequence != self.handoff_sequence {
                continue;
            }
            self.deliver(store, &item.payload, &item.options);
        }
    }
    fn retry(&mut self, store: &mut Store, retry: &RetryAction) -> HandoffResult {
        self.handoff(store, &retry.source, &retry.context, &retry.question, retry.options.clone())
    }
}

#[cfg(test)]
#[path = "entity_chat_tests.rs"]
mod tests;
