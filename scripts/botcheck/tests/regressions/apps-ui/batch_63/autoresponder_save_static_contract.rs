use super::autoresponder::{
    accepted, rejected, unconfirmed, AutoForm, SaveStart, SAVE_FAILED, SAVED, SAVING,
};
use super::support::{require_text, suite};

fn boot() -> AutoForm {
    let mut form = AutoForm::new(true, "", "", "Away", "I am away until Monday.");
    form.internal_only = false;
    form.bind();
    form
}

fn status_of(form: &AutoForm) -> &str {
    form.status_text.as_str()
}

#[test]
fn autoresponder_save_static_contract() {
    let source = suite("mail/modules/02g_autoresponder_validation.js");
    require_text(&source, "function validate(form)", "validation entry point");
    require_text(&source, "function save(form)", "save entry point");
    require_text(&source, "payload.persisted !== true", "persisted acknowledgement required");
    require_text(&source, "if (!isCurrent(root, token)) return false;", "stale reply ignored");
    require_text(&source, SAVING, "saving status string");
    require_text(&source, SAVED, "saved status string");
    require_text(&source, SAVE_FAILED, "failure status string");
    require_text(&source, "data-autoresponder-saving", "duplicate save guard");
    let panels = suite("mail/modules/02_panels_compose.js");
    require_text(&panels, "responder.save(form)", "dialog delegates to save");
}

#[test]
fn nothing_is_announced_until_acknowledgement() {
    let mut app = boot();
    let start = app.save();
    assert!(matches!(start, SaveStart::Pending(0)), "first save pending");
    assert_eq!(app.requests.len(), 1, "one save sends one request");
    let request = &app.requests[0];
    assert_eq!(request.url, "/api/ui/email/auto-responder", "route");
    assert_eq!(request.method, "POST", "save is a POST");
    assert_eq!(
        request.entries.get("body").map(String::as_str),
        Some("I am away until Monday."),
        "form values travel with request"
    );
    assert_eq!(app.notices.len(), 0, "no success before acknowledgement");
    assert_eq!(app.closes, 0, "dialog stays open while pending");
    assert_eq!(status_of(&app), SAVING, "status says save is running");
    assert_eq!(app.status_role, "status", "progress line role");
    assert_eq!(app.status_aria_live, "polite", "progress line polite");
    assert!(!app.status_hidden, "progress line visible");

    let saved = app.respond(accepted());
    assert!(saved, "save resolves true after acknowledgement");
    assert_eq!(app.notices.len(), 1, "one success announced");
    assert_eq!(app.notices[0].message, SAVED);
    assert_eq!(app.notices[0].kind, "success", "announcement is success");
    assert_eq!(app.closes, 1, "dialog closes after ack");
    assert_eq!(status_of(&app), SAVED);
}

#[test]
fn rejected_write_keeps_form_open_with_values() {
    let mut app = boot();
    let start = app.save();
    assert!(matches!(start, SaveStart::Pending(0)));
    let status = rejected(503);
    assert_eq!(status.status, 503, "server status carried on rejected response");
    let saved = app.respond(status);
    assert!(!saved, "rejected write does not report success");
    assert_eq!(app.closes, 0, "dialog stays open after failure");
    assert_eq!(app.notices.len(), 1, "failure announced once");
    assert_eq!(app.notices[0].kind, "error", "announcement is error");
    assert_eq!(app.notices[0].message, SAVE_FAILED);
    assert!(app.enabled, "toggle unchanged");
    assert_eq!(app.subject, "Away", "subject unchanged");
    assert_eq!(app.body, "I am away until Monday.", "message unchanged");
    assert_eq!(status_of(&app), SAVE_FAILED, "dialog explains failure");
    assert!(app.status_error, "status line marks error");
}

#[test]
fn success_flag_without_persisted_is_not_acknowledgement() {
    let mut app = boot();
    let start = app.save();
    assert!(matches!(start, SaveStart::Pending(0)));
    let saved = app.respond(unconfirmed());
    assert!(!saved, "unconfirmed write is failure");
    assert_eq!(app.closes, 0, "dialog stays open");
    assert_eq!(app.notices.len(), 1, "absent ack shows error");
    assert_eq!(app.notices[0].kind, "error");
}

#[test]
fn second_save_while_pending_sends_nothing() {
    let mut app = boot();
    let first = app.save();
    let second = app.save();
    assert!(matches!(first, SaveStart::Pending(0)));
    assert_eq!(second, SaveStart::Resolved(false), "second activation ignored");
    assert_eq!(app.requests.len(), 1, "duplicate sends nothing");
    let first_result = app.respond(accepted());
    assert!(first_result, "first save completes");
    assert_eq!(app.closes, 1, "dialog closes once");
}

#[test]
fn late_reply_cannot_close_reopened_dialog() {
    let mut app = boot();
    let first = app.save();
    assert!(matches!(first, SaveStart::Pending(0)));
    app.remove_attr("data-autoresponder-saving");
    let second = app.save();
    assert!(matches!(second, SaveStart::Pending(1)));
    assert_eq!(app.requests.len(), 2, "reopened dialog starts its own save");
    let stale = app.respond(accepted());
    assert!(!stale, "stale save stays unacknowledged");
    assert_eq!(app.closes, 0, "stale ack closes nothing");
    assert_eq!(app.notices.len(), 0, "stale ack announces nothing");
    let current = app.respond(accepted());
    assert!(current, "current save completes");
    assert_eq!(app.closes, 1, "only current dialog closes");
}

#[test]
fn enter_submits_once_and_never_reaches_htmx() {
    let mut app = boot();
    assert_eq!(app.listeners_submit, 1, "module binds form submit");
    let (prevented, stopped, start) = app.submit_listener();
    assert_eq!(prevented, 1, "native submit prevented");
    assert_eq!(stopped, 1, "htmx listener never sees event");
    assert!(matches!(start, SaveStart::Pending(0)));
    assert_eq!(app.requests.len(), 1, "one submit sends one request");
    app.respond(accepted());
    assert_eq!(app.closes, 1, "acknowledged save closes");
}
