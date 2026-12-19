//! Port of `botui/tests/clock_timezone_diff.test.js` (#3532): timezone offset
//! and diff formatting from `botui/ui/suite/clock/clock.js`.
//!
//! The JS test re-executes under `TZ=America/Sao_Paulo`; Rust std has no tzdb,
//! so this port embeds the tested zones' 2026 offset rules (including the
//! London/LA DST transitions) and pins the local reader to Sao Paulo (-180).

use crate::apps_ui::batch_03::folder_root::util::{read_or_record, Checks};
use std::path::Path;

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (year + if month <= 2 { 1 } else { 0 }, month as u32, day as u32)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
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

fn local_fixture_offset() -> Option<i64> {
    // The original test forces `TZ=America/Sao_Paulo`, fixed at GMT-3 in 2026.
    Some(-180)
}

fn offset_for_zone(zone: &str, at_ms: i64) -> Option<i64> {
    let days = at_ms.div_euclid(86_400_000);
    let (year, _, _) = civil_from_days(days);
    match zone {
        "UTC" | "GMT" | "Etc/UTC" => Some(0),
        "America/Sao_Paulo" => Some(-180),
        "Asia/Tokyo" => Some(540),
        "Asia/Kolkata" => Some(330),
        "Europe/London" => {
            let start_day = last_weekday_day(year, 3, 0);
            let end_day = last_weekday_day(year, 10, 0);
            let start = utc_ms(year, 3, start_day, 1, 0);
            let end = utc_ms(year, 10, end_day, 1, 0);
            Some(if at_ms >= start && at_ms < end { 60 } else { 0 })
        }
        "America/Los_Angeles" => {
            let start_day = nth_weekday_day(year, 3, 0, 2);
            let end_day = nth_weekday_day(year, 11, 0, 1);
            let start = utc_ms(year, 3, start_day, 10, 0);
            let end = utc_ms(year, 11, end_day, 9, 0);
            Some(if at_ms >= start && at_ms < end { -420 } else { -480 })
        }
        "America/New_York" => {
            let start_day = nth_weekday_day(year, 3, 0, 2);
            let end_day = nth_weekday_day(year, 11, 0, 1);
            let start = utc_ms(year, 3, start_day, 7, 0);
            let end = utc_ms(year, 11, end_day, 6, 0);
            Some(if at_ms >= start && at_ms < end { -240 } else { -300 })
        }
        _ => None,
    }
}

pub fn zone_offset_minutes(zone: &str, at_ms: i64) -> Option<i64> {
    if zone.is_empty() {
        return local_fixture_offset();
    }
    offset_for_zone(zone, at_ms)
}

pub fn pad(value: i64, width: usize) -> String {
    format!("{:0>width$}", value.abs())
}

pub fn offset_label(minutes: i64) -> String {
    let abs = minutes.abs();
    let mm = abs % 60;
    let sign = if minutes < 0 { '-' } else { '+' };
    if mm != 0 {
        format!("GMT{sign}{}:{}", abs / 60, pad(mm, 2))
    } else {
        format!("GMT{sign}{}", abs / 60)
    }
}

pub fn timezone_diff(zone: &str, at_ms: i64) -> String {
    let Some(zone_min) = zone_offset_minutes(zone, at_ms) else {
        return String::new();
    };
    let Some(local_min) = zone_offset_minutes("", at_ms) else {
        return offset_label(zone_min);
    };
    let diff = zone_min - local_min;
    let abs = diff.abs();
    let mut text = format!("{}{}h", if diff < 0 { '-' } else { '+' }, abs / 60);
    if abs % 60 != 0 {
        text.push(' ');
        text.push_str(&pad(abs % 60, 2));
        text.push('m');
    }
    format!("{} \u{00b7} {text} vs local", offset_label(zone_min))
}

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();
    let source = read_or_record(root, "botui/ui/suite/clock/clock.js", &mut checks);
    checks.check(
        source.contains("app.timezoneDiff = timezoneDiff;"),
        "timezoneDiff is exposed on GBClockApp",
    );
    checks.check(
        source.contains("app.zoneOffsetMinutes = zoneOffsetMinutes;"),
        "zoneOffsetMinutes is exposed on GBClockApp",
    );

    let at = 1_794_484_800_000i64; // 2026-11-12T12:00:00Z
    checks.eq(
        &timezone_diff("America/Sao_Paulo", at),
        "GMT-3 \u{00b7} +0h vs local",
        "local zone shows GMT-3 and +0h",
    );
    checks.eq(
        &timezone_diff("", at),
        "GMT-3 \u{00b7} +0h vs local",
        "no zone selected behaves as local",
    );
    checks.eq(
        &timezone_diff("Asia/Tokyo", at),
        "GMT+9 \u{00b7} +12h vs local",
        "Tokyo is twelve hours ahead of Sao Paulo",
    );
    checks.eq(
        &timezone_diff("Europe/London", at),
        "GMT+0 \u{00b7} +3h vs local",
        "London in November is GMT+0, three hours ahead",
    );
    checks.eq(
        &timezone_diff("Asia/Kolkata", at),
        "GMT+5:30 \u{00b7} +8h 30m vs local",
        "half-hour offsets keep their minutes",
    );
    checks.eq(
        &timezone_diff("UTC", at),
        "GMT+0 \u{00b7} +3h vs local",
        "UTC (bare GMT label) resolves to offset 0",
    );
    checks.eq(
        &timezone_diff("America/Los_Angeles", at),
        "GMT-8 \u{00b7} -5h vs local",
        "Los Angeles is five hours behind",
    );
    checks.check(
        zone_offset_minutes("UTC", at) == Some(0),
        "UTC offset minutes is zero",
    );
    checks.check(
        zone_offset_minutes("America/Sao_Paulo", at) == Some(-180),
        "Sao Paulo offset minutes is -180",
    );
    checks.check(
        zone_offset_minutes("", at) == Some(-180),
        "empty zone reports the reader's own offset",
    );
    checks.finish("clock_timezone_diff")
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_timezone_diff_ports_all_assertions() -> Result<(), String> {
        let root = crate::apps_ui::batch_03::folder_root::util::find_root();
        super::run(&root)
    }

    #[test]
    fn london_and_los_angeles_dst_transitions() {
        // 2026-07-01T12:00:00Z is inside both DST windows.
        let summer = 1_782_907_200_000i64;
        assert_eq!(super::zone_offset_minutes("Europe/London", summer), Some(60));
        assert_eq!(
            super::zone_offset_minutes("America/Los_Angeles", summer),
            Some(-420)
        );
        // 2026-01-15T12:00:00Z is standard time in both.
        let winter = 1_768_478_400_000i64;
        assert_eq!(super::zone_offset_minutes("Europe/London", winter), Some(0));
        assert_eq!(
            super::zone_offset_minutes("America/Los_Angeles", winter),
            Some(-480)
        );
    }
}
