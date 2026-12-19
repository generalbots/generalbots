//! Rust model of the stubbed-VM assertions in 82_chat_access_failure.js.
//! The JavaScript test executes chat-send_a/b and chat-websocket_a in a VM;
//! this port models the same state transitions without spawning Node.

const KEY: &str = "chat-bot-private-signin";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Access {
    None,
    Allowed,
    AuthRequired,
    ProbeError,
}

#[derive(Clone, Debug, Default)]
struct Calls {
    force_hide: usize,
    turn_start: usize,
    sent: Vec<String>,
    queued: usize,
    bubbles: usize,
    notify: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
struct Chat {
    access: Access,
    terminal: Option<&'static str>,
    pending_response_at: Option<i64>,
    input: String,
    offline_queue: Vec<String>,
    last_user_turn_payload: Option<String>,
    calls: Calls,
}

impl Chat {
    fn new(access: Access) -> Self {
        Self {
            access,
            terminal: None,
            pending_response_at: None,
            input: String::new(),
            offline_queue: Vec::new(),
            last_user_turn_payload: None,
            calls: Calls::default(),
        }
    }

    fn clear_blocked_turn(&mut self) {
        self.calls.force_hide += 1;
        self.pending_response_at = None;
    }

    fn restore_blocked_composer(&mut self) -> bool {
        let payload = match &self.last_user_turn_payload {
            Some(content) if !content.is_empty() && self.input.is_empty() => content.clone(),
            _ => return false,
        };
        self.input = payload.clone();
        self.offline_queue.retain(|queued| queued != &payload);
        self.last_user_turn_payload = None;
        true
    }

    fn blocked_reason(&self) -> Option<&'static str> {
        if self.access == Access::AuthRequired || self.terminal == Some("auth") {
            return Some("auth");
        }
        if self.access == Access::ProbeError || self.terminal == Some("probe") {
            return Some("probe");
        }
        None
    }

    fn send_with_latch(&mut self, explicit: Option<&str>, latch: Option<&'static str>) {
        let content = match explicit {
            Some(text) => text.to_string(),
            None => self.input.clone(),
        };
        if content.is_empty() {
            return;
        }
        if let Some(reason) = self.blocked_reason() {
            self.clear_blocked_turn();
            if explicit.is_none() {
                self.input = content;
            }
            if reason == "auth" {
                self.calls
                    .notify
                    .push((format!("LOC:{KEY}:fallback"), "error".to_string()));
            }
            return;
        }
        self.last_user_turn_payload = Some(content.clone());
        if let Some(kind) = latch {
            self.terminal = Some(kind);
        }
        if let Some(reason) = self.blocked_reason() {
            self.clear_blocked_turn();
            if explicit.is_none() {
                self.input = content;
            }
            if reason == "auth" {
                self.calls
                    .notify
                    .push((format!("LOC:{KEY}:fallback"), "error".to_string()));
            }
            return;
        }
        self.calls.bubbles += 1;
        self.calls.turn_start += 1;
        self.calls.sent.push(content);
        self.pending_response_at = Some(1);
        if explicit.is_none() {
            self.input.clear();
        }
    }

    fn send(&mut self, explicit: Option<&str>) {
        self.send_with_latch(explicit, None);
    }

    fn queue_offline_message(&mut self, payload: &str) {
        let terminal = self.terminal.is_some()
            || matches!(self.access, Access::AuthRequired | Access::ProbeError);
        if terminal {
            self.clear_blocked_turn();
            self.restore_blocked_composer();
            if self.access == Access::AuthRequired || self.terminal == Some("auth") {
                self.calls
                    .notify
                    .push((format!("LOC:{KEY}:fallback"), "error".to_string()));
            }
            return;
        }
        self.offline_queue.push(payload.to_string());
        self.calls.queued += 1;
        self.calls
            .notify
            .push(("LOC:chat-reconnecting-queued:...".to_string(), "info".to_string()));
    }
}

#[derive(Clone, Debug, Default)]
struct Probe {
    bot_access: Option<&'static str>,
    terminal: Option<&'static str>,
    reset: usize,
    restored: usize,
    notify: Vec<(String, String)>,
}

impl Probe {
    fn fail(&mut self, composer_restored: bool) {
        self.bot_access = Some("probe_error");
        self.terminal = Some("probe");
        self.reset += 1;
        if composer_restored {
            self.restored += 1;
            self.notify.push((
                "LOC:chat-connect-retrying:Could not reach the chat server.".to_string(),
                "error".to_string(),
            ));
        }
    }
}

#[test]
fn auth_required_send_resets_restores_and_never_retries() {
    let mut chat = Chat::new(Access::AuthRequired);
    chat.pending_response_at = Some(123);
    chat.input = "hello".to_string();
    chat.send(None);
    assert_eq!(chat.calls.force_hide, 1);
    assert_eq!(chat.calls.turn_start, 0);
    assert_eq!(chat.pending_response_at, None);
    assert_eq!(chat.input, "hello");
    assert_eq!(chat.calls.notify.len(), 1);
    assert!(chat.calls.notify[0].0.starts_with(&format!("LOC:{KEY}:")));
    assert_eq!(chat.calls.notify[0].1, "error");
    assert_eq!(chat.calls.queued, 0);
    assert_eq!(chat.calls.sent.len(), 0);
    assert_eq!(chat.offline_queue.len(), 0);
    assert_eq!(chat.calls.bubbles, 0);
}

#[test]
fn probe_error_send_resets_without_starting_turn() {
    let mut chat = Chat::new(Access::ProbeError);
    chat.pending_response_at = Some(456);
    chat.input = "still here".to_string();
    chat.send(None);
    assert_eq!(chat.calls.force_hide, 1);
    assert_eq!(chat.calls.turn_start, 0);
    assert_eq!(chat.pending_response_at, None);
    assert_eq!(chat.input, "still here");
    assert_eq!(chat.calls.queued, 0);
    assert_eq!(chat.calls.sent.len(), 0);
    assert_eq!(chat.calls.bubbles, 0);
}

#[test]
fn late_latch_during_payload_assembly_suppresses_bubble() {
    let mut chat = Chat::new(Access::None);
    chat.pending_response_at = Some(789);
    chat.input = "late latch".to_string();
    chat.send_with_latch(None, Some("auth"));
    assert_eq!(chat.terminal, Some("auth"));
    assert_eq!(chat.calls.bubbles, 0);
    assert_eq!(chat.calls.turn_start, 0);
    assert_eq!(chat.calls.force_hide, 1);
    assert_eq!(chat.pending_response_at, None);
    assert_eq!(chat.input, "late latch");
    assert_eq!(
        chat.calls.sent.len() + chat.calls.queued + chat.offline_queue.len(),
        0
    );
    assert_eq!(chat.calls.notify.len(), 1);
    assert_eq!(chat.calls.notify[0].1, "error");
}

#[test]
fn allowed_access_keeps_authenticated_send_path() {
    let mut chat = Chat::new(Access::Allowed);
    chat.send(Some("normal message"));
    assert_eq!(chat.calls.turn_start, 1);
    assert_eq!(chat.calls.sent.len(), 1);
    assert!(chat.calls.sent[0].contains("normal message"));
    assert!(chat.pending_response_at.is_some());
    assert_eq!(chat.input, "");
    assert_eq!(chat.calls.notify.len(), 0);
    assert_eq!(chat.calls.bubbles, 1);
}

#[test]
fn probe_failed_clears_stuck_turn_at_source() {
    let mut probe = Probe::default();
    probe.fail(true);
    assert_eq!(probe.reset, 1);
    assert_eq!(probe.restored, 1);
    assert_eq!(probe.bot_access, Some("probe_error"));
    assert_eq!(probe.terminal, Some("probe"));
    assert_eq!(probe.notify.len(), 1);
    assert!(probe.notify[0].0.starts_with("LOC:chat-connect-retrying:"));
}

#[test]
fn terminal_access_never_queues_or_promises_delivery() {
    let mut chat = Chat::new(Access::AuthRequired);
    let payload = "stranded text";
    chat.last_user_turn_payload = Some(payload.to_string());
    chat.queue_offline_message(payload);
    assert_eq!(chat.offline_queue.len(), 0);
    assert_eq!(chat.input, "stranded text");
    assert_eq!(chat.calls.notify.len(), 1);
    assert!(chat.calls.notify[0].0.starts_with(&format!("LOC:{KEY}:")));
    assert!(!chat.calls.notify[0].0.contains("will be sent when the connection is back"));
}

#[test]
fn composer_recovery_is_idempotent_and_drops_stranded_payload() {
    let mut chat = Chat::new(Access::ProbeError);
    chat.last_user_turn_payload = Some("stranded".to_string());
    chat.offline_queue.push("stranded".to_string());
    assert!(chat.restore_blocked_composer());
    assert_eq!(chat.input, "stranded");
    assert_eq!(chat.offline_queue.len(), 0);
    assert!(!chat.restore_blocked_composer());
}

#[test]
fn boot_probe_failure_latch_survives_retry_reset() {
    let mut probe = Probe::default();
    probe.fail(true);
    assert_eq!(probe.terminal, Some("probe"));
    probe.bot_access = None;
    assert_eq!(probe.terminal, Some("probe"));
    let mut chat = Chat::new(Access::None);
    chat.terminal = Some("probe");
    chat.input = "after boot failure".to_string();
    chat.send(None);
    assert_eq!(chat.calls.bubbles, 0);
    assert_eq!(chat.calls.turn_start, 0);
    assert_eq!(chat.offline_queue.len(), 0);
    assert_eq!(chat.calls.queued, 0);
    assert_eq!(chat.input, "after boot failure");
    assert_eq!(chat.calls.force_hide, 1);
    assert_eq!(chat.calls.notify.len(), 0);
}
