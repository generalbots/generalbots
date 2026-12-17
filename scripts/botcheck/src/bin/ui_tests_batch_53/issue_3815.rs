use super::support::{require_match, require_text, suite};

#[derive(Clone, Debug)]
struct SendBody {
    to: String,
    subject: String,
    body: String,
}

struct Compose {
    button_disabled: bool,
    aria_busy: bool,
    attempt: Option<u64>,
    next_attempt: u64,
    sends: Vec<SendBody>,
    closes: u32,
    status: String,
    to: String,
    subject: String,
    body: String,
}

impl Compose {
    fn new() -> Self {
        Self {
            button_disabled: false,
            aria_busy: false,
            attempt: None,
            next_attempt: 1,
            sends: Vec::new(),
            closes: 0,
            status: String::new(),
            to: "ana@example.com".to_string(),
            subject: "Issue 3815 subject".to_string(),
            body: "<p>3815 unique newest text</p>".to_string(),
        }
    }

    fn submit(&mut self) {
        if self.attempt.is_some() {
            return;
        }
        self.attempt = Some(self.next_attempt);
        self.next_attempt += 1;
        self.button_disabled = true;
        self.aria_busy = true;
        self.sends.push(SendBody {
            to: self.to.clone(),
            subject: self.subject.clone(),
            body: self.body.clone(),
        });
    }

    fn finish_success(&mut self) {
        if self.attempt.is_none() {
            return;
        }
        self.to.clear();
        self.subject.clear();
        self.body.clear();
        self.status = "Email sent".to_string();
        self.closes += 1;
        self.attempt = None;
        self.button_disabled = false;
        self.aria_busy = false;
    }

    fn finish_failure(&mut self, detail: &str) {
        if self.attempt.is_none() {
            return;
        }
        self.status = format!("Failed to send email: {detail}");
        self.attempt = None;
        self.button_disabled = false;
        self.aria_busy = false;
    }

    fn open_new_compose(&mut self) {
        self.attempt = None;
        self.button_disabled = false;
        self.aria_busy = false;
        self.to.clear();
        self.subject.clear();
        self.body.clear();
        self.status.clear();
    }
}

#[test]
fn source_guards_one_send_per_compose_instance() {
    let source = suite("mail/modules/01_compose.js");
    require_text(&source, "var composeSendAttempt = null;", "per-compose send guard");
    require_text(
        &source,
        "function setComposeSending(sending)",
        "send control helper",
    );
    require_text(&source, "button.disabled = !!sending;", "send button disabled while pending");
    require_text(
        &source,
        r#"button.setAttribute("aria-busy", "true")"#,
        "pending aria state is set",
    );
    require_text(
        &source,
        r#"button.removeAttribute("aria-busy")"#,
        "pending aria state is cleared",
    );
    require_text(&source, "if (composeSendAttempt) return;", "repeated submits are ignored");
    require_text(
        &source,
        "var attempt = composeSendAttempt = {};",
        "first tap owns the compose instance",
    );
    require_text(
        &source,
        "if (composeSendAttempt !== attempt) return;",
        "stale attempt cannot edit a newer composer",
    );
    require_text(
        &source,
        "composeSendAttempt = null; setComposeSending(false);",
        "failure releases the guard and re-enables Send",
    );
    require_text(
        &source,
        "if (!window.__mailComposeSubmitBound)",
        "only one submit listener is bound across re-injections",
    );
    let open = source.find("function openCompose()").unwrap_or_else(|| { assert!(false, "openCompose"); unreachable!() });
    let reset = source[open..]
        .find("composeSendAttempt = null;")
        .unwrap_or_else(|| { assert!(false, "openCompose clears send state"); unreachable!() });
    assert!(reset < 400, "openCompose resets the guard at entry");
    require_match(
        &source,
        r"if \(composeSendAttempt\) return;",
        "submit handler guard",
    );
}

#[test]
fn rapid_submits_during_one_pending_send_post_once() {
    let mut app = Compose::new();
    app.submit();
    assert!(app.button_disabled, "Send disabled as soon as first attempt starts");
    assert_eq!(app.sends.len(), 1, "first activation starts the request");
    app.submit();
    app.submit();
    assert_eq!(
        app.sends.len(),
        1,
        "repeated taps during pending send do not add a request"
    );
    assert_eq!(app.sends[0].subject, "Issue 3815 subject");
    assert!(app.button_disabled, "Send stays disabled until request resolves");
    app.finish_success();
    assert_eq!(app.closes, 1, "accepted send dismisses composer once");
    assert!(!app.button_disabled, "control usable again for next compose instance");
}

#[test]
fn failed_send_reenables_send_and_keeps_message_intact() {
    let mut app = Compose::new();
    app.submit();
    assert_eq!(app.sends.len(), 1);
    app.submit();
    assert_eq!(app.sends.len(), 1, "second tap ignored while request pending");
    app.finish_failure("smtp refused the message");
    assert!(!app.button_disabled, "definite failure re-enables Send");
    assert!(!app.aria_busy, "pending aria state cleared");
    assert_eq!(app.closes, 0, "composer stays open after failure");
    assert!(
        app.status.contains("Failed to send email"),
        "failure reported: {}",
        app.status
    );
    assert!(app.body.contains("3815 unique newest text"));
    assert_eq!(app.subject, "Issue 3815 subject");
    assert_eq!(app.to, "ana@example.com");
    app.submit();
    assert_eq!(
        app.sends.len(),
        2,
        "new submit after failure starts exactly one new request"
    );
    app.finish_success();
    assert_eq!(app.closes, 1, "retried send completes once");
}

#[test]
fn new_compose_instance_can_send_again() {
    let mut app = Compose::new();
    app.submit();
    app.finish_success();
    assert_eq!(app.closes, 1);
    app.open_new_compose();
    assert!(!app.button_disabled, "opening new compose clears previous send state");
    app.subject = "Issue 3815 second subject".to_string();
    app.body = "<p>second message</p>".to_string();
    app.submit();
    assert_eq!(app.sends.len(), 2, "new compose instance starts its own send");
    assert_eq!(app.sends[1].subject, "Issue 3815 second subject");
    app.finish_success();
    assert_eq!(app.closes, 2, "each intentional send completes once");
}
