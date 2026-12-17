use super::calendar_race::CalendarRace;
use super::common::{require_match, require_text, suite};
use super::date_time::{parse_iso_ms, MINUTE_MS};
use serde_json::Value;

fn iso(hour: u32, minute: u32) -> String {
    format!("2026-12-16T{hour:02}:{minute:02}:00.000Z")
}

fn slots(start: String, end: String) -> Vec<(String, String)> {
    vec![(start, end)]
}

fn request_value(race: &CalendarRace, index: usize, key: &str) -> Value {
    match race.request(index).and_then(|request| request.query.get(key)) {
        Some(value) => value.clone(),
        None => Value::Null,
    }
}

fn as_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        _ => None,
    }
}

#[test]
fn calendar_slot_race_and_draft_recheck() {
    let free_slots = suite("calendar/modules/09_free_slots.js");
    require_text(&free_slots, "var searchVersion = 0;", "search version tracks stale responses");
    require_text(&free_slots, "function invalidate()", "criteria invalidates results");
    require_text(&free_slots, "function isCurrent(search)", "stale responses are ignored");
    require_text(&free_slots, "function criteriaChanged()", "editing criteria asks for a new search");
    require_text(&free_slots, "function checkDraft(", "draft recheck uses free-slots endpoint");
    require_text(
        &free_slots,
        "calendar-free-slot-no-longer-free",
        "draft recheck explains a lost window",
    );
    let prompt = suite("calendar/modules/calendar-invite-prompt.js");
    require_text(&prompt, "CalendarFreeSlots.checkDraft", "quick create rechecks before saving");
    require_text(&prompt, "notify: \"never\"", "quick create never e-mails guests");
    require_text(&prompt, "attendees: []", "quick create has no attendees");
    require_text(&prompt, "function closeQuickCreate()", "successful save closes quick create");
    require_text(&prompt, "selectedAvailability", "availability rides with the draft");

    let mut race = CalendarRace::new();
    race.open();
    let slow = race.submit();
    assert!(slow.is_some(), "first search submits");
    let first_index = match slow {
        Some(index) => index,
        None => 0,
    };
    assert_eq!(first_index, 0);
    race.edit("duration", "60");
    let latest = race.submit();
    assert_eq!(latest, Some(1));
    assert_eq!(
        as_i64(&request_value(&race, 0, "duration_minutes")),
        Some(30),
        "first search asks for 30 minutes"
    );
    assert_eq!(
        as_i64(&request_value(&race, 1, "duration_minutes")),
        Some(60),
        "latest search asks for 60 minutes"
    );

    race.resolve_search(1, slots(iso(15, 0), iso(16, 0)), 1);
    assert_eq!(race.results_len(), 1, "latest response renders one slot");
    let latest_button = race.first_result();
    assert!(
        matches!(&latest_button, Some(button) if button.start_iso == iso(15, 0)),
        "latest response shows the 60-minute slot"
    );

    race.resolve_search(
        0,
        slots(iso(12, 0), iso(12, 30)),
        1,
    );
    let first_after = race.first_result();
    assert!(
        matches!(&first_after, Some(button) if button.start_iso == iso(15, 0)),
        "a late 30-minute result never replaces the 60-minute search"
    );

    let detached = race.first_result();
    race.edit("day_start", "10:00");
    assert!(
        race.status().contains("Search again"),
        "editing criteria asks the user to search again"
    );
    assert_eq!(race.results_len(), 0, "editing criteria clears rendered slots");
    let stale_click = match &detached {
        Some(button) => race.click_result(button),
        None => false,
    };
    assert!(!stale_click, "a detached old slot cannot open quick create");
    assert!(race.quick_hidden(), "quick create stays closed for the detached slot");

    let closing = race.submit();
    assert_eq!(closing, Some(2));
    race.close();
    assert!(race.modal_hidden(), "close hides the free-slot dialog");
    race.open();
    let reopened = race.submit();
    assert_eq!(reopened, Some(3));
    race.resolve_search(3, slots(iso(15, 0), iso(16, 0)), 1);
    race.reject_search(2);
    assert_eq!(race.results_len(), 1, "the superseded failure does not clear the new result");
    assert!(
        !race.status().contains("Could not search"),
        "a stale rejection does not show an error over the new search"
    );

    let selected = race.first_result();
    let opened = match &selected {
        Some(button) => race.click_result(button),
        None => false,
    };
    assert!(opened, "an active slot opens quick create");
    let start_ms = parse_iso_ms(race.quick_start());
    let end_ms = parse_iso_ms(race.quick_end());
    assert_eq!(
        end_ms.zip(start_ms).map(|(end, start)| end - start),
        Some(60 * MINUTE_MS),
        "the quick-create draft spans the searched duration"
    );
    assert_eq!(
        race.request_count(),
        4,
        "opening a draft has no write or invitation"
    );

    race.set_quick_title("Planning");
    let blocked = race.save();
    assert_eq!(blocked, Some(4), "saving the draft checks availability first");
    assert_eq!(
        race.request(4).map(|request| request.url.as_str()),
        Some("/api/calendar/free-slots")
    );
    assert_eq!(
        as_i64(&request_value(&race, 4, "duration_minutes")),
        Some(60),
        "draft recheck asks for the reviewed duration"
    );
    let blocked_event = race.resolve_check(4, &[], 1);
    assert!(blocked_event.is_none(), "a conflicting time cannot create an event");
    assert_eq!(race.request_count(), 5, "a conflicting time cannot create an event");
    assert_eq!(
        race.quick_title(),
        "Planning",
        "the draft title survives the conflict"
    );
    assert!(
        race.quick_status().contains("no longer free"),
        "the lost window is explained"
    );

    let retried = race.save();
    assert_eq!(retried, Some(5), "retrying rechecks the draft again");
    let created = race.resolve_check(5, &slots(iso(15, 0), iso(16, 0)), 1);
    assert_eq!(created, Some(6), "a free window proceeds to create the event");
    assert_eq!(
        race.request(6).map(|request| request.url.as_str()),
        Some("/api/calendar/events")
    );
    assert_eq!(
        request_value(&race, 6, "notify"),
        Value::String("never".to_string()),
        "quick create asks for no invitation e-mail"
    );
    let attendees = request_value(&race, 6, "attendees");
    assert_eq!(
        attendees.as_array().map(|list| list.len()),
        Some(0),
        "quick create posts no attendees"
    );
    assert!(race.resolve_event(6), "saving the event completes quick create");
    assert!(race.quick_hidden(), "a saved draft closes quick create");
    require_match(&free_slots, r"searchVersion\+\+", "invalidation bumps search version");
}
