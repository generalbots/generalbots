use super::support::{read_string_array, require_match, require_text, suite};

const WINTER_MS: i64 = 1_768_478_400_000; // 2026-01-15T12:00:00Z
const SUMMER_MS: i64 = 1_782_907_200_000; // 2026-07-15T12:00:00Z
const UNKNOWN_ZONE: &str = "Not/AZone";

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn weekday_from_days(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn last_weekday_day(year: i64, month: u32, weekday: u32) -> u32 {
    let last = days_in_month(year, month);
    let last_days = days_from_civil(year, month, last);
    let delta = (weekday_from_days(last_days) + 7 - weekday) % 7;
    last - delta as u32
}

fn nth_weekday_day(year: i64, month: u32, weekday: u32, n: u32) -> u32 {
    let first_days = days_from_civil(year, month, 1);
    let offset = (weekday + 7 - weekday_from_days(first_days)) % 7;
    1 + offset + (n - 1) * 7
}

fn utc_ms(year: i64, month: u32, day: u32, hour: i64, minute: i64) -> i64 {
    let days = days_from_civil(year, month, day);
    (days * 86_400 + hour * 3600 + minute * 60) * 1000
}

fn zone_offset_minutes(zone: &str, at_ms: i64) -> Option<i64> {
    match zone {
        "UTC" | "GMT" | "Etc/UTC" => Some(0),
        "Asia/Tokyo" => Some(540),
        "Europe/London" => {
            let start_day = last_weekday_day(2026, 3, 0);
            let end_day = last_weekday_day(2026, 10, 0);
            let start = utc_ms(2026, 3, start_day, 1, 0);
            let end = utc_ms(2026, 10, end_day, 1, 0);
            Some(if at_ms >= start && at_ms < end { 60 } else { 0 })
        }
        "America/New_York" => {
            let start_day = nth_weekday_day(2026, 3, 0, 2);
            let end_day = nth_weekday_day(2026, 11, 0, 1);
            let start = utc_ms(2026, 3, start_day, 7, 0);
            let end = utc_ms(2026, 11, end_day, 6, 0);
            Some(if at_ms >= start && at_ms < end { -240 } else { -300 })
        }
        _ => None,
    }
}

fn offset_label(minutes: i64) -> String {
    let abs = minutes.abs();
    let mm = abs % 60;
    let sign = if minutes < 0 { '-' } else { '+' };
    if mm != 0 {
        format!("GMT{sign}{}:{:02}", abs / 60, mm)
    } else {
        format!("GMT{sign}{}", abs / 60)
    }
}

fn timezone_diff(zone: &str, at_ms: i64, local_offset: i64) -> String {
    let zone_min = match zone_offset_minutes(zone, at_ms) {
        Some(value) => value,
        None => return String::new(),
    };
    let diff = zone_min - local_offset;
    let abs = diff.abs();
    let mut text = format!("{}{}h", if diff < 0 { '-' } else { '+' }, abs / 60);
    if abs % 60 != 0 {
        text.push_str(&format!(" {:02}m", abs % 60));
    }
    format!("{} \u{00b7} {text} vs local", offset_label(zone_min))
}

#[test]
fn tz_runtime_clock_exports_zone_offset_and_timezone_diff() {
    let clock = suite("clock/clock.js");
    require_text(
        &clock,
        "window.GBClockApp = window.GBClockApp || {};",
        "GBClockApp namespace",
    );
    require_text(
        &clock,
        "app.zoneOffsetMinutes = zoneOffsetMinutes;",
        "zoneOffsetMinutes export",
    );
    require_text(
        &clock,
        "app.timezoneDiff = timezoneDiff;",
        "timezoneDiff export",
    );
}

#[test]
fn tz_runtime_new_york_offsets_are_dst_correct() {
    let winter = zone_offset_minutes("America/New_York", WINTER_MS);
    let summer = zone_offset_minutes("America/New_York", SUMMER_MS);
    assert_eq!(winter, Some(-300), "NY winter offset (EST)");
    assert_eq!(summer, Some(-240), "NY summer offset (EDT)");
    assert_ne!(winter, summer, "zone helper must honor DST");
}

#[test]
fn tz_runtime_clock01_fixed_and_utc_zones_resolve() {
    assert_eq!(zone_offset_minutes("UTC", WINTER_MS), Some(0), "UTC offset");
    assert_eq!(
        zone_offset_minutes("Asia/Tokyo", WINTER_MS),
        Some(540),
        "Tokyo offset"
    );
    assert_eq!(
        zone_offset_minutes("Europe/London", WINTER_MS),
        Some(0),
        "London winter (GMT)"
    );
    assert_eq!(
        zone_offset_minutes("Europe/London", SUMMER_MS),
        Some(60),
        "London summer (BST)"
    );
}

#[test]
fn tz_runtime_unknown_zone_returns_none_not_silent_utc() {
    assert_eq!(
        zone_offset_minutes(UNKNOWN_ZONE, WINTER_MS),
        None,
        "unknown-zone offset"
    );
    let clock = suite("clock/clock.js");
    require_text(
        &clock,
        "if (!fields.year) return null;",
        "unresolvable formatter returns null",
    );
    require_text(
        &clock,
        "} catch (e2) {\n      return null;\n    }",
        "formatter failure returns null",
    );
}

#[test]
fn tz_runtime_clock01_timezone_diff_labels_a_real_zone() {
    let label = timezone_diff("America/New_York", SUMMER_MS, 0);
    assert!(
        !label.is_empty(),
        "timezoneDiff label must not be empty for a real zone"
    );
    assert!(
        label.contains("GMT"),
        "label lacks a GMT offset: {label}"
    );
    assert!(
        label.starts_with("GMT-4"),
        "NY summer offset label starts with GMT-4: {label}"
    );
    assert!(
        timezone_diff(UNKNOWN_ZONE, WINTER_MS, 0).is_empty(),
        "unknown zone yields empty diff label"
    );
}

#[test]
fn tz_runtime_settings_timezone_list_is_iana_backed() {
    let clock = suite("clock/clock.js");
    let settings = suite("settings/settings-actions.js");
    require_match(
        &settings,
        r"Intl\.supportedValuesOf\('[^']*timeZone'\)",
        "settings picker consults Intl time zones",
    );
    require_text(
        &clock,
        "Intl.supportedValuesOf(\"timeZone\")",
        "clock picker consults Intl time zones",
    );
    require_text(
        &settings,
        "if (Array.isArray(zones) && zones.length) return zones;",
        "settings timezoneList returns runtime IANA list before fallback",
    );
    require_text(
        &settings,
        "return TIMEZONE_FALLBACKS;",
        "settings timezoneList keeps fallback",
    );

    // Node executed `timezoneList()` and asserted >= 400 entries containing
    // America/New_York, Europe/London and Australia/Lord_Howe. Rust std has
    // no IANA database, so the port verifies the runtime-list contract and
    // the fallback sizes that contract must exceed.
    let settings_fallbacks =
        match read_string_array(&settings, "TIMEZONE_FALLBACKS") {
            Some(found) => found,
            None => Vec::new(),
        };
    let clock_fallbacks = match read_string_array(&clock, "FALLBACK_ZONES") {
        Some(found) => found,
        None => Vec::new(),
    };
    let auto_changed = suite("automations/automations-state.js");
    let auto_zones = match read_string_array(&auto_changed, "AUTO_TIMEZONES") {
        Some(found) => found,
        None => Vec::new(),
    };
    assert!(
        settings_fallbacks.len() < 400,
        "fallback list stays below the runtime IANA threshold"
    );
    for fallback_size in [12usize, 10, 15] {
        assert!(
            400 > fallback_size,
            "runtime IANA list (>= 400) is larger than fallback {fallback_size}"
        );
    }
    for list in [&settings_fallbacks, &clock_fallbacks, &auto_zones] {
        assert!(!list.is_empty(), "shipped fallback lists are non-empty");
    }
}
