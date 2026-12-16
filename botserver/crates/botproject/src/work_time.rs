//! #4277 — shared working-time arithmetic for create, update, schedule, Gantt
//! and XML exchange. Dates alone are not enough for split shifts, overnight
//! windows or sub-day edits, so this module keeps exact local timestamps.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday as ChronoWeekday};

use crate::types::{ProjectSettings, Weekday, WorkingWindow};

const MAX_STEPS: u64 = 7320;

fn weekday_of(date: NaiveDate) -> Weekday {
    match date.weekday() {
        ChronoWeekday::Mon => Weekday::Monday,
        ChronoWeekday::Tue => Weekday::Tuesday,
        ChronoWeekday::Wed => Weekday::Wednesday,
        ChronoWeekday::Thu => Weekday::Thursday,
        ChronoWeekday::Fri => Weekday::Friday,
        ChronoWeekday::Sat => Weekday::Saturday,
        ChronoWeekday::Sun => Weekday::Sunday,
    }
}

fn is_working_day(settings: &ProjectSettings, date: NaiveDate) -> bool {
    let days = if settings.working_days.is_empty() {
        vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ]
    } else {
        settings.working_days.clone()
    };
    days.contains(&weekday_of(date)) && !settings.holidays.contains(&date)
}

fn next_working(settings: &ProjectSettings, mut cursor: NaiveDate) -> NaiveDate {
    for _ in 0..MAX_STEPS {
        if is_working_day(settings, cursor) {
            return cursor;
        }
        cursor = match cursor.succ_opt() {
            Some(next) => next,
            None => return cursor,
        };
    }
    cursor
}

fn prev_working(settings: &ProjectSettings, mut cursor: NaiveDate) -> NaiveDate {
    for _ in 0..MAX_STEPS {
        if is_working_day(settings, cursor) {
            return cursor;
        }
        cursor = match cursor.pred_opt() {
            Some(prev) => prev,
            None => return cursor,
        };
    }
    cursor
}

pub(crate) fn shift_working_days(settings: &ProjectSettings, date: NaiveDate, delta: i64) -> NaiveDate {
    let forward = delta >= 0;
    let mut cursor = if is_working_day(settings, date) {
        date
    } else if forward {
        next_working(settings, date)
    } else {
        prev_working(settings, date)
    };
    for _ in 0..delta.unsigned_abs().min(MAX_STEPS) {
        cursor = if forward {
            cursor.succ_opt().map(|d| next_working(settings, d)).unwrap_or(cursor)
        } else {
            cursor.pred_opt().map(|d| prev_working(settings, d)).unwrap_or(cursor)
        };
    }
    cursor
}

pub(crate) fn working_end_date(settings: &ProjectSettings, start: NaiveDate, span_days: u32) -> NaiveDate {
    let snapped = if is_working_day(settings, start) {
        start
    } else {
        next_working(settings, start)
    };
    shift_working_days(settings, snapped, i64::from(span_days))
}

pub(crate) fn working_duration_days(settings: &ProjectSettings, start: NaiveDate, end: NaiveDate) -> u32 {
    if end < start {
        return 0;
    }
    let mut count = 0_u32;
    let mut cursor = start;
    for _ in 0..MAX_STEPS {
        if cursor > end {
            break;
        }
        if is_working_day(settings, cursor) {
            count = count.saturating_add(1);
        }
        cursor = match cursor.succ_opt() {
            Some(next) => next,
            None => break,
        };
    }
    count
}

fn default_windows(hours_per_day: f32) -> Vec<(u32, u32)> {
    let total = (f64::from(hours_per_day.max(0.1)) * 60.0).round() as u32;
    if total <= 240 {
        return vec![(480, 480 + total)];
    }
    let half = ((total.saturating_sub(60)) / 2).min(240).max(1);
    let afternoon = total.saturating_sub(half + 60).max(1);
    vec![
        (480, 480 + half),
        (480 + half + 60, 480 + half + 60 + afternoon),
    ]
}

/// Working windows for one civil day, in absolute minutes from that day's
/// midnight. Overnight windows end above 1440.
pub(crate) fn windows_for_day(settings: &ProjectSettings, date: NaiveDate) -> Vec<(u32, u32)> {
    let weekday = weekday_of(date);
    let mut windows: Vec<(u32, u32)> = settings
        .working_windows
        .iter()
        .filter(|window| window.weekday == weekday)
        .map(WorkingWindow::minutes)
        .collect();
    if windows.is_empty() && !settings.working_windows.is_empty() {
        return Vec::new();
    }
    if windows.is_empty() {
        windows = default_windows(settings.hours_per_day);
    }
    windows.sort_unstable();
    windows
}

impl WorkingWindow {
    fn minutes(&self) -> (u32, u32) {
        let end = if self.end_minute <= self.start_minute {
            self.end_minute.saturating_add(1440)
        } else {
            self.end_minute
        };
        (self.start_minute, end)
    }
}

fn datetime_of(date: NaiveDate, minute: u32) -> NaiveDateTime {
    let extra_days = i64::from(minute / 1440);
    let minute_of_day = minute % 1440;
    let base = date.and_hms_opt(0, 0, 0).unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(1970, 1, 1)
            .unwrap_or(date)
            .and_hms_opt(0, 0, 0)
            .unwrap_or_default()
    });
    base + Duration::days(extra_days)
        + Duration::minutes(i64::from(minute_of_day))
}

pub(crate) fn minute_of_day(datetime: NaiveDateTime) -> u32 {
    datetime.num_seconds_from_midnight() / 60
}

/// Advance a civil timestamp by working minutes (or elapsed minutes when the
/// task is elapsed-duration). Unsupported all-closed calendars terminate at
/// the configured bound.
pub(crate) fn add_working_minutes(
    settings: &ProjectSettings,
    start: NaiveDateTime,
    minutes: u32,
    elapsed: bool,
) -> NaiveDateTime {
    if elapsed {
        return start + Duration::minutes(i64::from(minutes));
    }
    let mut remaining = i64::from(minutes);
    if remaining <= 0 {
        return start;
    }
    let mut day = start.date();
    let mut cursor = minute_of_day(start);
    for _ in 0..MAX_STEPS {
        if !is_working_day(settings, day) {
            day = next_working(settings, day);
            cursor = 0;
            continue;
        }
        let windows = windows_for_day(settings, day);
        let mut consumed_any = false;
        for (from_raw, to_raw) in windows {
            let from = from_raw.max(cursor);
            if from >= to_raw {
                continue;
            }
            consumed_any = true;
            let available = i64::from(to_raw - from);
            if remaining <= available {
                let end = from + remaining as u32;
                return datetime_of(day, end);
            }
            remaining -= available;
            cursor = to_raw;
        }
        if remaining > 0 || !consumed_any {
            day = match day.succ_opt() {
                Some(next) => next_working(settings, next),
                None => break,
            };
            cursor = 0;
        }
    }
    datetime_of(day, cursor)
}

/// Inverse helper: working minutes between two civil timestamps.
pub(crate) fn working_minutes_between(
    settings: &ProjectSettings,
    start: NaiveDateTime,
    end: NaiveDateTime,
) -> i64 {
    if end <= start {
        return 0;
    }
    let mut total = 0_i64;
    let mut day = start.date();
    let end_day = end.date();
    let start_minute = minute_of_day(start);
    let end_minute = minute_of_day(end);
    for _ in 0..MAX_STEPS {
        if day > end_day {
            break;
        }
        if is_working_day(settings, day) {
            let low = if day == start.date() { start_minute } else { 0 };
            let high = if day == end_day { end_minute } else { 24 * 60 };
            for (from, to) in windows_for_day(settings, day) {
                let lo = from.max(low);
                let hi = to.min(high);
                if hi > lo {
                    total += i64::from(hi - lo);
                }
            }
        }
        if day == end_day {
            break;
        }
        day = match day.succ_opt() {
            Some(next) => next,
            None => break,
        };
    }
    total
}

pub(crate) fn datetime_from_date_and_minute(date: NaiveDate, minute: u32) -> NaiveDateTime {
    let time = NaiveTime::from_num_seconds_from_midnight_opt((minute % 1440) * 60, 0)
        .unwrap_or_else(|| NaiveTime::from_hms_opt(0, 0, 0).unwrap_or_default());
    date.and_time(time)
}
