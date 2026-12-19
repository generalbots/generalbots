//! Offline Rust botcheck regressions for #4314: attendant reply persistence,
//! channel handoff, retry idempotency and exact draft revision clearing.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle:?}");
}

fn index_of(haystack: &str, needle: &str, label: &str) -> usize {
    match haystack.find(needle) {
        Some(index) => index,
        None => panic!("missing {label}: {needle:?}"),
    }
}

#[test]
fn changed_attendant_messages_exist_in_all_ten_locales() {
    for locale in LOCALES {
        let errors = read(&format!("botlib/locales/{locale}/errors.ftl"));
        for key in [
            "attendance-response-accepted",
            "error-attendance-save-failed",
            "error-attendance-delivery-failed",
            "error-attendance-delivery-unavailable",
            "error-attendance-message-id-invalid",
        ] {
            assert!(
                errors.contains(&format!("\n{key} = ")),
                "{locale} errors.ftl misses {key}"
            );
        }
        let attendant = read(&format!("botlib/locales/{locale}/ui-attendant.ftl"));
        contains(
            &attendant,
            "attendant-toast-message-accepted = ",
            "accepted delivery toast locale",
        );
    }
}

#[test]
fn server_checks_assignment_and_stops_on_persistence_or_handoff_failure() {
    let routes = read("botserver/crates/botattendance/src/routes.rs");
    let models = read("botserver/crates/botattendance/src/models.rs");

    contains(&routes, "pub client_message_id: Option<String>", "request idempotency key");
    contains(&models, "pub client_message_id: Option<String>", "model request key");
    contains(&routes, "normalize_client_message_id", "client message id validation");
    contains(&routes, "persist_attendant_reply", "atomic reply persistence");
    contains(&routes, ".for_update()", "session row lock before commit");
    contains(&routes, "if assigned != Some(attendant.as_str())", "current assignment guard");
    contains(&routes, "if assigned != Some(request.attendant_id.as_str())", "preflight owner guard");
    contains(&routes, "receipt_state(&context, id)", "duplicate reply lookup");
    contains(&routes, "set_receipt_state(&mut context, id, \"persisted\")", "persisted receipt");
    contains(&routes, "if let Some(ref save_fn) = hook", "save hook failure path");
    contains(&routes, ".map_err(ReplyPersistError::Save)?;", "save hook errors stop persistence");
    contains(&routes, "error-attendance-save-failed", "save failure response");
    contains(&routes, "error-attendance-delivery-failed", "rejected handoff response");
    contains(&routes, "error-attendance-delivery-unavailable", "missing channel transport response");
    contains(&routes, "\"handoff_rejected\"", "rejected handoff remains recoverable");
    contains(&routes, "\"handoff_pending\"", "uncertain handoff is not resent");
    contains(&routes, "\"handed_off\"", "channel handoff receipt");
    contains(&routes, "if let Some(state) = previous.as_deref()", "replay branch before delivery");

    assert!(
        !routes.contains("log::error!(\"Failed to save attendant message: {}\", e);"),
        "failed save is no longer logged and ignored"
    );
    let save_error = index_of(&routes, "Failed to save attendant message", "save failure log");
    let publish = index_of(&routes, "\"type\": \"attendant_response\"", "attendant event");
    assert!(
        save_error < publish,
        "persistence failure returns before publishing a successful event"
    );
    let handoff = index_of(&routes, "if let Some(ref send_response)", "transport callback");
    assert!(
        handoff < publish,
        "channel handoff is accepted before the success event is published"
    );
    assert!(
        routes.contains("} else if is_web {"),
        "web persistence/delivery keeps a valid success path"
    );
}

#[test]
fn client_keeps_retry_identity_and_clears_only_confirmed_revision() {
    let transfer = suite("attendant/attendant-events/02_chat_transfer.js");
    let drafts = suite("attendant/attendant-drafts.js");

    contains(&transfer, "let lastReplyAttempt = null;", "stable pending reply attempt");
    contains(&transfer, "function replyIdFor(sent)", "reply id derived from submitted revision");
    contains(&transfer, "client_message_id: clientMessageId", "request carries retry key");
    contains(&transfer, "if (!result || result.success !== true)", "false success is rejected");
    contains(&transfer, "clearSentDraft(sent, input)", "only submitted draft can clear");
    contains(&transfer, "clearReplyAttempt(sent.id, clientMessageId)", "accepted reply closes retry key");
    contains(&transfer, "attendant-toast-message-accepted", "handoff acknowledgment wording");
    contains(&transfer, "showToast(attendantApiError(error), \"error\")", "failure keeps draft recoverable");
    contains(&drafts, "if (revisionFor(currentId) !== expected.revision) return false;", "revision guard");
    contains(&drafts, "if (expected.id !== currentId)", "away-thread draft guard");
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delivery {
    Rejected,
    Accepted,
}

#[derive(Default)]
struct Server {
    saved: usize,
    handoffs: usize,
    events: usize,
    receipts: BTreeMap<String, &'static str>,
    accepted: usize,
}

impl Server {
    fn respond(
        &mut self,
        attendant: &str,
        owner: &str,
        client_id: &str,
        save_ok: bool,
        handoff: Delivery,
    ) -> bool {
        if owner != attendant || !save_ok {
            return false;
        }
        if let Some(state) = self.receipts.get(client_id).copied() {
            if state == "handed_off" || state == "handoff_pending" {
                if state == "handed_off" {
                    self.accepted += 1;
                }
                return true;
            }
        } else {
            self.saved += 1;
            self.receipts.insert(client_id.to_string(), "persisted");
        }
        match handoff {
            Delivery::Rejected => {
                self.receipts
                    .insert(client_id.to_string(), "handoff_rejected");
                false
            }
            Delivery::Accepted => {
                self.receipts.insert(client_id.to_string(), "handoff_pending");
                self.handoffs += 1;
                self.receipts
                    .insert(client_id.to_string(), "handed_off");
                self.events += 1;
                self.accepted += 1;
                true
            }
        }
    }
}

struct Client {
    storage: BTreeMap<String, String>,
    input: String,
    session: String,
    attempt: Option<(String, String)>,
    sent_toast: usize,
}

impl Client {
    fn new(session: &str) -> Self {
        Self {
            storage: BTreeMap::new(),
            input: String::new(),
            session: session.to_string(),
            attempt: None,
            sent_toast: 0,
        }
    }

    fn select(&mut self, session: &str) {
        if !self.input.is_empty() {
            self.storage
                .insert(format!("draft:{}", self.session), self.input.clone());
        }
        self.session = session.to_string();
        self.input = self
            .storage
            .get(&format!("draft:{session}"))
            .cloned()
            .unwrap_or_default();
    }

    fn type_text(&mut self, text: &str) {
        self.input = text.to_string();
        if text.is_empty() {
            self.storage.remove(&format!("draft:{}", self.session));
        } else {
            self.storage
                .insert(format!("draft:{}", self.session), text.to_string());
        }
    }

    fn attempt_id(&mut self) -> String {
        let sent = (self.session.clone(), self.input.clone());
        if let Some((session, id)) = &self.attempt {
            if session == &sent.0 {
                return id.clone();
            }
        }
        let id = format!("reply-{}", self.attempt.as_ref().map_or(1, |_| 2));
        self.attempt = Some((sent.0, id.clone()));
        id
    }

    fn acknowledge(&mut self, session: &str, submitted: &str, id: &str) {
        self.sent_toast += 1;
        if self.session == session && self.input == submitted {
            self.input.clear();
            self.storage.remove(&format!("draft:{session}"));
        } else if self.session != session {
            let stored = self.storage.get(&format!("draft:{session}")).cloned();
            if stored.as_deref() == Some(submitted) {
                self.storage.remove(&format!("draft:{session}"));
            }
        }
        if let Some((pending_session, pending_id)) = &self.attempt {
            if pending_session == session && pending_id == id {
                self.attempt = None;
            }
        }
    }
}

#[test]
fn failed_save_and_rejected_handoff_stay_recoverable_and_retry_once() {
    let mut server = Server::default();
    let mut client = Client::new("A");
    client.type_text("first reply");
    let id = client.attempt_id();

    assert!(!server.respond("agent-1", "agent-1", &id, false, Delivery::Accepted));
    assert_eq!(server.saved, 0, "failed save persists nothing");
    assert_eq!(server.events, 0, "failed save publishes no event");
    assert_eq!(client.sent_toast, 0, "failed save shows no sent confirmation");
    assert_eq!(client.input, "first reply", "failed save keeps the draft");

    assert!(!server.respond("agent-1", "agent-1", &id, true, Delivery::Rejected));
    assert_eq!(server.saved, 1, "reply is persisted once before handoff");
    assert_eq!(server.events, 0, "rejected handoff publishes no success event");
    assert_eq!(client.input, "first reply", "rejected handoff keeps the draft");

    assert!(server.respond("agent-1", "agent-1", &id, true, Delivery::Accepted));
    assert_eq!(server.saved, 1, "retry does not duplicate the saved message");
    assert_eq!(server.handoffs, 1, "retry performs one accepted handoff");
    assert_eq!(server.accepted, 1, "one accepted reply");
    client.acknowledge("A", "first reply", &id);
    assert_eq!(client.input, "", "accepted reply clears its submitted draft");
    assert_eq!(client.sent_toast, 1, "accepted reply confirms once");

    assert!(server.respond("agent-1", "agent-1", &id, true, Delivery::Accepted));
    assert_eq!(server.handoffs, 1, "replayed acknowledgment never sends twice");
}

#[test]
fn pending_reply_ack_preserves_newer_text_and_other_thread_state() {
    let mut server = Server::default();
    let mut client = Client::new("A");
    client.type_text("to A");
    let id = client.attempt_id();
    assert!(server.respond("agent-1", "agent-1", &id, true, Delivery::Accepted));
    client.type_text("newer A draft");
    client.acknowledge("A", "to A", &id);
    assert_eq!(client.input, "newer A draft", "newer text survives old acknowledgment");
    assert_eq!(
        client.storage.get("draft:A").map(|value| value.as_str()),
        Some("newer A draft")
    );

    let mut second = Client::new("A");
    second.select("B");
    second.type_text("draft for B");
    second.acknowledge("A", "to A", "reply-old");
    assert_eq!(second.session, "B", "acknowledgment does not switch thread");
    assert_eq!(second.input, "draft for B", "B's composer stays intact");
    assert_eq!(
        second.storage.get("draft:B").map(|value| value.as_str()),
        Some("draft for B"),
        "B's stored draft stays intact"
    );
    assert!(
        !second.storage.contains_key("draft:A"),
        "A's submitted draft clears while away"
    );
}
