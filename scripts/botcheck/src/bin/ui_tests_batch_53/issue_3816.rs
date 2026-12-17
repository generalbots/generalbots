use super::support::{require_match, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
struct Snapshot {
    to: String,
    subject: String,
    body: String,
    attachments: Vec<String>,
}

#[derive(Clone, Debug)]
struct SendPayload {
    subject: String,
    attachments: Vec<String>,
}

struct DraftCompose {
    to: String,
    cc: String,
    bcc: String,
    subject: String,
    body: String,
    pending_attachments: Vec<String>,
    attachment_chips: Vec<String>,
    sends: Vec<SendPayload>,
    closes: u32,
    status: String,
    send_button_disabled: bool,
    modal_open: bool,
    store: BTreeMap<String, Snapshot>,
    key: String,
}

impl DraftCompose {
    fn new() -> Self {
        Self {
            to: "ana@example.com".to_string(),
            cc: String::new(),
            bcc: String::new(),
            subject: "Issue 3816 sent subject".to_string(),
            body: "<p>3816 unique sent body</p>".to_string(),
            pending_attachments: Vec::new(),
            attachment_chips: Vec::new(),
            sends: Vec::new(),
            closes: 0,
            status: String::new(),
            send_button_disabled: false,
            modal_open: false,
            store: BTreeMap::new(),
            key: "gb-mail-draft:https://mail.example:account-1".to_string(),
        }
    }

    fn add_attachment(&mut self, name: &str) {
        self.pending_attachments.push(name.to_string());
        self.attachment_chips.push(name.to_string());
    }

    fn reset_compose_model(&mut self) {
        self.to.clear();
        self.cc.clear();
        self.bcc.clear();
        self.subject.clear();
        self.body.clear();
        self.pending_attachments.clear();
        self.attachment_chips.clear();
    }

    fn close_compose(&mut self) {
        self.modal_open = false;
        self.closes += 1;
        let snapshot = Snapshot {
            to: self.to.clone(),
            subject: self.subject.clone(),
            body: self.body.clone(),
            attachments: self.pending_attachments.clone(),
        };
        self.store.insert(self.key.clone(), snapshot);
    }

    fn submit(&mut self) {
        self.send_button_disabled = true;
        self.sends.push(SendPayload {
            subject: self.subject.clone(),
            attachments: self.pending_attachments.clone(),
        });
    }

    fn resolve(&mut self, ok: bool, detail: &str) {
        if !ok {
            self.status = format!("Failed to send email: {detail}");
            self.send_button_disabled = false;
            return;
        }
        self.store.remove(&self.key);
        self.reset_compose_model();
        self.status = "Email sent".to_string();
        self.close_compose();
        self.send_button_disabled = false;
    }

    fn open_new_message(&mut self) {
        self.modal_open = true;
        self.status.clear();
        self.reset_compose_model();
        if let Some(snapshot) = self.store.get(&self.key).cloned() {
            self.to = snapshot.to;
            self.subject = snapshot.subject;
            self.body = snapshot.body;
            self.attachment_chips = snapshot.attachments.clone();
            self.pending_attachments = snapshot.attachments;
        }
    }

    fn stored_snapshot(&self) -> Option<&Snapshot> {
        self.store.get(&self.key)
    }
}

#[test]
fn source_resets_model_before_close_and_clears_attachments() {
    let compose = suite("mail/modules/01_compose.js");
    require_text(&compose, "function resetComposeModel()", "composer reset helper");
    require_text(
        &compose,
        "[\"compose-to\", \"compose-cc\", \"compose-bcc\", \"compose-subject\",",
        "reset clears recipient and subject fields",
    );
    require_text(&compose, "\"compose-in-reply-to\", \"compose-body-hidden\"", "reset clears thread and hidden body");
    require_text(&compose, "if (body) body.innerHTML = \"\";", "reset clears editor");
    require_text(
        &compose,
        "window.GBRecipientChips.reset()",
        "reset clears recipient chips",
    );
    require_text(
        &compose,
        "window.GBMailDraftAttachments.reset()",
        "reset clears draft attachment session",
    );
    require_text(
        &compose,
        "window.__mailPendingAttachments = [];",
        "reset fallback clears pending attachments",
    );
    require_text(
        &compose,
        "while (chips && chips.firstChild) chips.removeChild(chips.firstChild);",
        "reset fallback clears attachment chips",
    );
    let success = compose.find("\"mail-sent\"").unwrap_or_else(|| { assert!(false, "sent status"); unreachable!() });
    let reset = compose[..success]
        .rfind("resetComposeModel();")
        .unwrap_or_else(|| { assert!(false, "reset before success status"); unreachable!() });
    let close = compose[success..]
        .find("closeCompose();")
        .unwrap_or_else(|| { assert!(false, "close after reset"); unreachable!() });
    assert!(reset < success && close > 0, "model emptied before dialog closes");

    let attachments = suite("mail/modules/02a_drafts_attachments.js");
    require_text(
        &attachments,
        "function resetAttachments()",
        "attachment session reset",
    );
    require_text(&attachments, "makeSession([]);", "reset starts a fresh empty session");
    require_text(
        &attachments,
        "container.replaceChildren();",
        "reset clears the chip list",
    );

    let drafts = suite("mail/modules/02b_drafts.js");
    require_text(
        &drafts,
        r#"modal.addEventListener("close", function () {#"#,
        "close handler exists",
    );
    require_text(
        &drafts,
        "persistLocal().then",
        "close handler snapshots local draft",
    );
    require_text(&drafts, "function forget()", "successful send forgets draft");
}

#[test]
fn successful_send_new_message_starts_empty_with_no_attachments() {
    let mut app = DraftCompose::new();
    app.add_attachment("report.pdf");
    app.submit();
    assert_eq!(app.sends.len(), 1);
    assert_eq!(app.sends[0].subject, "Issue 3816 sent subject");
    assert_eq!(app.sends[0].attachments.len(), 1);
    app.resolve(true, "");
    assert_eq!(app.closes, 1, "accepted send dismisses composer");
    app.open_new_message();
    assert!(app.to.is_empty(), "reopening shows an empty To");
    assert!(app.cc.is_empty() && app.bcc.is_empty());
    assert!(app.subject.is_empty(), "reopening shows an empty Subject");
    assert!(app.body.is_empty(), "reopening shows an empty Body");
    assert!(app.pending_attachments.is_empty());
    assert!(app.attachment_chips.is_empty());
    assert!(app.modal_open, "new message dialog is open");
    if let Some(snapshot) = app.stored_snapshot() {
        assert!(
            snapshot.to.is_empty() && snapshot.subject.is_empty() && snapshot.body.is_empty(),
            "close-time local snapshot does not keep sent message"
        );
        assert!(snapshot.attachments.is_empty());
    }
}

#[test]
fn failed_send_preserves_recipient_subject_body_and_attachments() {
    let mut app = DraftCompose::new();
    app.add_attachment("report.pdf");
    app.submit();
    assert_eq!(app.sends.len(), 1);
    app.resolve(false, "smtp refused the message");
    assert_eq!(app.closes, 0, "composer stays open after failure");
    assert_eq!(app.to, "ana@example.com");
    assert_eq!(app.subject, "Issue 3816 sent subject");
    assert!(app.body.contains("3816 unique sent body"));
    assert_eq!(app.pending_attachments.len(), 1);
    assert_eq!(app.attachment_chips.len(), 1);
    assert!(
        app.status.contains("Failed to send email"),
        "failure reported: {}",
        app.status
    );
    assert!(!app.send_button_disabled, "Send usable again after failure");
}

#[test]
fn retry_after_failure_still_clears_composer_on_success() {
    let mut app = DraftCompose::new();
    app.submit();
    app.resolve(false, "smtp refused the message");
    app.submit();
    assert_eq!(app.sends.len(), 2, "retry starts exactly one new request");
    app.resolve(true, "");
    assert_eq!(app.closes, 1, "retried send completes once");
    app.open_new_message();
    assert!(app.to.is_empty() && app.subject.is_empty());
    assert!(app.body.is_empty());
}
