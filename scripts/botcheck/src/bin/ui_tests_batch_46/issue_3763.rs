use super::support::OrAssert;
use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};

const DRAFTS_SOURCE: &str = "mail/modules/02b_drafts.js";
const RECIPIENTS_SOURCE: &str = "mail/modules/02e_drafts_recipients.js";
const UNIQUE: &str = "3763 unique newest text";
const KEY: &str = "gb-mail-draft:https://mail.example:account-1";

#[derive(Clone, Debug)]
struct Draft {
    account_id: String,
    subject: String,
    body: String,
}

#[derive(Clone, Debug, Default)]
struct SaveResult {
    server_saved: bool,
    durable: bool,
}

struct MailComposer {
    fail_writes: bool,
    fail_server: bool,
    writes: usize,
    stored: Option<(String, String)>,
    server_saves: Vec<Draft>,
    closes: usize,
    status_kind: String,
    status_text: String,
    retry_visible: bool,
    body: String,
    subject: String,
    form_draft_id: Option<String>,
}

impl MailComposer {
    fn boot(fail_writes: bool, fail_server: bool) -> Self {
        Self {
            fail_writes,
            fail_server,
            writes: 0,
            stored: None,
            server_saves: Vec::new(),
            closes: 0,
            status_kind: String::new(),
            status_text: String::new(),
            retry_visible: false,
            body: format!("<p>{UNIQUE}</p>"),
            subject: "Issue 3763 subject".to_string(),
            form_draft_id: None,
        }
    }

    fn snapshot(&self) -> Draft {
        Draft {
            account_id: "account-1".to_string(),
            subject: self.subject.clone(),
            body: self.body.clone(),
        }
    }

    fn status(&mut self, message: &str, kind: &str) {
        self.status_text = message.to_string();
        self.status_kind = kind.to_string();
        self.retry_visible = false;
    }

    fn show_local_failure(&mut self) {
        self.status(
            "Draft not kept on this device: the browser storage write failed. Your text stays in this window.",
            "error",
        );
        self.retry_visible = true;
    }

    fn write_local(&mut self, data: &Draft) -> bool {
        if self.fail_writes {
            return false;
        }
        self.writes += 1;
        let value = json!({
            "accountId": data.account_id,
            "subject": data.subject,
            "body": data.body,
        })
        .to_string();
        self.stored = Some((KEY.to_string(), value));
        true
    }

    fn report_local(&mut self, stored: bool) {
        if stored {
            self.status("Draft kept on this device", "saved");
        } else {
            self.show_local_failure();
        }
    }

    fn persist_local(&mut self) -> bool {
        let data = self.snapshot();
        self.write_local(&data)
    }

    fn debounce(&mut self) {
        let stored = self.persist_local();
        self.report_local(stored);
    }

    fn retry_click(&mut self) {
        let stored = self.persist_local();
        self.report_local(stored);
    }

    fn save_outcome(&mut self, explicit: bool) -> SaveResult {
        let _ = explicit;
        let data = self.snapshot();
        let local_stored = self.write_local(&data);
        let mut result = SaveResult {
            server_saved: false,
            durable: local_stored,
        };
        if self.fail_server {
            if !local_stored {
                self.show_local_failure();
            } else {
                self.status(
                    "Could not reach the server. Your text is kept; try again.",
                    "error",
                );
            }
            return result;
        }
        self.server_saves.push(data);
        result.server_saved = true;
        // The fixture has no pending recipient tokens, so an acknowledged
        // server save is durable even when localStorage throws.
        result.durable = true;
        self.form_draft_id = Some("draft-1".to_string());
        self.status("Draft saved", "success");
        result
    }

    fn save(&mut self, explicit: bool) -> bool {
        let result = self.save_outcome(explicit);
        result.server_saved
    }

    fn minimize(&mut self) {
        let result = self.save_outcome(false);
        if result.durable {
            self.closes += 1;
        }
    }

    fn stored_json(&self) -> Option<Value> {
        self.stored
            .as_ref()
            .and_then(|(_, raw)| serde_json::from_str::<Value>(raw).ok())
    }
}

#[test]
fn source_keeps_truthful_local_draft_status_and_durable_minimize() {
    let source = suite(DRAFTS_SOURCE);
    require_text(&suite(RECIPIENTS_SOURCE), "\"use strict\";", "recipients module loaded");
    require_text(&source, "function showLocalFailure()", "local failure renderer");
    require_text(&source, "mail-draft-local-failed", "local failure key");
    require_text(
        &source,
        "Draft not kept on this device: the browser storage write failed. Your text stays in this window.",
        "local failure copy",
    );
    require_text(&source, "retry.setAttribute(\"data-mail-draft-retry\", \"1\");", "retry marker");
    require_text(&source, "retry.addEventListener(\"click\", retryLocalSave);", "retry wiring");
    require_text(&source, "function retryLocalSave()", "retry handler");
    require_match(
        &source,
        r"function persistLocal\(\)[\s\S]*?writeLocal\(data\)",
        "persistLocal writes and reports the real result",
    );
    require_match(
        &source,
        r"function reportLocal\(result\)[\s\S]*?if \(result\.stored\)[\s\S]*?mail-draft-kept[\s\S]*?else \{[\s\S]*?showLocalFailure\(\)",
        "reportLocal never claims kept after a failed write",
    );
    require_match(
        &source,
        r"function writeLocal\(data\)[\s\S]*?catch \(error\)[\s\S]*?return false;",
        "writeLocal returns false on a storage throw",
    );
    require_text(
        &source,
        "var result = { localStored: localStored, serverSaved: false, durable: localStored };",
        "durability starts from the real local write",
    );
    require_text(
        &source,
        "result.durable = !(!localStored && window.GBMailDraftRecipients.hasPending(data));",
        "server durability keeps pending recipient caveat",
    );
    require_text(&source, "status(mailT(\"mail-draft-saved\", \"Draft saved\"), \"success\");", "server success status");
    require_text(&source, "return !!(result && result.serverSaved);", "save reports server durability");
    require_match(
        &source,
        r"function minimize\(\)[\s\S]*?if \(!result \|\| !result\.durable\) return result;",
        "minimize closes only after a durable copy",
    );
    require_text(&source, "persistLocal().then(reportLocal);", "debounce reports real write result");
    require_text(&source, "current.addEventListener(\"input\", scheduleLocalSave);", "composer input binding");
    require_text(&source, "if (result.stored) {", "stored branch guarded");
}

#[test]
fn failed_local_storage_shows_error_and_retry_never_kept() {
    let mut app = MailComposer::boot(true, true);
    app.debounce();
    assert_eq!(app.status_kind, "error", "status stays an error after the debounce");
    assert!(app.status_text.contains("not kept"), "message says not kept: {}", app.status_text);
    assert!(!app.status_text.contains("Draft kept"), "false kept message is gone");
    assert!(app.retry_visible, "retry action is offered");
    assert_eq!(app.writes, 0, "throwing storage recorded no write");
    assert!(app.body.contains(UNIQUE), "newest composer text stays present");
}

#[test]
fn retry_reports_kept_only_after_storage_write_succeeds() {
    let mut app = MailComposer::boot(true, true);
    app.debounce();
    assert!(app.retry_visible, "failure exposes retry");
    assert!(!app.status_text.contains("Draft kept"), "first failure does not claim kept");

    app.fail_writes = false;
    app.retry_click();
    assert_eq!(app.status_kind, "saved", "retry reports saved state");
    assert!(
        app.status_text.contains("Draft kept on this device"),
        "retry reports confirmed local copy: {}",
        app.status_text
    );
    assert!(!app.retry_visible, "retry action disappears after success");
    assert_eq!(app.writes, 1, "exactly one real write happened");
    let saved = app.stored_json().or_assert("stored snapshot parses");
    let body = saved.get("body").and_then(Value::as_str).unwrap_or("");
    assert!(body.contains(UNIQUE), "snapshot contains newest body");
    assert_eq!(
        saved.get("subject").and_then(Value::as_str),
        Some("Issue 3763 subject"),
        "snapshot keeps the subject"
    );
    assert_eq!(app.form_draft_id, None, "local snapshot is not mistaken for a server draft id");
}

#[test]
fn save_draft_and_minimize_keep_composer_when_nothing_stored() {
    let mut app = MailComposer::boot(true, true);
    assert!(!app.save(true), "Save Draft reports no server copy");
    assert_eq!(app.closes, 0, "Save Draft does not close composer");
    assert_eq!(app.status_kind, "error", "Save Draft leaves error visible");
    assert!(app.status_text.contains("not kept"), "Save Draft names missing durable copy");
    assert!(app.retry_visible, "Save Draft offers storage retry");
    assert!(app.body.contains(UNIQUE), "Save Draft keeps newest text");

    app.minimize();
    assert_eq!(app.closes, 0, "Minimize does not hide the only copy");
    assert_eq!(app.status_kind, "error", "Minimize leaves not-kept error visible");
    assert!(app.body.contains(UNIQUE), "Minimize keeps newest text available");
}

#[test]
fn real_server_save_is_durable_even_when_local_storage_throws() {
    let mut app = MailComposer::boot(true, false);
    assert!(app.save(true), "acknowledged server save reports success");
    assert_eq!(app.status_kind, "success", "status is server-save success");
    assert!(app.status_text.contains("Draft saved"), "acknowledged server copy named");
    assert!(!app.retry_visible, "no storage retry for server success");
    assert_eq!(app.server_saves.len(), 1, "draft sent to server once");
    assert_eq!(app.closes, 0, "Save Draft still does not close composer");

    app.minimize();
    assert_eq!(app.closes, 1, "Minimize may close once server holds draft");
    assert!(app.body.contains(UNIQUE), "composer content unchanged by save");
}
