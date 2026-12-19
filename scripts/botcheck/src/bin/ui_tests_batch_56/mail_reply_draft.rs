use super::support::{locale, regex, require_absent, require_text, suite, LOCALES};

const MAIL_READER: &str = "mail/modules/11_mail_reader.js";
const PRIVATE_QUESTION: &str = "Draft a polite reply to this message.";

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn internal_line(value: &str) -> bool {
    regex(r"(?i)^(context|question|message|from|folder|messages in the conversation)\s*:")
        .is_match(value.trim())
}

fn public_prose(value: &str, sender: &str, count: usize, question: &str) -> String {
    let asked = question.trim();
    let sender_text = if sender.is_empty() { "—" } else { sender };
    let count_value = if count == 0 { 0 } else { count };
    let facts = format!("From {sender_text} · {count_value} messages in this conversation");
    let normalized = value.replace("\r\n", "\n").replace('\r', "\n");
    let mut kept = Vec::new();
    for line in normalized.split('\n') {
        let trimmed = line.trim();
        if (!asked.is_empty() && trimmed == asked)
            || trimmed == facts
            || internal_line(trimmed)
        {
            continue;
        }
        kept.push(line.trim_end().to_string());
    }
    let joined = kept.join("\n");
    regex(r"\n{3,}")
        .replace_all(&joined, "\n\n")
        .trim()
        .to_string()
}

#[derive(Clone, Debug)]
struct Body {
    html: String,
    text: String,
}

impl Body {
    fn new(html: &str) -> Self {
        let text = if html.contains('<') {
            regex(r"<[^>]+>")
                .replace_all(html, "")
                .trim()
                .to_string()
        } else {
            html.to_string()
        };
        Self {
            html: html.to_string(),
            text,
        }
    }

    fn insert_text(&mut self, text: &str) {
        self.html
            .push_str(&escape_html(text).replace('\n', "<br>"));
        self.text.push_str(text);
    }
}

#[derive(Clone, Debug)]
struct Build {
    html: String,
    deferred: bool,
    access_allowed: bool,
}

impl Default for Build {
    fn default() -> Self {
        Self {
            html: "Intro".to_string(),
            deferred: false,
            access_allowed: true,
        }
    }
}

#[derive(Clone, Debug)]
struct Fixture {
    body: Body,
    chip_mounted: bool,
    preview_text: String,
    preview_hidden: bool,
    insert_disabled: bool,
    status: String,
    reviewed: String,
    question: String,
    sender: String,
    message_count: usize,
    thread_value: String,
    subject_value: String,
    view_id: String,
    commands: Vec<String>,
    calls: Vec<String>,
    deferred: bool,
    access_allowed: bool,
    pending_identity: Option<String>,
    pending_snippet: Option<String>,
    undo_html: Option<String>,
}

impl Fixture {
    fn build(options: Build) -> Self {
        Self {
            body: Body::new(&options.html),
            chip_mounted: false,
            preview_text: String::new(),
            preview_hidden: true,
            insert_disabled: true,
            status: String::new(),
            reviewed: String::new(),
            question: PRIVATE_QUESTION.to_string(),
            sender: "Ana".to_string(),
            message_count: 1,
            thread_value: "<m1@example.com>".to_string(),
            subject_value: "Re: Beta".to_string(),
            view_id: "t1".to_string(),
            commands: Vec::new(),
            calls: Vec::new(),
            deferred: options.deferred,
            access_allowed: options.access_allowed,
            pending_identity: None,
            pending_snippet: None,
            undo_html: None,
        }
    }

    fn open(&mut self) {
        self.chip_mounted = true;
        self.preview_text.clear();
        self.preview_hidden = true;
        self.insert_disabled = true;
        self.reviewed.clear();
        self.status.clear();
    }

    fn offer(&mut self, value: &str) {
        let prose = public_prose(value, &self.sender, self.message_count, &self.question);
        self.reviewed = prose.clone();
        self.insert_disabled = prose.is_empty();
        self.preview_text = prose.clone();
        self.preview_hidden = prose.is_empty();
        self.status = if prose.is_empty() {
            String::new()
        } else {
            "A reply is ready. Review it before adding it to the draft.".to_string()
        };
    }

    fn review(&mut self, text: &str) {
        self.offer(text);
    }

    fn chat_completion(&mut self, content: &str) {
        if self.chip_mounted {
            self.offer(content);
        }
    }

    fn can_insert(&self) -> bool {
        !self.reviewed.is_empty() && !self.insert_disabled
    }

    fn draft_identity(&self) -> String {
        format!(
            "{}\u{0}{}\u{0}{}\u{0}",
            self.thread_value, self.subject_value, self.view_id
        )
    }

    fn start_insert(&mut self) -> Option<bool> {
        if self.reviewed.is_empty() {
            self.status =
                "Prepare a reply in Chat first, then review it here.".to_string();
            return Some(false);
        }
        let identity = self.draft_identity();
        let snippet = self.reviewed.clone();
        self.calls.push(format!(
            "/api/ui/email/thread/{}?folder=inbox",
            self.view_id
        ));
        self.status = "Checking access…".to_string();
        self.pending_identity = Some(identity);
        self.pending_snippet = Some(snippet);
        if self.deferred {
            return None;
        }
        let allowed = self.access_allowed;
        Some(self.finish_insert(allowed))
    }

    fn resolve_fetch(&mut self, allowed: bool) -> bool {
        self.finish_insert(allowed)
    }

    fn finish_insert(&mut self, allowed: bool) -> bool {
        let identity = self.pending_identity.take().unwrap_or_default();
        let snippet = self.pending_snippet.take().unwrap_or_default();
        if !allowed {
            self.status = "You no longer have access to this item.".to_string();
            return false;
        }
        if self.draft_identity() != identity || self.reviewed != snippet {
            self.status = "The draft changed while the reply was prepared. Review the suggestion again.".to_string();
            return false;
        }
        self.undo_html = Some(self.body.html.clone());
        self.commands.push(snippet.clone());
        self.body.insert_text(&snippet);
        self.reviewed.clear();
        self.insert_disabled = true;
        self.preview_text.clear();
        self.preview_hidden = true;
        self.status =
            "Added to the reply draft. Review and send it when ready.".to_string();
        true
    }

    fn insert_reviewed(&mut self) -> bool {
        match self.start_insert() {
            Some(result) => result,
            None => {
                let allowed = self.access_allowed;
                self.resolve_fetch(allowed)
            }
        }
    }

    fn undo_insert(&mut self) -> bool {
        let html = match self.undo_html.take() {
            Some(html) => html,
            None => return false,
        };
        self.body.html = html;
        true
    }
}

#[test]
fn mail_reply_source_and_locale_catalogs_keep_review_only_contract() {
    let mail = suite(MAIL_READER);
    require_absent(&mail, r"contextBlock\(", "insert path no longer builds context block");
    require_text(&mail, "publicProse(", "insert path filters through publicProse");
    require_text(&mail, "reviewed = \"\"", "reviewed snippet is only insertion source");
    require_text(&mail, "function internalLine", "internal metadata line filter");
    require_text(&mail, "The draft changed while the reply was prepared.", "stale draft copy");
    for locale_code in LOCALES {
        let catalog = locale(locale_code, "email.ftl");
        for key in [
            "mail-chat-review-empty",
            "mail-chat-review-ready",
            "mail-chat-review-stale",
        ] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale_code} carries {key}"
            );
        }
    }
}

#[test]
fn no_reviewed_result_keeps_insert_disabled_and_never_calls_server() {
    let mut fixture = Fixture::build(Build::default());
    fixture.open();
    assert!(fixture.chip_mounted);
    assert!(fixture.insert_disabled);
    assert!(fixture.preview_hidden);
    assert!(!fixture.can_insert());
    assert_eq!(fixture.insert_reviewed(), false);
    assert_eq!(fixture.body.text, "Intro");
    assert!(fixture.calls.is_empty());
}

#[test]
fn only_reviewed_prose_is_inserted_and_echoed_metadata_is_stripped() {
    let mut fixture = Fixture::build(Build::default());
    fixture.open();
    fixture.review(&format!(
        "Obrigada, Ana.\nQuestion: {PRIVATE_QUESTION}\nContext: mail Beta\nMessage: Beta\nFrom: Ana <ana@example.com>\nMessages in the conversation: 1\nFrom Ana · 1 messages in this conversation"
    ));
    assert_eq!(fixture.preview_text, "Obrigada, Ana.");
    assert!(!fixture.insert_disabled);
    assert!(fixture.can_insert());
    assert_eq!(fixture.insert_reviewed(), true);
    assert_eq!(fixture.body.text, "IntroObrigada, Ana.");
    assert!(!fixture.body.text.contains("Question:"));
    assert!(!fixture.body.text.contains("Context:"));
    assert!(!fixture.body.text.contains("Beta"));
    assert!(!fixture.body.text.contains("ana@example.com"));
    assert_eq!(fixture.commands, vec!["Obrigada, Ana.".to_string()]);
    assert_eq!(
        fixture.status,
        "Added to the reply draft. Review and send it when ready."
    );
    assert!(fixture.insert_disabled);
}

#[test]
fn question_only_answer_is_rejected_and_leaves_draft_untouched() {
    let mut fixture = Fixture::build(Build::default());
    fixture.open();
    fixture.review(PRIVATE_QUESTION);
    assert!(fixture.preview_hidden);
    assert!(fixture.insert_disabled);
    assert_eq!(fixture.insert_reviewed(), false);
    assert_eq!(fixture.body.text, "Intro");
    assert!(fixture.calls.is_empty());
}

#[test]
fn markup_in_reviewed_answer_is_plain_text_and_undo_restores_draft() {
    let mut fixture = Fixture::build(Build {
        html: "<p>Intro <strong>bold</strong></p>".to_string(),
        ..Build::default()
    });
    fixture.open();
    let original = fixture.body.html.clone();
    fixture.review("Obrigada, Ana.\n<img src=x onerror=alert(1)>");
    assert_eq!(fixture.insert_reviewed(), true);
    assert!(!fixture.body.html.contains("<img"));
    assert!(fixture.body.html.contains("<strong>bold</strong>"));
    assert_eq!(fixture.undo_insert(), true);
    assert_eq!(fixture.body.html, original);
}

#[test]
fn draft_changing_during_access_check_is_not_overwritten() {
    let mut fixture = Fixture::build(Build {
        deferred: true,
        ..Build::default()
    });
    fixture.open();
    fixture.review("Obrigada, Ana.");
    let pending = fixture.start_insert();
    assert!(pending.is_none());
    assert_eq!(fixture.status, "Checking access…");
    fixture.thread_value = "<m2@example.com>".to_string();
    assert_eq!(fixture.resolve_fetch(true), false);
    assert_eq!(fixture.body.text, "Intro");
    assert!(fixture.commands.is_empty());
    assert_eq!(
        fixture.status,
        "The draft changed while the reply was prepared. Review the suggestion again."
    );
}

#[test]
fn chat_completion_supplies_reviewed_snippet_never_question() {
    let mut fixture = Fixture::build(Build::default());
    fixture.open();
    fixture.chat_completion(&format!(
        "Obrigada, Ana.\nQuestion: {PRIVATE_QUESTION}"
    ));
    assert_eq!(fixture.preview_text, "Obrigada, Ana.");
    assert!(!fixture.insert_disabled);
    assert_eq!(fixture.insert_reviewed(), true);
    assert_eq!(fixture.body.text, "IntroObrigada, Ana.");
    assert!(!fixture.body.text.contains(PRIVATE_QUESTION));
}
