use super::support::suite;
use std::collections::BTreeMap;

const DRAFT_PREFIX: &str = "gb-attendant-draft:";
const DRAFTS: &str = "attendant/attendant-drafts.js";
const TRANSFER: &str = "attendant/attendant-events/02_chat_transfer.js";

#[derive(Clone)]
struct Payload {
    session_id: String,
    message: String,
}

#[derive(Clone)]
struct SentDraft {
    id: Option<String>,
    revision: u32,
    text: String,
}

struct PendingReply {
    sent: SentDraft,
    message: String,
}

struct AttendantReply {
    storage: BTreeMap<String, String>,
    revisions: BTreeMap<String, u32>,
    current_id: Option<String>,
    input_value: String,
    reply_in_flight: bool,
    send_disabled: bool,
    aria_busy: Option<String>,
    current_session_id: String,
    conversation_history: Vec<String>,
    llm_smart: bool,
    payloads: Vec<Payload>,
    reloads: Vec<String>,
    queues: usize,
    smart: Vec<String>,
    toasts: Vec<(String, String)>,
    pending: Option<PendingReply>,
}

impl AttendantReply {
    fn boot(session_id: &str) -> Self {
        Self {
            storage: BTreeMap::new(),
            revisions: BTreeMap::new(),
            current_id: None,
            input_value: String::new(),
            reply_in_flight: false,
            send_disabled: false,
            aria_busy: None,
            current_session_id: session_id.to_string(),
            conversation_history: Vec::new(),
            llm_smart: true,
            payloads: Vec::new(),
            reloads: Vec::new(),
            queues: 0,
            smart: Vec::new(),
            toasts: Vec::new(),
            pending: None,
        }
    }

    fn read(&self, id: &str) -> String {
        match self.storage.get(&format!("{DRAFT_PREFIX}{id}")) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }

    fn revision_for(&self, id: &str) -> u32 {
        match self.revisions.get(id) {
            Some(value) => *value,
            None => 0,
        }
    }

    fn write(&mut self, id: &str, text: &str) {
        let next = if text.is_empty() {
            String::new()
        } else {
            text.to_string()
        };
        if self.read(id) == next {
            return;
        }
        let key = format!("{DRAFT_PREFIX}{id}");
        if !next.is_empty() {
            self.storage.insert(key, next);
        } else {
            self.storage.remove(&key);
        }
        let revision = self.revision_for(id) + 1;
        self.revisions.insert(id.to_string(), revision);
    }

    fn swap_thread(&mut self, next_id: &str) {
        if let Some(current) = self.current_id.clone() {
            if !current.is_empty() {
                let value = self.input_value.clone();
                self.write(&current, &value);
            }
        }
        self.current_id = Some(next_id.to_string());
        self.input_value = self.read(next_id);
    }

    fn save_draft(&mut self) {
        if let Some(current) = self.current_id.clone() {
            if !current.is_empty() {
                let value = self.input_value.clone();
                self.write(&current, &value);
            }
        }
    }

    fn snapshot(&self) -> SentDraft {
        let revision = match &self.current_id {
            Some(current) => self.revision_for(current),
            None => 0,
        };
        SentDraft {
            id: self.current_id.clone(),
            revision,
            text: self.input_value.clone(),
        }
    }

    fn clear_draft(&mut self, expected: &SentDraft) -> bool {
        if let Some(expected_id) = expected.id.clone() {
            if self.current_id.as_deref() != Some(expected_id.as_str()) {
                if self.revision_for(&expected_id) != expected.revision {
                    return false;
                }
                if self.read(&expected_id) != expected.text {
                    return false;
                }
                self.write(&expected_id, "");
                return true;
            }
            if let Some(current) = self.current_id.clone() {
                if self.revision_for(&current) != expected.revision {
                    return false;
                }
            }
            if self.input_value != expected.text {
                return false;
            }
        }
        if let Some(current) = self.current_id.clone() {
            self.write(&current, "");
        }
        self.input_value.clear();
        true
    }

    fn type_text(&mut self, text: &str) {
        self.input_value = text.to_string();
        if let Some(current) = self.current_id.clone() {
            if !current.is_empty() {
                let value = self.input_value.clone();
                self.write(&current, &value);
            }
        }
    }

    fn draft_of(&self, id: &str) -> Option<String> {
        match self.storage.get(&format!("{DRAFT_PREFIX}{id}")) {
            Some(value) => Some(value.clone()),
            None => None,
        }
    }

    fn send_message(&mut self) {
        if self.reply_in_flight {
            return;
        }
        let message = self.input_value.trim().to_string();
        if message.is_empty() {
            return;
        }
        let session_id = self.current_session_id.clone();
        if session_id.is_empty() {
            self.toasts
                .push(("Select a conversation first.".to_string(), "warning".to_string()));
            return;
        }
        self.save_draft();
        let sent = self.snapshot();
        self.reply_in_flight = true;
        self.send_disabled = true;
        self.aria_busy = Some("true".to_string());
        self.payloads.push(Payload {
            session_id,
            message: message.clone(),
        });
        self.pending = Some(PendingReply { sent, message });
    }

    fn succeed(&mut self) {
        let pending = match self.pending.take() {
            Some(value) => value,
            None => return,
        };
        self.clear_draft(&pending.sent);
        let same_thread = match &pending.sent.id {
            Some(id) => self.current_session_id == *id,
            None => false,
        };
        self.toasts
            .push(("Message sent".to_string(), "success".to_string()));
        if same_thread {
            self.conversation_history.push(pending.message.clone());
            if let Some(id) = pending.sent.id.clone() {
                self.reloads.push(id);
            }
        }
        self.queues += 1;
        if same_thread && self.llm_smart {
            if let Some(id) = pending.sent.id.clone() {
                self.smart.push(id);
            }
        }
        self.reply_in_flight = false;
        self.send_disabled = false;
        self.aria_busy = None;
    }

    fn fail(&mut self, message: &str) {
        if self.pending.take().is_none() {
            return;
        }
        self.toasts.push((
            format!("error:{message}"),
            "error".to_string(),
        ));
        self.reply_in_flight = false;
        self.send_disabled = false;
        self.aria_busy = None;
    }
}

#[test]
fn second_sentence_survives_confirmation() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    assert_eq!(app.payloads.len(), 1, "Send submits one payload");
    assert_eq!(app.payloads[0].message, "First", "the first draft is submitted");
    app.type_text("Second");
    app.succeed();
    assert_eq!(app.input_value, "Second", "newer text stays in the composer");
    assert_eq!(
        app.draft_of("session-a"),
        Some("Second".to_string()),
        "the newer draft is stored for its thread"
    );
    assert_eq!(app.payloads.len(), 1, "the confirmation never resends");
    assert_eq!(app.conversation_history.len(), 1, "one reply enters history");
    assert_eq!(app.conversation_history[0], "First", "history has the sent reply");
    assert_eq!(app.reloads, vec!["session-a".to_string()], "sent thread reloads once");
    assert!(!app.send_disabled && app.aria_busy.is_none(), "send button is usable");
}

#[test]
fn edit_returning_to_same_text_is_not_cleared() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    app.type_text("Second");
    app.type_text("First");
    app.succeed();
    assert_eq!(app.input_value, "First", "edited-then-restored draft is kept");
    assert_eq!(
        app.draft_of("session-a"),
        Some("First".to_string()),
        "restored draft remains stored"
    );
}

#[test]
fn unchanged_draft_clears_exactly_once() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    app.succeed();
    assert_eq!(app.input_value, "", "untouched draft clears once");
    assert_eq!(app.draft_of("session-a"), None, "cleared draft leaves no copy");
    assert_eq!(app.reloads.len(), 1, "one confirmation reloads one thread");
}

#[test]
fn keyboard_and_button_share_the_guard() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    app.send_message();
    assert!(app.send_disabled, "button is busy while reply is pending");
    assert_eq!(app.aria_busy.as_deref(), Some("true"), "busy state is announced");
    assert_eq!(app.payloads.len(), 1, "second submission is ignored in flight");
    app.succeed();
    assert_eq!(app.payloads.len(), 1, "still one payload after the reply");
    assert_eq!(app.input_value, "", "untouched draft clears exactly once");
}

#[test]
fn other_thread_draft_and_history_stay_untouched() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    app.swap_thread("session-b");
    app.current_session_id = "session-b".to_string();
    app.conversation_history.clear();
    app.type_text("draft for B");
    app.succeed();
    assert_eq!(app.input_value, "draft for B", "visible thread keeps its draft");
    assert_eq!(
        app.draft_of("session-b"),
        Some("draft for B".to_string()),
        "B's draft is stored untouched"
    );
    assert_eq!(app.conversation_history.len(), 0, "A's reply never enters B's history");
    assert_eq!(app.reloads.len(), 0, "background confirmation does not reload B");
    assert_eq!(app.smart.len(), 0, "smart replies not generated for B");
    assert!(app.queues >= 1, "shared queue still refreshes");
    app.swap_thread("session-a");
    app.current_session_id = "session-a".to_string();
    assert_eq!(app.input_value, "", "submitted version cleared from A while away");
    assert_eq!(app.draft_of("session-a"), None, "A keeps no copy of sent reply");
}

#[test]
fn failed_reply_preserves_newer_input() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    app.type_text("Second");
    app.fail("timeout");
    assert_eq!(app.input_value, "Second", "failure never replaces newer input");
    assert_eq!(
        app.draft_of("session-a"),
        Some("Second".to_string()),
        "newer draft stays recoverable"
    );
    let last = app.toasts.last().map(|toast| toast.1.clone());
    assert_eq!(last.as_deref(), Some("error"), "failure is reported");
    assert_eq!(app.reloads.len(), 0, "failed reply does not reload thread");
}

#[test]
fn failed_reply_keeps_submitted_text() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    app.fail("offline");
    assert_eq!(app.input_value, "First", "submitted text is recoverable");
    assert_eq!(
        app.draft_of("session-a"),
        Some("First".to_string()),
        "submitted text stays in its draft"
    );
}

#[test]
fn failed_reply_while_away_keeps_both_threads() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.type_text("First");
    app.send_message();
    app.swap_thread("session-b");
    app.current_session_id = "session-b".to_string();
    app.type_text("draft for B");
    app.fail("offline");
    assert_eq!(app.input_value, "draft for B", "B's draft survives A's failure");
    assert_eq!(
        app.draft_of("session-a"),
        Some("First".to_string()),
        "A's submitted text is still recoverable"
    );
    app.swap_thread("session-a");
    app.current_session_id = "session-a".to_string();
    assert_eq!(app.input_value, "First", "returning to A restores failed draft");
}

#[test]
fn programmatic_draft_clears_after_switching_away() {
    let mut app = AttendantReply::boot("session-a");
    app.swap_thread("session-a");
    app.input_value = "Quick".to_string();
    app.send_message();
    app.swap_thread("session-b");
    app.current_session_id = "session-b".to_string();
    app.type_text("draft for B");
    app.succeed();
    assert_eq!(
        app.draft_of("session-a"),
        None,
        "submitted version is persisted at submit and cleared while away"
    );
    app.swap_thread("session-a");
    app.current_session_id = "session-a".to_string();
    assert_eq!(app.input_value, "", "sent quick reply is not restored");
}

#[test]
fn source_contract_for_submitted_draft_clearing() {
    let drafts = suite(DRAFTS);
    let transfer = suite(TRANSFER);
    let queue = suite("attendant/attendant-events/01_init_queue.js");
    let templates = suite("attendant/attendant-templates.js");
    assert!(
        drafts.contains("snapshot: snapshot") && drafts.contains("revision: revisionFor"),
        "draft store exposes submitted version"
    );
    assert!(transfer.contains("replyInFlight"), "one shared in-flight guard");
    assert!(
        transfer.contains("clearSentDraft(sent, input)"),
        "success clears submitted version only"
    );
    assert!(
        !transfer.contains("input.value = \"\";\n        input.style.height = \"auto\";"),
        "success no longer clears the composer blindly"
    );
    assert!(
        transfer.contains("session_id: sessionId"),
        "submitted thread id is snapshotted"
    );
    assert!(queue.contains("sendMessage();"), "Enter uses guarded send");
    assert!(
        templates.contains("bind(\"sendBtn\", function () { sendMessage(); })"),
        "Send button uses the same guarded send"
    );
}
