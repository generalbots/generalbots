//! Pure-Rust mirror of the chat-mobile harness and scroll helpers used by the
//! Node `vm` tests in botui/ui/suite/tests/webtest-ui-chat-mobile/. It keeps
//! the fixed clock/session constants, the shared engine state, and the scroll
//! pinning/listener model without spawning Node or executing JavaScript.

use std::collections::{BTreeMap, BTreeSet};

pub const FIXED_NOW: i64 = 1_768_478_400_000;
pub const FIXED_UID: &str = "2516-fixed-session";
pub const GAP: i64 = 16;
pub const ENABLE_AT: usize = 120;
pub const WINDOW: usize = 80;
pub const BUFFER: usize = 20;
pub const MAX_LIVE: usize = 140;
pub const CLIENT_HEIGHT: i64 = 800;

pub const MODULES: &[&str] = &[
    "chat/messages/10_scroll.js",
    "chat/messages/15_virtualize.js",
    "chat/messages/20_persist.js",
    "chat/messages/70a_stream_reconcile.js",
    "chat/messages/70_stream.js",
];

#[derive(Clone, Debug)]
pub struct Message {
    pub id: String,
    pub kind: String,
    pub h: i64,
    pub offset_height: i64,
    pub live: bool,
    pub connected: bool,
    pub pinned: bool,
    pub content: String,
    pub aria_hidden: bool,
    pub aria_busy: bool,
}

#[derive(Clone, Debug)]
pub enum Slot {
    Message(String),
    Placeholder { index: usize, height: i64 },
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub sender: String,
    pub content: String,
    pub ts: i64,
}

#[derive(Clone, Debug)]
pub struct Interval {
    pub id: i64,
    pub at: i64,
    pub every: i64,
    pub end: i64,
    pub intent_at: i64,
}

#[derive(Clone, Debug)]
pub struct ScrollCall {
    pub top: i64,
    pub behavior: String,
}

#[derive(Clone, Debug)]
pub struct Marker {
    pub id: String,
    pub live: bool,
}

pub struct Engine {
    pub messages: Vec<Message>,
    pub order: Vec<String>,
    pub container: Vec<Slot>,
    pub enabled: bool,
    pub suppress_persist: bool,
    pub append_target: Option<String>,
    pub scroll_top: i64,
    pub client_height: i64,
    pub is_streaming: bool,
    pub streaming_message_id: Option<String>,
    pub current_streaming_content: String,
    pub current_reasoning: String,
    pub streaming_buffer: String,
    pub is_user_at_bottom: bool,
    pub pending_response_at: i64,
    pub chat_busy: bool,
    pub now: i64,
    pub fixed_now: i64,
    pub session_id: String,
    pub store: BTreeMap<String, Vec<HistoryEntry>>,
    pub pin_cancel_at: i64,
    pub intervals: Vec<Interval>,
    pub next_timer_id: i64,
    pub turn_calls: Vec<String>,
    pub scroll_calls: Vec<ScrollCall>,
    pub button_visible: bool,
    pub reader_intent_attached: bool,
    pub listener_types: BTreeSet<String>,
    pub active_raf: usize,
    pub follow_active: bool,
    pub follow_cancelled: bool,
    pub follow_end: i64,
    pub markers_overlay: bool,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            messages: Vec::new(),
            order: Vec::new(),
            container: Vec::new(),
            enabled: false,
            suppress_persist: false,
            append_target: None,
            scroll_top: 0,
            client_height: CLIENT_HEIGHT,
            is_streaming: false,
            streaming_message_id: None,
            current_streaming_content: String::new(),
            current_reasoning: String::new(),
            streaming_buffer: String::new(),
            is_user_at_bottom: true,
            pending_response_at: 0,
            chat_busy: false,
            now: FIXED_NOW,
            fixed_now: FIXED_NOW,
            session_id: FIXED_UID.to_string(),
            store: BTreeMap::new(),
            pin_cancel_at: 0,
            intervals: Vec::new(),
            next_timer_id: 0,
            turn_calls: Vec::new(),
            scroll_calls: Vec::new(),
            button_visible: false,
            reader_intent_attached: false,
            listener_types: BTreeSet::new(),
            active_raf: 0,
            follow_active: false,
            follow_cancelled: false,
            follow_end: 0,
            markers_overlay: false,
        }
    }

    pub fn transcript(count: usize, height: i64) -> Self {
        let mut engine = Self::new();
        for i in 0..count {
            let id = format!("msg-{i}");
            let kind = if i % 2 == 1 { "bot" } else { "user" };
            engine.messages.push(Message {
                id: id.clone(),
                kind: kind.to_string(),
                h: height,
                offset_height: height,
                live: true,
                connected: true,
                pinned: false,
                content: String::new(),
                aria_hidden: false,
                aria_busy: false,
            });
            engine.order.push(id.clone());
            engine.container.push(Slot::Message(id));
        }
        engine
    }

    pub fn windowed(count: usize, height: i64) -> Self {
        let mut engine = Self::transcript(count, height);
        engine.register_all();
        engine.scroll_top = engine.scroll_height() - engine.client_height;
        engine.maybe_enable();
        engine.force_update();
        engine.flush_raf();
        engine
    }

    pub fn message(&self, id: &str) -> Option<&Message> {
        self.messages.iter().find(|m| m.id == id)
    }

    pub fn message_mut(&mut self, id: &str) -> Option<&mut Message> {
        self.messages.iter_mut().find(|m| m.id == id)
    }

    pub fn dom_connected_by_id(&self, id: &str) -> Option<&Message> {
        match self.message(id) {
            Some(m) if m.connected => Some(m),
            _ => None,
        }
    }

    pub fn scroll_to_bottom(&mut self, animate: bool) {
        if animate {
            self.scroll_calls.push(ScrollCall {
                top: self.scroll_height(),
                behavior: "smooth".to_string(),
            });
        } else {
            self.scroll_top = self.scroll_height();
        }
    }

    pub fn snap_to_bottom(&mut self) {
        self.scroll_top = self.scroll_height();
    }

    pub fn attach_reader_intent(&mut self) {
        if self.reader_intent_attached {
            return;
        }
        self.reader_intent_attached = true;
        for name in ["wheel", "touchstart", "pointerdown", "mousedown", "keydown", "scroll"] {
            self.listener_types.insert(name.to_string());
        }
    }

    pub fn dispatch_event(&mut self, event_type: &str) {
        let marks_intent = matches!(
            event_type,
            "wheel" | "touchstart" | "pointerdown" | "mousedown" | "keydown"
        );
        if marks_intent && self.reader_intent_attached {
            self.pin_cancel_at = self.now;
        }
        if self.follow_active
            && matches!(event_type, "wheel" | "touchstart" | "pointerdown" | "keydown")
        {
            self.follow_active = false;
            self.follow_cancelled = true;
        }
        if event_type == "scroll" && self.reader_intent_attached {
            let pending = self.pending_response_at != 0 || self.is_streaming;
            if !pending && !self.is_user_at_bottom {
                self.pin_cancel_at = self.now;
            }
        }
    }

    pub fn stick_to_bottom(&mut self, duration: i64) {
        if !self.is_user_at_bottom {
            return;
        }
        if !self.intervals.is_empty() {
            self.intervals.clear();
        }
        self.next_timer_id += 1;
        self.intervals.push(Interval {
            id: self.next_timer_id,
            at: self.now + 120,
            every: 120,
            end: self.now + duration,
            intent_at: self.pin_cancel_at,
        });
    }

    pub fn stick_timer_id(&self) -> Option<i64> {
        self.intervals.first().map(|interval| interval.id)
    }

    pub fn active_intervals(&self) -> usize {
        self.intervals.len()
    }

    pub fn advance(&mut self, ms: i64) {
        self.now += ms;
        let due: Vec<i64> = self
            .intervals
            .iter()
            .filter(|interval| interval.at <= self.now)
            .map(|interval| interval.id)
            .collect();
        for id in due {
            let params = match self.intervals.iter().find(|it| it.id == id) {
                Some(it) => {
                    let next_at = if it.every > 0 { it.at + it.every } else { it.at };
                    Some((next_at, it.end, it.intent_at))
                }
                None => None,
            };
            let (new_at, end, intent_at) = match params {
                Some(values) => values,
                None => continue,
            };
            if let Some(it) = self.intervals.iter_mut().find(|it| it.id == id) {
                it.at = new_at;
            }
            if self.pin_cancel_at > intent_at
                || !self.is_user_at_bottom
                || self.suppress_persist
            {
                self.intervals.retain(|it| it.id != id);
                continue;
            }
            self.scroll_top = self.scroll_height();
            if self.now > end {
                self.intervals.retain(|it| it.id != id);
            }
        }
    }

    pub fn follow_live_edge(&mut self, max_ms: i64) {
        self.attach_reader_intent();
        self.follow_end = self.now + max_ms;
        self.follow_cancelled = false;
        self.follow_active = true;
        self.active_raf += 1;
    }

    pub fn flush_raf(&mut self) {
        let cancelled = self.follow_cancelled;
        let active = self.follow_active;
        self.active_raf = 0;
        if active && !cancelled {
            self.scroll_top = self.scroll_height();
            if self.now < self.follow_end {
                self.active_raf = 1;
            }
        }
        self.follow_active = false;
    }

    pub fn update_scroll_button(&mut self) {
        let dist = self.scroll_height() - self.scroll_top - self.client_height;
        self.button_visible = dist >= 100;
    }

    pub fn show_thinking_indicator(&mut self) {
        self.turn_calls.push("start".to_string());
    }

    pub fn hide_thinking_indicator(&mut self) {
        self.turn_calls.push("forceHide".to_string());
    }

    pub fn scrollbar_markers(&mut self) -> Vec<Marker> {
        self.markers_overlay = true;
        let mut out = Vec::new();
        for id in self.order.clone() {
            if let Some(m) = self.message(&id) {
                if m.kind == "user" {
                    out.push(Marker { id, live: true });
                }
            }
        }
        out
    }

    pub fn click_marker(&mut self, id: &str) {
        let connected = match self.message(id) {
            Some(m) => m.connected,
            None => false,
        };
        if !connected {
            self.ensure_visible(id);
        }
        self.scroll_calls.push(ScrollCall {
            top: 0,
            behavior: "smooth".to_string(),
        });
    }
}

pub fn format_relative_time(ts: i64, now: i64) -> String {
    if ts == 0 {
        return String::new();
    }
    let seconds = ((now - ts) / 1000).max(0);
    if seconds < 10 {
        return "just now".to_string();
    }
    if seconds < 60 {
        return format!("{seconds}s ago");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m ago");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    let days = hours / 24;
    if days < 7 {
        return format!("{days}d ago");
    }
    "15 Jan 2026".to_string()
}

pub fn marker_label(content: &str, ts: i64, now: i64) -> String {
    let mut text = content.split_whitespace().collect::<Vec<&str>>().join(" ");
    if text.chars().count() > 64 {
        let prefix: String = text.chars().take(61).collect();
        text = format!("{prefix}\u{2026}");
    }
    let when = if ts != 0 {
        format_relative_time(ts, now)
    } else {
        String::new()
    };
    if !text.is_empty() && !when.is_empty() {
        format!("{text} \u{00b7} {when}")
    } else if !text.is_empty() {
        text
    } else if !when.is_empty() {
        when
    } else {
        "Message".to_string()
    }
}

#[test]
fn harness_fixture_contract_and_loaded_modules_exist() {
    let src = super::support::suite("tests/webtest-ui-chat-mobile/00_harness.js");
    for needle in [
        "var FIXED_NOW = Date.UTC(2026, 0, 15, 12, 0, 0);",
        "var FIXED_UID = \"2516-fixed-session\";",
        "var GAP = 16;",
        "var MODULES = [",
    ] {
        super::support::require_text(&src, needle, "harness fixture contract");
    }
    assert_eq!(FIXED_NOW, 1_768_478_400_000);
    assert_eq!(FIXED_UID, "2516-fixed-session");
    assert_eq!(GAP, 16);
    for rel in MODULES {
        assert!(!super::support::suite(*rel).is_empty(), "harness module exists: {rel}");
    }
}
