use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
struct QueueItem {
    id: String,
    user_name: String,
    channel: String,
    agent_name: String,
    owned_by_me: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct TransferEvent {
    id: String,
    agent_name: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Request {
    method: String,
    url: String,
    body: Option<Value>,
    selection: usize,
    conv_id: String,
    kind: String,
    reply_text: String,
    settled: bool,
}

#[derive(Clone, Debug)]
enum Incoming {
    Message {
        label: String,
        role: i32,
        transfer: String,
        agent_name: String,
    },
    Unavailable,
    EmptyMessages,
    Failure,
}

fn response(label: &str, role: i32) -> Incoming {
    Incoming::Message {
        label: label.to_string(),
        role,
        transfer: label.to_string(),
        agent_name: format!("{label} owner"),
    }
}

struct ThreadUi {
    queue: Vec<QueueItem>,
    current: Option<String>,
    selection: usize,
    panel_hidden: bool,
    title: String,
    owner: String,
    reply_hidden: bool,
    thread_html: String,
    scroll_top: i32,
    scroll_height: i32,
    input_value: String,
    status: String,
    current_events: Vec<String>,
    events_generation: usize,
    requests: Vec<Request>,
    last_feedback: Option<String>,
    resolve_dataset_id: Option<String>,
}

impl ThreadUi {
    fn boot() -> Self {
        Self {
            queue: vec![
                QueueItem {
                    id: "a".to_string(),
                    user_name: "Ana".to_string(),
                    channel: "chat".to_string(),
                    agent_name: "Agent A".to_string(),
                    owned_by_me: true,
                },
                QueueItem {
                    id: "b".to_string(),
                    user_name: "Ben".to_string(),
                    channel: "mail".to_string(),
                    agent_name: "Agent B".to_string(),
                    owned_by_me: false,
                },
            ],
            current: None,
            selection: 0,
            panel_hidden: true,
            title: String::new(),
            owner: String::new(),
            reply_hidden: false,
            thread_html: String::new(),
            scroll_top: 0,
            scroll_height: 100,
            input_value: String::new(),
            status: String::new(),
            current_events: Vec::new(),
            events_generation: 0,
            requests: Vec::new(),
            last_feedback: None,
            resolve_dataset_id: None,
        }
    }

    fn item(&self, id: &str) -> Option<QueueItem> {
        self.queue.iter().find(|item| item.id == id).cloned()
    }

    fn is_current(&self, selection: usize, conv_id: &str) -> bool {
        !self.panel_hidden
            && self.selection == selection
            && self.current.as_deref() == Some(conv_id)
    }

    fn open_conversation(&mut self, id: &str) -> Option<usize> {
        let item = match self.item(id) {
            Some(value) => value,
            None => return None,
        };
        self.selection += 1;
        self.current = Some(item.id.clone());
        self.panel_hidden = false;
        self.title = format!("{} · {}", item.user_name, item.channel);
        self.owner = item.agent_name.clone();
        self.reply_hidden = !item.owned_by_me;
        self.resolve_dataset_id = Some(id.to_string());
        self.thread_html = "Loading…".to_string();
        self.status.clear();
        self.current_events.clear();
        let url = format!("/api/handoff/queue/{id}/messages");
        self.requests.push(Request {
            method: "GET".to_string(),
            url,
            body: None,
            selection: self.selection,
            conv_id: item.id,
            kind: "thread".to_string(),
            reply_text: String::new(),
            settled: false,
        });
        Some(self.requests.len() - 1)
    }

    fn render_thread(&mut self, incoming: Incoming) {
        match incoming {
            Incoming::Failure => {
                self.thread_html = "<div class=\"empty-state\" role=\"alert\"><p>The conversation could not be loaded</p></div>".to_string();
            }
            Incoming::Unavailable => {
                self.thread_html = "<div class=\"empty-state\"><p>This handoff has no linked chat session.</p></div>".to_string();
                self.current_events.clear();
                self.events_generation += 1;
            }
            Incoming::EmptyMessages => {
                self.thread_html = "<div class=\"empty-state\"><p>No messages were stored for this conversation yet.</p></div>".to_string();
                self.current_events.clear();
                self.events_generation += 1;
            }
            Incoming::Message {
                label,
                role,
                transfer,
                agent_name,
            } => {
                let author = if role <= 1 { "Customer" } else { "Agent" };
                let class = if role <= 1 { "customer" } else { "agent" };
                let mut html = format!(
                    "<div class=\"handoff-message handoff-message--{class}\"><span class=\"handoff-message-author\">{author}</span><div class=\"handoff-message-body\">{} message</div></div>",
                    label
                );
                html.push_str(&format!(
                    "<div class=\"handoff-message handoff-timeline-event\" data-transfer-event=\"{}\"><span class=\"handoff-message-author\">Transfer event</span><div class=\"handoff-message-body\">Accepted · {}</div></div>",
                    transfer, agent_name
                ));
                self.thread_html = html;
                self.current_events = vec![format!("{transfer}")];
                self.events_generation += 1;
                self.scroll_top = self.scroll_height;
            }
        }
    }

    fn accept(&mut self, index: usize, incoming: Incoming) -> bool {
        if index >= self.requests.len() || self.requests[index].settled {
            return false;
        }
        self.requests[index].settled = true;
        let request = self.requests[index].clone();
        if request.kind == "post" {
            if !self.is_current(request.selection, &request.conv_id) {
                return false;
            }
            if self.input_value.trim() == request.reply_text {
                self.input_value.clear();
            }
            self.status = "Reply stored in the conversation".to_string();
            let url = format!("/api/handoff/queue/{}/messages", request.conv_id);
            self.requests.push(Request {
                method: "GET".to_string(),
                url,
                body: None,
                selection: request.selection,
                conv_id: request.conv_id,
                kind: "thread".to_string(),
                reply_text: String::new(),
                settled: false,
            });
            return true;
        }
        if !self.is_current(request.selection, &request.conv_id) {
            return false;
        }
        self.render_thread(incoming);
        true
    }

    fn send_reply(&mut self) -> Option<usize> {
        let conv_id = self.current.clone()?;
        let text = self.input_value.trim().to_string();
        if text.is_empty() || self.panel_hidden {
            return None;
        }
        let url = format!("/api/handoff/queue/{conv_id}/messages");
        self.requests.push(Request {
            method: "POST".to_string(),
            url,
            body: Some(json!({"text": text})),
            selection: self.selection,
            conv_id,
            kind: "post".to_string(),
            reply_text: text,
            settled: false,
        });
        Some(self.requests.len() - 1)
    }

    fn close_conversation(&mut self) {
        self.current = None;
        self.selection = 0;
        self.panel_hidden = true;
        self.thread_html.clear();
        self.current_events.clear();
        self.events_generation += 1;
    }

    fn resolve_current(&mut self) -> Option<usize> {
        let current = self.current.clone()?;
        let selection = self.selection;
        if self.resolve_dataset_id.as_deref() != Some(current.as_str()) {
            return None;
        }
        let url = format!("/api/handoff/queue/{current}/resolve");
        self.requests.push(Request {
            method: "POST".to_string(),
            url,
            body: Some(json!({"outcome": "resolved"})),
            selection,
            conv_id: current,
            kind: "resolve".to_string(),
            reply_text: String::new(),
            settled: false,
        });
        Some(self.requests.len() - 1)
    }

    fn message_count(&self) -> usize {
        self.thread_html.matches("<div class=\"handoff-message ").count()
    }

    fn first_author(&self) -> String {
        let marker = "handoff-message-author\">";
        match self.thread_html.find(marker) {
            Some(index) => {
                let rest = &self.thread_html[index + marker.len()..];
                match rest.find('<') {
                    Some(end) => rest[..end].to_string(),
                    None => String::new(),
                }
            }
            None => String::new(),
        }
    }
}

fn assert_ben_thread(ui: &ThreadUi) {
    assert_eq!(ui.current.as_deref(), Some("b"));
    assert_eq!(ui.title, "Ben · mail");
    assert_eq!(ui.owner, "Agent B");
    assert!(ui.reply_hidden);
    assert!(ui.thread_html.contains("Ben message"));
    assert!(!ui.thread_html.contains("Ana message"));
    assert_eq!(ui.first_author(), "Customer");
    assert!(ui.thread_html.contains("data-transfer-event=\"Ben\""));
}

fn cross_thread(incoming: Incoming) {
    let mut ui = ThreadUi::boot();
    let old = ui.open_conversation("a");
    let latest = ui.open_conversation("b");
    assert_eq!(ui.title, "Ben · mail");
    assert_eq!(ui.owner, "Agent B");
    assert!(ui.accept(1, response("Ben", 0)));
    assert!(latest.is_some());
    assert_ben_thread(&ui);
    ui.scroll_top = 12;
    let before = ui.thread_html.clone();
    let generation = ui.events_generation;
    assert_eq!(ui.current_events.first().map(String::as_str), Some("Ben"));
    assert!(old.is_some());
    let settled = ui.accept(0, incoming);
    assert!(!settled);
    assert_ben_thread(&ui);
    assert_eq!(ui.thread_html, before);
    assert_eq!(ui.scroll_top, 12);
    assert_eq!(ui.events_generation, generation);
    assert_eq!(ui.requests.len(), 2);
}

#[test]
fn delayed_thread_response_never_paints_another_conversation() {
    cross_thread(response("Ana", 0));
    cross_thread(Incoming::Failure);
    cross_thread(Incoming::Unavailable);
    cross_thread(Incoming::EmptyMessages);
    let source = suite("handoff/modules/02_queue_agents.js");
    require_text(&source, "const selection = { id, panel, read: 0 };", "selection generation");
    require_text(&source, "if (!canRender()) return false;", "stale read guard");
    require_text(&source, "conversationSelection", "current selection tracked");
    let ownership = suite("handoff/modules/06_ownership_transfer.js");
    require_text(&ownership, "data-transfer-event", "timeline event marker");
    require_match(&ownership, r"event\.className = 'handoff-message handoff-timeline-event'", "timeline event shares message class");
}

#[test]
fn reopen_and_close_keep_only_the_newest_thread() {
    let mut ui = ThreadUi::boot();
    let oldest = ui.open_conversation("a");
    let other = ui.open_conversation("b");
    let newest = ui.open_conversation("a");
    assert!(ui.accept(2, response("New Ana", 0)));
    assert!(newest.is_some());
    assert_eq!(ui.current.as_deref(), Some("a"));
    assert!(ui.thread_html.contains("New Ana message"));
    assert!(!ui.accept(1, response("Ben", 0)));
    assert!(!ui.accept(0, response("Old Ana", 0)));
    assert_eq!(ui.current.as_deref(), Some("a"));
    assert!(ui.thread_html.contains("New Ana message"));
    assert!(!ui.thread_html.contains("Old Ana"));
    assert!(!ui.thread_html.contains("Ben message"));
    assert_eq!(ui.message_count(), 2);
    let _ = (oldest, other);

    let closing = ui.open_conversation("b");
    ui.close_conversation();
    assert!(!ui.accept(3, response("Ben", 0)));
    let missing = ui.open_conversation("missing");
    assert!(closing.is_some() && missing.is_none());
    assert!(ui.current.is_none());
    assert!(ui.panel_hidden);
    assert_eq!(ui.thread_html, "");
    assert!(ui.current_events.is_empty());
    assert!(ui.current.is_none());
}

#[test]
fn reply_refresh_does_not_paint_a_stale_conversation() {
    let mut ui = ThreadUi::boot();
    let opening = ui.open_conversation("a");
    ui.input_value = "Ana reply".to_string();
    let reply = ui.send_reply();
    assert_eq!(ui.requests[1].method, "POST");
    assert_eq!(ui.requests[1].url, "/api/handoff/queue/a/messages");
    assert!(ui.accept(1, Incoming::EmptyMessages));
    assert_eq!(ui.requests[2].url, ui.requests[0].url);
    let latest = ui.open_conversation("b");
    assert!(ui.accept(3, response("Ben", 0)));
    assert!(latest.is_some());
    assert_eq!(ui.status, "");
    ui.last_feedback = None;
    assert!(!ui.accept(2, response("New Ana", 2)));
    assert!(reply.is_some());
    assert!(!ui.accept(0, response("Old Ana", 0)));
    assert!(opening.is_some());
    assert!(ui.last_feedback.is_none());
    assert_eq!(ui.current.as_deref(), Some("b"));
    assert_eq!(ui.status, "");
    assert!(ui.thread_html.contains("Ben message"));
    assert!(!ui.thread_html.contains("Ana"));
    assert_eq!(ui.first_author(), "Customer");
    assert_eq!(ui.current_events.first().map(String::as_str), Some("Ben"));
    assert_eq!(ui.input_value, "");
    assert_eq!(ui.requests.len(), 4);
}

#[test]
fn stale_resolve_is_ignored() {
    let mut ui = ThreadUi::boot();
    let _ = ui.open_conversation("a");
    let latest = ui.open_conversation("b");
    assert!(ui.accept(1, response("Ben", 0)));
    assert!(latest.is_some());
    ui.resolve_dataset_id = Some("a".to_string());
    let count = ui.requests.len();
    let created = ui.resolve_current();
    assert!(created.is_none());
    assert_eq!(ui.requests.len(), count);
    assert_eq!(ui.current.as_deref(), Some("b"));
    let url = suite("handoff/modules/06_ownership_transfer.js");
    require_text(&url, "appendConversationEvents", "transfer events append to thread");
}
