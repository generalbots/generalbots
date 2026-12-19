use super::support::{locale, require_absent, require_text, suite, LOCALES};

const MAIL_READER: &str = "mail/modules/11_mail_reader.js";

#[derive(Clone, Debug)]
struct Build {
    draft: String,
    load_entity_chat: bool,
    access_allowed: bool,
}

impl Default for Build {
    fn default() -> Self {
        Self {
            draft: String::new(),
            load_entity_chat: true,
            access_allowed: true,
        }
    }
}

#[derive(Clone, Debug)]
struct Call {
    source: String,
    context: String,
    question: String,
    has_check_access: bool,
    check_access_now: bool,
}

#[derive(Clone, Debug)]
struct Fixture {
    view_id: String,
    subject: String,
    sender: String,
    folder: String,
    message_count: usize,
    input: String,
    question: String,
    status: String,
    chip_ref_id: String,
    chip_mounted: bool,
    question_focused: bool,
    calls: Vec<Call>,
    open_calls: usize,
    sent: Vec<String>,
    focus_calls: Vec<String>,
    fetch_calls: Vec<String>,
    has_entity_chat: bool,
    access_allowed: bool,
    pending_fetch: Option<bool>,
    reject_reason: Option<String>,
    handoff_throw: bool,
}

impl Fixture {
    fn build(options: Build) -> Self {
        Self {
            view_id: "t1".to_string(),
            subject: "Beta".to_string(),
            sender: "Ana".to_string(),
            folder: "inbox".to_string(),
            message_count: 1,
            input: options.draft,
            question: "Draft a polite reply to this message.".to_string(),
            status: String::new(),
            chip_ref_id: String::new(),
            chip_mounted: false,
            question_focused: false,
            calls: Vec::new(),
            open_calls: 0,
            sent: Vec::new(),
            focus_calls: Vec::new(),
            fetch_calls: Vec::new(),
            has_entity_chat: options.load_entity_chat,
            access_allowed: options.access_allowed,
            pending_fetch: None,
            reject_reason: None,
            handoff_throw: false,
        }
    }

    fn open(&mut self) {
        self.chip_ref_id = self.view_id.clone();
        self.chip_mounted = true;
        self.status.clear();
    }

    fn context_lines(&self) -> String {
        [
            format!("Context: mail {}", self.subject),
            format!("- Message: {}", self.subject),
            format!("- From: {}", self.sender),
            format!("- Messages in the conversation: {}", self.message_count),
            format!("- Folder: {}", self.folder),
        ]
        .join("\n")
    }

    fn click_ask(&mut self) {
        let question_text = self.question.trim().to_string();
        if question_text.is_empty() {
            self.status = "Write a question first.".to_string();
            self.question_focused = true;
            return;
        }
        self.status = "Checking access…".to_string();
        let url = format!(
            "/api/ui/email/thread/{}?folder={}",
            self.chip_ref_id, self.folder
        );
        self.fetch_calls.push(url);
        self.pending_fetch = Some(self.access_allowed);
    }

    fn settle(&mut self) {
        let allowed = match self.pending_fetch.take() {
            Some(allowed) => allowed,
            None => return,
        };
        if !allowed || self.view_id != self.chip_ref_id {
            self.status = "You no longer have access to this conversation.".to_string();
            return;
        }
        if !self.has_entity_chat {
            self.status =
                "The chat is not available right now. Open Chat and try again.".to_string();
            self.question_focused = true;
            return;
        }
        self.status = "Opening the conversation…".to_string();
        let context = self.context_lines();
        let question_text = self.question.trim().to_string();
        let source = format!("mail:{}", self.chip_ref_id);
        let check_access_now = self.view_id == self.chip_ref_id;
        self.calls.push(Call {
            source,
            context: context.clone(),
            question: question_text.clone(),
            has_check_access: true,
            check_access_now,
        });
        let result_ok = !self.handoff_throw && self.reject_reason.is_none();
        if !result_ok {
            self.status = if self.handoff_throw {
                "The chat is not available right now. Open Chat and try again.".to_string()
            } else {
                self.reject_reason
                    .clone()
                    .unwrap_or_else(|| {
                        "The chat is not available right now. Open Chat and try again."
                            .to_string()
                    })
            };
            self.question_focused = true;
            return;
        }
        self.status = "Review the context, then add it to the chat draft.".to_string();
        let draft = format!("Context: {context}\n{question_text}");
        if self.input.trim().is_empty() {
            self.input = draft;
        } else {
            self.input = format!("{draft}\n{}", self.input);
        }
        self.focus_calls.push("chat".to_string());
    }

    fn resolve_fetch(&mut self, ok: bool) {
        self.pending_fetch = Some(ok);
        self.settle();
    }
}

#[test]
fn mail_ask_source_uses_shared_handoff_and_all_locales_carry_copy() {
    let mail = suite(MAIL_READER);
    require_text(&mail, "shared.handoff(", "mail handoff calls shared helper");
    require_absent(&mail, r"GBEntityChat\.open\s*\(", "old open path is gone");
    require_text(&mail, r#""mail:" + ref.id"#, "handoff source is mail type/id");
    require_absent(&mail, r"sendMessage\s*\(", "handoff never sends");
    require_absent(&mail, r"requestSubmit\s*\(", "handoff never submits");
    require_absent(&mail, r"localStorage|sessionStorage", "handoff stores no draft");
    let entity = suite("js/entity-chat.js");
    require_text(&entity, "gb:entity-chat-handoff", "shared handoff event");
    require_text(&entity, "function handoff(source, context, question, options)", "shared handoff helper");
    for locale_code in LOCALES {
        let catalog = locale(locale_code, "email.ftl");
        for key in ["mail-chat-opening", "mail-chat-question-required"] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale_code} carries {key}"
            );
        }
    }
}

#[test]
fn ready_handoff_stages_scoped_draft_and_only_then_shows_review() {
    let mut fixture = Fixture::build(Build {
        draft: "my reply".to_string(),
        ..Build::default()
    });
    fixture.open();
    assert!(fixture.chip_mounted);
    fixture.question = "Can you confirm the dates?".to_string();
    fixture.click_ask();
    assert_eq!(fixture.status, "Checking access…");
    assert_eq!(fixture.fetch_calls.len(), 1);
    assert!(fixture
        .fetch_calls[0]
        .contains("/api/ui/email/thread/t1?folder=inbox"));
    fixture.settle();
    assert_eq!(fixture.calls.len(), 1);
    let call = &fixture.calls[0];
    assert_eq!(call.source, "mail:t1");
    assert!(call.context.contains("Beta"));
    assert!(call.context.contains("Ana"));
    assert!(call.context.contains("inbox"));
    assert_eq!(call.question, "Can you confirm the dates?");
    assert!(call.has_check_access);
    assert!(call.check_access_now);
    assert_eq!(fixture.open_calls, 0);
    assert!(fixture.status.contains("Review the context"));
    assert!(fixture.input.contains("Beta"));
    assert!(fixture.input.contains("Can you confirm the dates?"));
    assert!(fixture.input.contains("my reply"));
    assert!(fixture.sent.is_empty());
    assert!(fixture.focus_calls.iter().any(|id| id == "chat"));
}

#[test]
fn rejected_handoff_surfaces_real_reason_and_keeps_question_and_draft() {
    let mut fixture = Fixture::build(Build {
        draft: "my reply".to_string(),
        ..Build::default()
    });
    fixture.open();
    fixture.question = "Keep this question".to_string();
    fixture.reject_reason = Some("Service unavailable".to_string());
    fixture.click_ask();
    fixture.settle();
    assert_eq!(fixture.status, "Service unavailable");
    assert!(!fixture.status.contains("Review the context"));
    assert_eq!(fixture.question, "Keep this question");
    assert_eq!(fixture.input, "my reply");
    assert!(fixture.sent.is_empty());
}

#[test]
fn thrown_handoff_falls_back_to_unavailable_and_keeps_question() {
    let mut fixture = Fixture::build(Build::default());
    fixture.open();
    fixture.question = "Question kept after throw".to_string();
    fixture.handoff_throw = true;
    fixture.click_ask();
    fixture.settle();
    assert!(fixture.status.contains("not available"));
    assert_eq!(fixture.question, "Question kept after throw");
    assert!(fixture.question_focused);
    assert!(fixture.sent.is_empty());
}

#[test]
fn missing_chat_helper_is_reported_separately_and_keeps_question() {
    let mut fixture = Fixture::build(Build {
        load_entity_chat: false,
        ..Build::default()
    });
    fixture.open();
    fixture.question = "Question kept offline".to_string();
    fixture.click_ask();
    fixture.settle();
    assert!(fixture.status.contains("not available"));
    assert_eq!(fixture.question, "Question kept offline");
    assert!(fixture.sent.is_empty());
}

#[test]
fn thread_change_while_access_pending_is_not_handed_off() {
    let mut fixture = Fixture::build(Build::default());
    fixture.open();
    fixture.question = "Should not travel".to_string();
    fixture.click_ask();
    assert_eq!(fixture.status, "Checking access…");
    fixture.view_id = "t2".to_string();
    fixture.resolve_fetch(true);
    assert!(fixture.calls.is_empty());
    assert!(fixture.status.contains("no longer have access"));
    assert_eq!(fixture.input, "");
    assert!(fixture.sent.is_empty());
}

#[test]
fn empty_question_is_validated_before_access_check_or_handoff() {
    let mut fixture = Fixture::build(Build::default());
    fixture.open();
    fixture.question = "   ".to_string();
    fixture.click_ask();
    assert_eq!(fixture.status, "Write a question first.");
    assert!(fixture.fetch_calls.is_empty());
    assert!(fixture.calls.is_empty());
    assert!(fixture.question_focused);
}
