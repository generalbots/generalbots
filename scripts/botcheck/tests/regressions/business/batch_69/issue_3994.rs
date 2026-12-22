use super::plan_calendar::{
    ny_add_days, ny_civil_string, ny_days_between, ny_local_hour, ny_start_of_day,
    ny_timestamp_ms, CivilDate, HOUR_MS,
};
use super::support::{require_text, suite};

fn frozen(year: i32, month: u32, day: u32, hour: i64) -> i64 {
    ny_timestamp_ms(CivilDate::new(year, month, day), hour, 0)
}

#[test]
fn plan_calendar_day_offsets_match_offline_regression() {
    let helpers = suite("plan/modules/01_state_helpers.js");
    require_text(&helpers, "function startOfDay(timestamp)", "start of day helper");
    require_text(&helpers, "function today() {", "today helper");
    require_text(
        &helpers,
        "Date.UTC(now.getFullYear(), now.getMonth(), now.getDate(), 12, 0, 0, 0)",
        "today anchors the local civil day at noon UTC",
    );
    require_text(&helpers, "function addDays(timestamp, count)", "calendar addDays helper");
    require_text(&helpers, "function daysBetween(a, b) { return dayNumber(b) - dayNumber(a); }", "civil daysBetween");
    require_text(&helpers, "function timelineBounds(tasks, currentDay = today())", "timeline bounds helper");
    let actions = suite("plan/modules/03_editor_actions.js");
    require_text(&actions, "promptNewTask", "new-task editor action present");

    let now = frozen(2026, 12, 15, 16);
    let today = ny_start_of_day(now);
    assert_eq!(ny_civil_string(today), "2026-12-15");
    assert_eq!(ny_local_hour(today), 0);

    let deadline = ny_add_days(today, 7);
    assert_eq!(ny_civil_string(deadline), "2026-12-22");
    assert_eq!(ny_days_between(today, deadline), 7);

    let suggestion = ny_add_days(today, 7);
    assert_eq!(ny_civil_string(suggestion), "2026-12-22");

    let mar14 = frozen(2026, 3, 14, 16);
    let seed_now = ny_start_of_day(mar14);
    let offsets = [-14i64, -7, -2, 0, 3, 10, 16];
    let starts: Vec<i64> = offsets.iter().map(|offset| ny_add_days(seed_now, *offset)).collect();
    let ends: Vec<i64> = [-7i64, -2, 10, 8, 12, 18, 20]
        .iter()
        .map(|offset| ny_add_days(seed_now, *offset))
        .collect();
    assert_eq!(starts.len(), 7);
    assert_eq!(ny_civil_string(starts[0]), "2026-02-28");
    assert_eq!(ny_civil_string(ends[0]), "2026-03-07");
    assert_eq!(ny_days_between(starts[0], ends[0]), 7);
    assert_eq!(ny_days_between(starts[1], ends[1]), 5);
    assert_eq!((ends[1] - starts[1]) / HOUR_MS, 119);
    assert_eq!(ny_civil_string(starts[6]), "2026-03-30");
    assert_eq!(ny_civil_string(ends[6]), "2026-04-03");
    assert_eq!(ny_days_between(starts[6], ends[6]), 4);

    let horizon_end = ny_add_days(seed_now, 30);
    let total_days = ny_days_between(starts[0], horizon_end) + 4;
    assert_eq!(ny_civil_string(horizon_end), "2026-04-13");
    assert_eq!(total_days, 48);

    let noon_monday = frozen(2026, 12, 1, 12);
    let noon_next_monday = frozen(2026, 12, 8, 12);
    assert_eq!(ny_days_between(noon_monday, noon_next_monday), 7);
    let monday_late = ny_timestamp_ms(CivilDate::new(2026, 12, 1), 23, 59);
    assert_eq!(ny_days_between(noon_monday, monday_late), 0);

    let saturday = frozen(2026, 10, 31, 9);
    let sunday = ny_add_days(saturday, 1);
    assert_eq!(ny_civil_string(sunday), "2026-11-01");
    assert_eq!(ny_local_hour(sunday), 9);
    assert_eq!((sunday - saturday) / HOUR_MS, 25);
    let new_year = ny_add_days(frozen(2026, 12, 31, 12), 1);
    assert_eq!(ny_civil_string(new_year), "2027-01-01");

    let same_day = frozen(2026, 12, 15, 12);
    assert_eq!(ny_add_days(same_day, 0), same_day);
    assert_eq!(ny_days_between(same_day, same_day), 0);
    let same_bounds_total = ny_days_between(same_day, ny_add_days(same_day, 30)) + 4;
    assert_eq!(same_bounds_total, 34);
    let empty_bounds_total = ny_days_between(today, ny_add_days(today, 30)) + 4;
    assert_eq!(empty_bounds_total, 34);
}
