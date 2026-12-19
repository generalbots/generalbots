use super::autoresponder::{accepted, AutoForm, ErrorNode, SaveStart};
use super::support::{require_text, suite};

struct App {
    form: AutoForm,
    triggers: usize,
}

fn boot(
    enabled: bool,
    start: Option<&str>,
    end: Option<&str>,
    body: Option<&str>,
) -> App {
    let start_value = match start {
        Some(value) => value,
        None => "2027-01-14T10:00",
    };
    let end_value = match end {
        Some(value) => value,
        None => "2027-01-20T10:00",
    };
    let body_value = match body {
        Some(value) => value,
        None => "I am away until January 20.",
    };
    let mut form = AutoForm::new(enabled, start_value, end_value, "Away", body_value);
    form.bind();
    App { form, triggers: 0 }
}

fn save_and_settle(app: &mut App) -> bool {
    match app.form.save() {
        SaveStart::Pending(_) => app.form.respond(accepted()),
        SaveStart::Resolved(value) => value,
    }
}

fn assert_blocked(app: &App, field_id: &str, message_part: &str) {
    assert_eq!(app.triggers, 0, "no request is issued");
    assert_eq!(app.form.closes, 0, "dialog stays open for correction");
    assert_eq!(
        app.form.field_invalid(field_id),
        Some("true"),
        "{field_id} is marked invalid"
    );
    let node = match app.form.errors.get(field_id) {
        Some(value) => value,
        None => {
            assert!(false, "{field_id} has an error message node");
            return;
        }
    };
    assert!(!node.hidden, "{field_id} error is visible");
    assert!(
        node.text.contains(message_part),
        "{field_id} explains reason: {}",
        node.text
    );
    let expected_id = ErrorNode::id_for(field_id);
    assert_eq!(
        app.form.field_describedby(field_id),
        Some(expected_id.as_str()),
        "{field_id} is described by its error"
    );
    assert_eq!(
        app.form.focus.as_deref(),
        Some(field_id),
        "first invalid field keeps focus: {field_id}"
    );
}

#[test]
fn autoresponder_validation_static_contract() {
    let panels = suite("mail/modules/02_panels_compose.js");
    require_text(&panels, "function saveAutoResponder()", "save entry point");
    require_text(&panels, "responder.save(form)", "save delegates to module");
    let module = suite("mail/modules/02g_autoresponder_validation.js");
    require_text(&module, "mail-autoreply-error-date-invalid", "date error key");
    require_text(&module, "mail-autoreply-error-end-before-start", "order error key");
    require_text(&module, "mail-autoreply-error-body", "body error key");
    require_text(&module, "endAt <= startAt", "equal or reversed end rejected");
    require_text(&module, "if (!enabled || !enabled.checked) return true;", "disabled always allowed");
    require_text(&module, "if (!rawValue(body))", "empty body rejected");
    require_text(&module, "form.addEventListener(", "submit listener bound");
}

#[test]
fn end_before_start_is_rejected_without_request() {
    let mut app = boot(true, Some("2027-01-14T10:00"), Some("2027-01-10T10:00"), None);
    assert!(!save_and_settle(&mut app));
    assert_blocked(&app, "autoresponder-end", "after the start date");
    assert_eq!(app.form.start, "2027-01-14T10:00", "start stays visible");
    assert_eq!(app.form.end, "2027-01-10T10:00", "end stays editable");
    assert_eq!(app.form.requests.len(), 0, "no save request");
}

#[test]
fn end_equal_to_start_is_rejected_without_request() {
    let mut app = boot(true, Some("2027-01-14T10:00"), Some("2027-01-14T10:00"), None);
    assert!(!save_and_settle(&mut app));
    assert_blocked(&app, "autoresponder-end", "after the start date");
}

#[test]
fn whitespace_only_message_is_rejected() {
    let mut app = boot(true, None, None, Some("   \n\t  "));
    assert!(!save_and_settle(&mut app));
    assert_blocked(&app, "autoresponder-body", "Write the reply");
    assert_eq!(app.form.start, "2027-01-14T10:00", "valid schedule retained");
}

#[test]
fn partial_or_invalid_schedule_is_rejected() {
    let mut missing_end = boot(true, None, Some(""), None);
    assert!(!save_and_settle(&mut missing_end));
    assert_blocked(&missing_end, "autoresponder-end", "valid start and end date");

    let mut missing_start = boot(true, Some(""), None, None);
    assert!(!save_and_settle(&mut missing_start));
    assert_blocked(&missing_start, "autoresponder-start", "valid start and end date");

    let mut invalid_end = boot(true, None, Some("not-a-date"), None);
    assert!(!save_and_settle(&mut invalid_end));
    assert_blocked(&invalid_end, "autoresponder-end", "valid start and end date");
}

#[test]
fn valid_enabled_reply_is_submitted_once() {
    let mut app = boot(true, None, None, None);
    assert!(save_and_settle(&mut app));
    assert_eq!(app.form.requests.len(), 1, "exactly one save request");
    assert_eq!(app.triggers, 0, "legacy htmx submit is not used");
    assert_eq!(app.form.closes, 1, "valid reply closes dialog");
    assert_eq!(app.form.field_invalid("autoresponder-end"), None, "no invalid marker");
    let stale = app.form.errors.get("autoresponder-end");
    assert!(
        matches!(stale, None) || matches!(stale, Some(node) if node.hidden),
        "no stale error stays visible"
    );
}

#[test]
fn invalid_native_submit_is_canceled_before_htmx_runs() {
    let mut app = boot(true, None, Some("2027-01-10T10:00"), None);
    assert_eq!(app.form.listeners_submit, 1, "validation submit listener bound");
    let (prevented, stopped, start) = app.form.submit_listener();
    assert_eq!(prevented, 1, "invalid submit default prevented");
    assert_eq!(stopped, 1, "remaining listeners never run");
    assert_eq!(start, SaveStart::Resolved(false));
    assert_eq!(app.form.requests.len(), 0, "no request is issued");
    assert_blocked(&app, "autoresponder-end", "after the start date");
}

#[test]
fn correcting_invalid_field_submits_and_clears_error() {
    let mut app = boot(true, None, Some("2027-01-10T10:00"), None);
    assert!(!save_and_settle(&mut app));
    assert_eq!(app.triggers, 0, "reversed schedule is blocked");
    assert!(
        matches!(app.form.errors.get("autoresponder-end"), Some(node) if !node.hidden),
        "reason is visible"
    );
    app.form.end = "2027-01-20T10:00".to_string();
    assert!(save_and_settle(&mut app));
    assert_eq!(app.form.requests.len(), 1, "corrected schedule submitted once");
    assert!(
        matches!(app.form.errors.get("autoresponder-end"), Some(node) if node.hidden),
        "stale reason is hidden"
    );
    assert_eq!(app.form.field_invalid("autoresponder-end"), None, "field no longer invalid");
}

#[test]
fn disabling_responder_with_expired_schedule_is_allowed() {
    let mut app = boot(
        false,
        Some("2020-01-01T09:00"),
        Some("2020-01-02T09:00"),
        Some(""),
    );
    assert!(save_and_settle(&mut app));
    assert_eq!(app.form.requests.len(), 1, "disabled responder may still save");
    assert_eq!(app.form.closes, 1, "dialog closes");
}

#[test]
fn both_dates_empty_is_indefinite_absence() {
    let mut app = boot(true, Some(""), Some(""), None);
    assert!(save_and_settle(&mut app));
    assert_eq!(app.form.requests.len(), 1, "indefinite reply with message valid");
    assert_eq!(app.form.closes, 1, "dialog closes");
}
