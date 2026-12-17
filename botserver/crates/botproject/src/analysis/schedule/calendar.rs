use std::collections::{HashMap, HashSet};
use chrono::{Datelike, NaiveDate};
use chrono::Weekday as ChronoWeekday;

use crate::types::{ProjectSettings, Weekday};

/// #3745 — the forward/backward passes walk at most twenty years of working
/// days. A malformed calendar (every declared weekday closed) must terminate
/// instead of spinning forever.
const MAX_CALENDAR_STEPS: u64 = 7320;

/// #3745 — civil dates plus the project's working week and holidays. Every
/// pass uses this calendar, so a Friday-to-Monday edge spans the weekend
/// instead of counting two working days.
pub(super) struct WorkCalendar {
    working_days: Vec<Weekday>,
    holidays: HashSet<NaiveDate>,
    /// #4277 — date-specific shutdowns and exceptional working days.
    exceptions: HashMap<NaiveDate, bool>,
}

impl WorkCalendar {
    pub(super) fn from_settings(settings: &ProjectSettings) -> Self {
        let working_days = if settings.working_days.is_empty() {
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
        let mut exceptions = HashMap::new();
        for exception in &settings.calendar_exceptions {
            exceptions.insert(exception.date, exception.working);
        }
        Self {
            working_days,
            holidays: settings.holidays.iter().copied().collect(),
            exceptions,
        }
    }

    fn is_working(&self, date: NaiveDate) -> bool {
        if let Some(working) = self.exceptions.get(&date) {
            return *working;
        }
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

    fn next_working(&self, date: NaiveDate) -> NaiveDate {
        let mut cursor = date;
        for _ in 0..MAX_CALENDAR_STEPS {
            if self.is_working(cursor) {
                return cursor;
            }
            cursor = match cursor.succ_opt() {
                Some(next) => next,
                None => return cursor,
            };
        }
        cursor
    }

    fn prev_working(&self, date: NaiveDate) -> NaiveDate {
        let mut cursor = date;
        for _ in 0..MAX_CALENDAR_STEPS {
            if self.is_working(cursor) {
                return cursor;
            }
            cursor = match cursor.pred_opt() {
                Some(prev) => prev,
                None => return cursor,
            };
        }
        cursor
    }

    pub(super) fn snap(&self, date: NaiveDate) -> NaiveDate {
        if self.is_working(date) {
            date
        } else {
            self.next_working(date)
        }
    }

    /// Snap backwards for latest dates: a non-working latest finish moves to the
    /// previous working day instead of past the deadline.
    pub(super) fn snap_back(&self, date: NaiveDate) -> NaiveDate {
        if self.is_working(date) {
            date
        } else {
            self.prev_working(date)
        }
    }

    fn step_after(&self, date: NaiveDate) -> NaiveDate {
        match date.succ_opt() {
            Some(next) => self.next_working(next),
            None => date,
        }
    }

    fn step_before(&self, date: NaiveDate) -> NaiveDate {
        match date.pred_opt() {
            Some(prev) => self.prev_working(prev),
            None => date,
        }
    }

    /// Signed working-day shift. `shift(day, 1)` is the next working day after
    /// `day`; a non-working start is snapped in the direction of travel first.
    pub(super) fn shift(&self, date: NaiveDate, delta: i64) -> NaiveDate {
        let forward = delta >= 0;
        let mut cursor = if self.is_working(date) {
            date
        } else if forward {
            self.next_working(date)
        } else {
            self.prev_working(date)
        };
        let steps = delta.unsigned_abs().min(MAX_CALENDAR_STEPS);
        for _ in 0..steps {
            cursor = if forward {
                self.step_after(cursor)
            } else {
                self.step_before(cursor)
            };
        }
        cursor
    }

    /// Working days in `[from, to)`. Matches the client's `countWorkingDays`.
    pub(super) fn count_working_days(&self, from: NaiveDate, to: NaiveDate) -> i64 {
        let mut cursor = from;
        let mut count = 0_i64;
        let mut steps = 0_u64;
        while cursor < to && steps < MAX_CALENDAR_STEPS {
            if self.is_working(cursor) {
                count += 1;
            }
            cursor = match cursor.succ_opt() {
                Some(next) => next,
                None => break,
            };
            steps += 1;
        }
        count
    }
}

pub(super) fn add_days(date: NaiveDate, days: i64) -> NaiveDate {
    date.checked_add_signed(chrono::Duration::days(days)).unwrap_or(date)
}

