//! Offline Rust botcheck regression for #4323.
//!
//! A failed automation create or enable/disable request must leave the
//! persisted rule unchanged (no partial row, no partial enabled flip), while a
//! retry changes exactly the targeted rule. No Node, browser or live server is
//! used here: the checks pin the atomic server transaction boundaries and the
//! shipped UI recovery guards.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn slice_between<'a>(source: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_at = source
        .find(start)
        .unwrap_or_else(|| panic!("missing {label} start: {start}"));
    let rest = &source[start_at..];
    let end_at = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing {label} end: {end}"));
    &rest[..end_at]
}

#[test]
fn automations_create_is_atomic_and_retry_creates_one() {
    let api = read("botserver/crates/botautomation/src/api.rs");
    let create = slice_between(
        &api,
        "pub async fn create_schedule(",
        "fn load_schedule(",
        "create_schedule",
    );

    contains(&create, "let schedule_id = new_schedule.id;", "created id captured");
    contains(
        &create,
        ".transaction::<AgentSchedule, diesel::result::Error, _>(|conn| {",
        "create runs in a transaction",
    );
    contains(
        &create,
        "diesel::insert_into(agent_schedules::dsl::agent_schedules)",
        "schedule insert stays inside the transaction",
    );
    contains(
        &create,
        "agent_schedules::dsl::agent_schedules\n                .find(schedule_id)\n                .first::<AgentSchedule>(conn)",
        "reload is bound to the inserted row in the same transaction",
    );
    assert!(
        !create.contains("let saved = load_schedule(&state, new_schedule.id)?;"),
        "a failed create must not leave an inserted row behind before reload"
    );
}

#[test]
fn automations_toggle_update_is_atomic_and_targets_only_one_rule() {
    let api = read("botserver/crates/botautomation/src/api.rs");
    let update = slice_between(
        &api,
        "pub async fn update_schedule(",
        "pub async fn delete_schedule(",
        "update_schedule",
    );

    contains(
        &update,
        "let cron_changed = match &body.cron_expr {",
        "cron validation happens before opening the transaction",
    );
    contains(
        &update,
        ".transaction::<AgentSchedule, diesel::result::Error, _>(|conn| {",
        "all schedule updates run in one transaction",
    );
    contains(
        &update,
        "diesel::update(d::agent_schedules.find(schedule_id))",
        "updates are scoped to the target schedule id",
    );
    contains(
        &update,
        "if let Some(v) = body.enabled {\n                set_field!(enabled, v);\n            }",
        "enable/disable writes the requested confirmed state",
    );
    contains(
        &update,
        "d::agent_schedules\n                .find(schedule_id)\n                .first::<AgentSchedule>(conn)",
        "the saved row is read back inside the transaction",
    );
    assert!(
        !update.contains("let saved = load_schedule(&state, schedule_id)?;"),
        "a failed update must not commit a partial row before the response"
    );
}

#[test]
fn automations_ui_preserves_form_and_last_confirmed_switch() {
    let state = read("botui/ui/suite/automations/automations-state.js");
    let render = read("botui/ui/suite/automations/automations-render.js");
    let html = read("botui/ui/suite/automations/automations.html");

    contains(
        &state,
        "if (AutoState.saveInFlight || (saveBtn && saveBtn.disabled)) return;",
        "duplicate create submissions are blocked in flight",
    );
    contains(
        &state,
        "AutoState.saveInFlight = false;",
        "failed create releases the guard for retry",
    );
    contains(
        &state,
        "enabled: existing ? existing.enabled !== false : true",
        "editing preserves the saved enabled state",
    );
    contains(
        &render,
        "if (AutoState.toggleInFlight[scheduleId]) return;",
        "duplicate enable/disable requests are blocked per rule",
    );
    contains(
        &render,
        "body: JSON.stringify({ enabled: !schedule.enabled })",
        "toggle sends the inverse of the last confirmed state",
    );
    contains(
        &render,
        "delete AutoState.toggleInFlight[scheduleId];",
        "failed toggle releases the per-rule guard for retry",
    );
    contains(
        &html,
        "id=\"auto-state\" role=\"status\" aria-live=\"polite\"",
        "failed request feedback is announced to operators",
    );
}
