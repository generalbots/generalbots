use super::support::{require_match, require_text, suite};
use super::timeclock_model::{setup_world, TimeclockModel};

#[test]
fn timeclock_source_contract_is_present() {
    let source = suite("timeclock/timeclock.js");
    require_text(
        &source,
        "var overtimeUnconfirmed = null;",
        "timeclock tracks unconfirmed overtime snapshots",
    );
    require_text(
        &source,
        "if (overtimePending) {",
        "timeclock coalesces repeated submits",
    );
    require_match(
        &source,
        r"function overtimeFormOwns\(form, sent\)",
        "timeclock checks form ownership before closing",
    );
    require_text(
        &source,
        "submit.setAttribute(\"aria-disabled\", String(!!overtimePending));",
        "timeclock exposes pending state on submit",
    );
    require_text(
        &source,
        "/api/timeclock/forms/overtime",
        "timeclock posts the overtime form endpoint",
    );
    require_text(
        &source,
        "timeclock-overtime-unconfirmed",
        "timeclock has the unknown-outcome copy key",
    );
}

#[test]
fn repeated_submit_and_click_after_enter_send_once() {
    let mut world = setup_world();
    world.submit_form();
    world.submit_form();
    assert_eq!(
        world.requests.len(),
        1,
        "two submit events send one request"
    );
    assert_eq!(
        world.submit_attrs.get("aria-disabled").map(String::as_str),
        Some("true"),
        "submit is marked busy"
    );
    assert_eq!(
        world.form_attrs.get("aria-busy").map(String::as_str),
        Some("true"),
        "dialog is marked busy"
    );
    assert!(
        world.dialog_status.contains("Sending the overtime request"),
        "progress is visible in the dialog"
    );
    assert!(!world.open_focused, "progress does not move focus to the page");
    let body = &world.requests[0].body;
    let keys = body.keys().map(String::as_str).collect::<Vec<_>>();
    assert_eq!(
        keys,
        vec![
            "client_offset_minutes",
            "client_timezone",
            "date",
            "employee_id",
            "hours",
            "reason"
        ]
    );
    assert_eq!(
        body.get("employee_id").map(String::as_str),
        Some("Employee A")
    );
    assert_eq!(
        body.get("reason").map(String::as_str),
        Some("First request")
    );

    let mut second = setup_world();
    second.submit_form();
    second.submit_form();
    assert_eq!(
        second.requests.len(),
        1,
        "Enter then click sends one request"
    );
    assert_eq!(
        second.submit_attrs.get("aria-disabled").map(String::as_str),
        Some("true")
    );
}

#[test]
fn invalid_form_keeps_every_value() {
    let mut world = TimeclockModel::new();
    world.form_valid = false;
    world.open_click();
    world.submit_form();
    assert_eq!(world.requests.len(), 0, "invalid form sends nothing");
    assert_eq!(
        world.field_value("employee_id"),
        "Employee A",
        "employee survives validation"
    );
    assert_eq!(
        world.field_value("reason"),
        "First request",
        "reason survives validation"
    );
    assert_eq!(
        world.submit_attrs.get("aria-disabled").map(String::as_str),
        Some("false"),
        "no pending state on an invalid form"
    );
}

#[test]
fn refusal_allows_correction_and_lost_reply_stays_unconfirmed() {
    let mut world = setup_world();
    world.submit_form();
    world.resolve_refusal(422, "Invalid date");
    assert_eq!(world.requests.len(), 1, "refusal does not resend");
    assert_eq!(
        world.submit_attrs.get("aria-disabled").map(String::as_str),
        Some("false"),
        "pending clears after a refusal"
    );
    assert_eq!(
        world.field_value("reason"),
        "First request",
        "refused values stay in the form"
    );
    assert!(
        world.dialog_status.contains("Invalid date"),
        "refusal reason is shown"
    );
    world.set_field("reason", "Corrected request");
    world.submit_form();
    assert_eq!(
        world.requests.len(),
        2,
        "a corrected submission is a new request"
    );

    let mut lost = setup_world();
    lost.submit_form();
    lost.reject_lost_reply();
    assert_eq!(
        lost.requests.len(),
        1,
        "a lost reply is never retried automatically"
    );
    assert_eq!(lost.page_status, "", "a lost reply is not reported as success");
    assert!(
        !lost.page_status.to_lowercase().contains("sent"),
        "no success copy after an unknown outcome"
    );
    assert!(
        lost.dialog_status.contains("could not be confirmed"),
        "unknown outcome explains recovery"
    );
    lost.submit_form();
    assert_eq!(
        lost.requests.len(),
        1,
        "the same snapshot is not resent while unconfirmed"
    );
    lost.set_field("reason", "Different request");
    lost.submit_form();
    assert_eq!(
        lost.requests.len(),
        2,
        "changed values form a new submission"
    );
}

#[test]
fn pending_survives_close_and_reopen_and_success_allows_new_request() {
    let mut world = setup_world();
    world.submit_form();
    world.cancel_click();
    assert!(world.modal_hidden, "cancel hides the dialog");
    world.open_click();
    assert!(!world.modal_hidden, "reopen shows the dialog");
    assert!(
        world.dialog_status.contains("Sending the overtime request"),
        "reopen restores the pending message"
    );
    assert_eq!(
        world.submit_attrs.get("aria-disabled").map(String::as_str),
        Some("true"),
        "reopen keeps the submit busy"
    );
    world.submit_form();
    assert_eq!(
        world.requests.len(),
        1,
        "reopening does not create a second request"
    );

    let mut success = setup_world();
    success.submit_form();
    success.resolve_success();
    assert!(success.modal_hidden, "confirmed success closes the dialog");
    assert_eq!(success.form_reset_count, 1, "confirmed success resets the form");
    assert!(
        success.page_status.contains("Overtime request sent"),
        "success is reported on the page"
    );
    assert_eq!(
        success.submit_attrs.get("aria-disabled").map(String::as_str),
        Some("false"),
        "pending clears after success"
    );
    assert_eq!(success.htmx_triggers, 1, "the overtime list refreshes");
    success.open_click();
    success.set_field("employee_id", "Employee B");
    success.set_field("reason", "Second request");
    success.submit_form();
    assert_eq!(
        success.requests.len(),
        2,
        "a new request after success is sent"
    );
    assert_eq!(
        success.requests[1].body.get("reason").map(String::as_str),
        Some("Second request")
    );
}
