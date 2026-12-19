use serde_json::Value;
use std::collections::HashMap;

use super::dom::Dom;

const DEFAULT_TAB: &str = "tab-default";
pub(super) const DONE_LINGER_MS: u64 = 1600;
pub(super) const DEDUPE_MS: u64 = 60000;

#[derive(Clone, Default)]
pub(super) struct TurnOpts {
    pub(super) tab_id: Option<String>,
    pub(super) session_id: Option<String>,
    pub(super) pane: Option<usize>,
    pub(super) content: Option<String>,
    pub(super) reasoning: Option<String>,
}

impl TurnOpts {
    pub(super) fn tab(tab_id: &str) -> Self {
        Self {
            tab_id: Some(tab_id.to_string()),
            ..Self::default()
        }
    }

    pub(super) fn tab_pane(tab_id: &str, pane: usize) -> Self {
        Self {
            tab_id: Some(tab_id.to_string()),
            pane: Some(pane),
            ..Self::default()
        }
    }

    pub(super) fn session(session_id: &str) -> Self {
        Self {
            session_id: Some(session_id.to_string()),
            ..Self::default()
        }
    }

    pub(super) fn content(content: &str) -> Self {
        Self {
            content: Some(content.to_string()),
            ..Self::default()
        }
    }

    pub(super) fn tab_content(tab_id: &str, content: &str) -> Self {
        Self {
            tab_id: Some(tab_id.to_string()),
            content: Some(content.to_string()),
            ..Self::default()
        }
    }

    pub(super) fn tab_id(&self) -> String {
        self.tab_id
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_TAB.to_string())
    }
}

#[derive(Clone)]
pub(super) struct Turn {
    pub(super) id: String,
    pub(super) tab_id: String,
    pub(super) session_id: String,
    pub(super) text: String,
    pub(super) state: String,
    pub(super) frames: u32,
    pub(super) container: Option<usize>,
    pub(super) el: Option<usize>,
}

#[derive(Clone)]
pub(super) struct Ended {
    pub(super) tab_id: String,
    pub(super) content: String,
    pub(super) reasoning: String,
    pub(super) at: u64,
}

pub(super) struct Engine {
    pub(super) dom: Dom,
    pub(super) turns: HashMap<String, Turn>,
    pub(super) lingering: Vec<Turn>,
    pub(super) seq: u64,
    pub(super) now_ms: u64,
    pub(super) last_started_at: u64,
    pub(super) last_ended: Option<Ended>,
    pub(super) current_session_id: String,
    pub(super) ws_ready: bool,
    pub(super) sent: Vec<Value>,
    pub(super) doc_root: Option<usize>,
    pub(super) cancelled_at: Option<u64>,
}

impl Engine {
    pub(super) fn new() -> Self {
        Self {
            dom: Dom::new(),
            turns: HashMap::new(),
            lingering: Vec::new(),
            seq: 0,
            now_ms: 1_000_000,
            last_started_at: 0,
            last_ended: None,
            current_session_id: "session-1".to_string(),
            ws_ready: false,
            sent: Vec::new(),
            doc_root: None,
            cancelled_at: None,
        }
    }

    pub(super) fn mount_messages(&mut self) -> usize {
        let messages = self.dom.create("div");
        self.dom.nodes[messages].id = "messages".to_string();
        self.doc_root = Some(messages);
        messages
    }

    pub(super) fn set_ws_ready(&mut self) {
        self.ws_ready = true;
    }

    pub(super) fn resolve_container(&self, opts: &TurnOpts) -> Option<usize> {
        if let Some(pane) = opts.pane {
            if let Some(inner) = self.dom.query_selector(pane, ".chat-pane-messages") {
                return Some(inner);
            }
            if self.dom.nodes[pane].id == "messages" {
                return Some(pane);
            }
        }
        self.doc_root
    }

    pub(super) fn build_indicator(&mut self) -> usize {
        let wrap = self.dom.create("div");
        self.dom.nodes[wrap].id = "thinking-indicator".to_string();
        self.dom.nodes[wrap].class = "message bot".to_string();
        let content = self.dom.create_class("div", "message-content bot-message");
        let indicator = self.dom.create_class("div", "thinking-indicator");
        self.dom.set_attr(indicator, "role", "status");
        self.dom.set_attr(indicator, "aria-live", "polite");
        let spinner = self.dom.create_class("span", "thinking-spinner");
        self.dom.set_attr(spinner, "aria-hidden", "true");
        let text = self.dom.create_class("span", "thinking-label");
        let elapsed = self.dom.create_class("span", "thinking-elapsed");
        self.dom.set_attr(elapsed, "aria-hidden", "true");
        self.dom.set_text(elapsed, "0s");
        let stop = self.dom.create_class("button", "thinking-stop");
        self.dom.nodes[stop].input_type = "button".to_string();
        self.dom.nodes[stop].title = "Stop".to_string();
        self.dom.set_text(stop, "Stop");
        let retry = self.dom.create_class("button", "thinking-retry");
        self.dom.nodes[retry].input_type = "button".to_string();
        self.dom.nodes[retry].title = "Retry".to_string();
        self.dom.set_text(retry, "Retry");
        let hint = self.dom.create_class("span", "thinking-hint");
        self.dom.nodes[hint]
            .style
            .insert("display".to_string(), "none".to_string());
        self.dom.set_text(
            hint,
            "The model is slow to answer — you can Stop and try again.",
        );
        for child in [spinner, text, elapsed, hint, stop, retry] {
            self.dom.append(indicator, child);
        }
        self.dom.append(content, indicator);
        self.dom.append(wrap, content);
        wrap
    }

    pub(super) fn indicator(&mut self, turn: &mut Turn) -> Option<usize> {
        let mut container = turn.container;
        if container.is_none() {
            container = self.resolve_container(&TurnOpts::default());
            turn.container = container;
        }
        let container_id = container?;
        let mut el = self.dom.query_selector(container_id, "#thinking-indicator");
        if el.is_none() {
            let built = self.build_indicator();
            self.dom.append(container_id, built);
            el = Some(built);
        } else if let Some(existing) = el {
            if self.dom.last_element_child(container_id) != Some(existing) {
                self.dom.append(container_id, existing);
            }
        }
        let el = el?;
        turn.el = Some(el);
        self.dom.set_attr(el, "data-turn-id", &turn.id);
        self.dom.set_attr(el, "data-turn-state", &turn.state);
        self.dom.nodes[container_id]
            .dataset
            .insert("turnState".to_string(), turn.state.clone());
        Some(el)
    }

    pub(super) fn paint(&mut self, turn: &mut Turn, text: &str, extra_class: Option<&str>) {
        let el = match self.indicator(turn) {
            Some(el) => el,
            None => return,
        };
        if let Some(indicator) = self.dom.query_selector(el, ".thinking-indicator") {
            for class in ["thinking-slow", "thinking-error", "thinking-done"] {
                self.dom.remove_class(indicator, class);
            }
            if let Some(extra) = extra_class {
                self.dom.add_class(indicator, extra);
            }
        }
        if let Some(label) = self.dom.query_selector(el, ".thinking-label") {
            self.dom.set_text(label, text);
        }
        let ended = turn.state == "done" || turn.state == "error" || turn.state == "cancelled";
        if let Some(elapsed) = self.dom.query_selector(el, ".thinking-elapsed") {
            self.dom.nodes[elapsed].style.insert(
                "display".to_string(),
                if ended { "none" } else { "" }.to_string(),
            );
        }
        if let Some(stop) = self.dom.query_selector(el, ".thinking-stop") {
            self.dom.nodes[stop].style.insert(
                "display".to_string(),
                if ended { "none" } else { "" }.to_string(),
            );
        }
        if let Some(retry) = self.dom.query_selector(el, ".thinking-retry") {
            self.dom.nodes[retry].style.insert(
                "display".to_string(),
                if turn.state == "error" { "" } else { "none" }.to_string(),
            );
        }
        self.dom.set_attr(el, "data-turn-state", &turn.state);
        if let Some(container) = turn.container {
            self.dom.nodes[container]
                .dataset
                .insert("turnState".to_string(), turn.state.clone());
        }
    }

    pub(super) fn remove_turn_el(&mut self, turn: &mut Turn) {
        if let Some(el) = turn.el.take() {
            self.dom.remove(el);
        }
    }

    pub(super) fn note(&mut self, tab: &str) {
        if let Some(turn) = self.turns.get_mut(tab) {
            turn.frames += 1;
        }
    }

    pub(super) fn active(&self, opts: &TurnOpts) -> Option<&Turn> {
        self.turns.get(&opts.tab_id())
    }

    pub(super) fn state(&self, opts: &TurnOpts) -> String {
        self.active(opts)
            .map(|turn| turn.state.clone())
            .unwrap_or_else(|| "idle".to_string())
    }
}
