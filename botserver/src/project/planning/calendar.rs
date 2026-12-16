//! Calendar helpers for planning calculations. Mirrors the server CPM calendar
//! semantics (working week + holiday exceptions) and adds explicit calendar
//! month arithmetic with a clamped month-end rule (#4293).

use std::collections::HashSet;

use chrono::{Datelike, NaiveDate};
use chrono::Weekday as ChronoWeekday;

use crate::project::{ProjectSettings, Weekday};

const MAX_STEPS: u64 = 20_000;

#[derive(Debug, Clone)]
pub struct WorkCalendar {
    working_days: Vec<Weekday>,
    holidays: HashSet<NaiveDate>,
    pub hours_per_day: f32,
}

impl WorkCalendar {
    pub fn from_settings(settings: &ProjectSettings) -> Self {
        let working_days = if settings.working_days.is_empty() {
            vec![
                Weekday::Monday,
                Weekday::Tuesday,
                Weekday::Wednesday,
                Weekday::Thursday,
                Weekday::Friday,
            ]
        } else {
            settings.working_days.clone()
        };
        let hours_per_day = if settings.hours_per_day > 0.0 {
            settings.hours_per_day
        } else {
            8.0
        };
        Self {
            working_days,
            holidays: settings.holidays.iter().copied().collect(),
            hours_per_day,
        }
    }

    pub fn is_working(&self, date: NaiveDate) -> bool {
        let weekday = match date.weekday() {
            ChronoWeekday::Mon => Weekday::Monday,
            ChronoWeekday::Tue => Weekday::Tuesday,
            ChronoWeekday::Wed => Weekday::Wednesday,
            ChronoWeekday::Thu => Weekday::Thursday,
            ChronoWeekday::Fri => Weekday::Friday,
            ChronoWeekday::Sat => Weekday::Saturday,
            ChronoWeekday::Sun => Weekday::Sunday,
        };
        self.working_days.contains(&weekday) && !self.holidays.contains(&date)
    }

    pub fn next_working(&self, date: NaiveDate) -> NaiveDate {
        let mut cursor = date;
        for _ in 0..MAX_STEPS {
            if self.is_working(cursor) {
                return cursor;
            }
            match cursor.succ_opt() {
                Some(next) => cursor = next,
                None => return cursor,
            }
        }
        cursor
    }

    pub fn prev_working(&self, date: NaiveDate) -> NaiveDate {
        let mut cursor = date;
        for _ in 0..MAX_STEPS {
            if self.is_working(cursor) {
                return cursor;
            }
            match cursor.pred_opt() {
                Some(prev) => cursor = prev,
                None => return cursor,
            }
        }
        cursor
    }

    pub fn snap(&self, date: NaiveDate) -> NaiveDate {
        if self.is_working(date) {
            date
        } else {
            self.next_working(date)
        }
    }

    pub fn snap_back(&self, date: NaiveDate) -> NaiveDate {
        if self.is_working(date) {
            date
        } else {
            self.prev_working(date)
        }
    }

    /// Signed working-day shift. `shift(day, 1)` is the next working day.
    pub fn shift(&self, date: NaiveDate, delta: i64) -> NaiveDate {
        let forward = delta >= 0;
        let mut cursor = if self.is_working(date) {
            date
        } else if forward {
            self.next_working(date)
        } else {
            self.prev_working(date)
        };
        let steps = delta.unsigned_abs().min(MAX_STEPS);
        for _ in 0..steps {
            let next = if forward {
                cursor
                    .succ_opt()
                    .map(|d| self.next_working(d))
                    .unwrap_or(cursor)
            } else {
                cursor
                    .pred_opt()
                    .map(|d| self.prev_working(d))
                    .unwrap_or(cursor)
            };
            if next == cursor && steps > 0 {
                break;
            }
            cursor = next;
        }
        cursor
    }

    /// Inclusive working-day count between two dates (negative when reversed).
    pub fn count_working_days(&self, from: NaiveDate, to: NaiveDate) -> i64 {
        if from == to {
            return 0;
        }
        if to < from {
            return -self.count_working_days(to, from);
        }
        let mut cursor = from;
        let mut count = 0_i64;
        for _ in 0..MAX_STEPS {
            if cursor >= to {
                break;
            }
            if self.is_working(cursor) {
                count += 1;
            }
            match cursor.succ_opt() {
                Some(next) => cursor = next,
                None => break,
            }
        }
        count
    }

    pub fn inclusive_span_days(&self, start: NaiveDate, finish: NaiveDate) -> i64 {
        if finish < start {
            return 0;
        }
        self.count_working_days(start, finish) + 1
    }

    pub fn next_after(&self, date: NaiveDate) -> NaiveDate {
        match date.succ_opt() {
            Some(next) => self.next_working(next),
            None => date,
        }
    }
}

pub fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let first_next = NaiveDate::from_ymd_opt(next_year, next_month, 1);
    match first_next.and_then(|d| d.pred_opt()) {
        Some(last) => last.day(),
        None => 28,
    }
}

/// Subtract whole calendar months, clamping the day to the target month end.
/// May 31 - 3 months = Feb 28 (or Feb 29 in a leap year).
pub fn subtract_months(date: NaiveDate, months: i32) -> NaiveDate {
    let total = date.year() * 12 + i64::from(date.month0() as i32) - i64::from(months);
    let year = total.div_euclid(12) as i32;
    let month = total.rem_euclid(12) as u32 + 1;
    let day = date.day().min(last_day_of_month(year, month));
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or(date)
}

pub fn add_calendar_months(date: NaiveDate, months: i32) -> NaiveDate {
    subtract_months(date, -months)
}

pub fn whole_months_between(earlier: NaiveDate, later: NaiveDate) -> f32 {
    let months = (later.year() - earlier.year()) * 12 + (later.month() as i32 - earlier.month() as i32);
    let day_fraction = if later.day() >= earlier.day() { 0.0 } else { -0.5 };
    (months as f32 + day_fraction).max(0.0)
}

pub fn add_days(date: NaiveDate, days: i64) -> NaiveDate {
    date.checked_add_signed(chrono::Duration::days(days))
        .unwrap_or(date)
}
