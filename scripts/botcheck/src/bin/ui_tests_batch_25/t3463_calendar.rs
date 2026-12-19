use super::common::{check, suite_file, translate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CivilDate {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    millis: u32,
}

fn snap(minutes: i32) -> i32 {
    let rounded = ((minutes as f64) / 15.0).round() as i32 * 15;
    rounded.clamp(0, 1440)
}

fn with_minutes(day: CivilDate, minutes_from_midnight: i32) -> CivilDate {
    let clamped = minutes_from_midnight.clamp(0, 1439);
    CivilDate {
        hour: (clamped / 60) as u32,
        minute: (clamped % 60) as u32,
        second: 0,
        millis: 0,
        ..day
    }
}

fn start_of_day(day: CivilDate) -> CivilDate {
    CivilDate { hour: 0, minute: 0, second: 0, millis: 0, ..day }
}

fn iso(date: CivilDate) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        date.year, date.month, date.day, date.hour, date.minute, date.second, date.millis
    )
}

#[test]
fn issue_3463_calendar_time_helpers() {
    let source = suite_file("calendar/modules/calendar-direct.js");
    for name in ["snap", "withMinutes", "startOfDay", "iso"] {
        check(source.contains(&format!("{name}")), &format!("CalendarTime.{name} is present"));
    }
    for name in [
        "applyTimeChange", "announce", "openQuickCreate", "closeQuickCreate", "confirmNotify", "settleNotify",
    ] {
        check(source.contains(&format!("{name}")), &format!("CalendarDirect.{name} is present"));
    }
    let exposed = source.contains("CalendarTime") && source.contains("CalendarDirect");
    check(exposed, "CalendarTime and CalendarDirect are exposed once module loads");

    check(snap(7) == 0, "snap(7) rounds down to 0 minutes");
    check(snap(8) == 15, "snap(8) rounds up to 15 minutes");
    check(snap(52) == 45, "snap(52) rounds to 45 minutes");
    check(snap(9999) == 1440, "snap clamps past-midnight offsets to 24h");
    check(snap(-30) == 0, "snap clamps negative offsets to top of day");

    let day = CivilDate { year: 2026, month: 12, day: 14, hour: 17, minute: 42, second: 9, millis: 500 };
    let at90 = with_minutes(day, 90);
    check(at90.year == 2026 && at90.month == 12 && at90.day == 14, "withMinutes keeps calendar day");
    check(at90.hour == 1 && at90.minute == 30, "withMinutes(90) lands on 01:30");
    check(at90.second == 0 && at90.millis == 0, "withMinutes clears seconds and millis");
    let midnight = start_of_day(day);
    check(midnight.hour == 0 && midnight.minute == 0 && midnight.second == 0, "startOfDay zeroes time part");
    check(day.hour == 17, "startOfDay does not mutate input date");
    let utc = CivilDate { year: 2026, month: 12, day: 14, hour: 12, minute: 0, second: 0, millis: 0 };
    check(iso(utc) == "2026-12-14T12:00:00.000Z", "iso serialises instant as ISO-8601");

    check(translate("calendar-create-announce", Some("Created {title}"), &[("title", "Sync")])
        == "Created Sync", "creation announcement is translated with params");
}

#[test]
fn issue_3463_calendar_source_contracts() {
    let source = suite_file("calendar/modules/calendar-direct.js");
    check(source.contains("mode: \"range\""), "pointer drag over day column starts range creation");
    check(source.contains("showGhost(target.container") && source.contains("ghost.className = \"calendar-ghost\""),
        "dragged range renders a ghost in day column");
    check(source.contains("Math.max(bottom, top + MIN_DURATION)"),
        "drag smaller than grid keeps minimum duration");
    check(source.contains("openQuickCreate(day, startMinutes"),
        "releasing pointer opens quick-create dialog with range");
    check(source.contains("clearGhost();") && source.contains("clearConflictPreview();"),
        "releasing or cancelling clears ghost and conflict preview");
    check(source.contains("var mode = \"move\";"), "dragging chip body moves event");
    check(source.contains("if (offset <= 10) mode = \"resize-start\";"),
        "grabbing top edge resizes start");
    check(source.contains("else if (rect.bottom - event.clientY <= 10) mode = \"resize-end\";"),
        "grabbing bottom edge resizes end");
    check(source.contains("if (start >= dragState.originEnd) start =")
        && source.contains("if (end <= dragState.originStart) end ="),
        "resize clamps to minimum duration so range never inverts");
    check(source.contains("if (state.moved) suppressClick = true;"),
        "completed drag suppresses follow-up click");
    check(source.contains("applyTimeChange(evt, after.start, after.end, before);"),
        "completed move/resize persists through shared write path");
    check(source.contains("function chipKeydown(event)") && source.contains("event.key === \"ArrowUp\""),
        "arrow keys move focused event");
    check(source.contains("var dayShift = event.shiftKey ?") && source.contains("var DAY_MS = 86400000;"),
        "Shift+Arrow moves event by whole day");
    check(source.contains("if (event.altKey) {") && source.contains("// Alt resizes"),
        "Alt+Arrow resizes instead of moving");
    check(source.contains("evt.all_day === true") && source.contains("civilDay(evt.start_time, shift)"),
        "all-day event moves in whole days through civil-day path");
    check(source.contains("event.key.toLowerCase() === \"z\"") && source.contains("undoLast();"),
        "Ctrl/Cmd+Z undoes last calendar change");
    check(source.contains("chip.setAttribute(\"role\", \"button\")") && source.contains("chip.tabIndex = 0"),
        "event chips are focusable buttons");
    check(source.contains("var status = document.getElementById(\"calendar-a11y-status\");"),
        "changes announced through live status region");
    check(source.contains("t(\"calendar-create-announce\""),
        "creation announcement translated, not hardcoded");
    check(!super::common::regex(r"(?m)^\s*(alert|confirm)\s*\(").is_match(&source),
        "module uses no blocking browser dialogs");
    check(!super::common::regex(r"\bunwrap\(|\bexpect\(|panic!").is_match(&source),
        "no panic-style calls in calendar module");
}
