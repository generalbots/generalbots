//! #4293 — calendar-month subtraction with the explicit month-end rule.

use chrono::{Datelike, NaiveDate};

/// Subtract calendar months with one explicit month-end rule: keep the same
/// day of month, clamped to the last day of the target month. So 31 May minus
/// three months is 28 February (29 February in a leap year), never 3 March.
pub fn subtract_calendar_months(date: NaiveDate, months: u32) -> NaiveDate {
    let total = i64::from(date.year()) * 12 + i64::from(date.month0()) - i64::from(months);
    let year = i32::try_from(total.div_euclid(12)).unwrap_or(date.year());
    let month = (total.rem_euclid(12) + 1) as u32;
    let day = date.day().min(last_day_of_month(year, month));
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or(date)
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year.saturating_add(1), 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|first| first.pred_opt())
        .map(|date| date.day())
        .unwrap_or(28)
}

pub(super) fn calendar_months_between(earlier: NaiveDate, later: NaiveDate) -> i64 {
    if later <= earlier {
        return 0;
    }
    let mut months = (i64::from(later.year()) - i64::from(earlier.year())) * 12
        + i64::from(later.month()) - i64::from(earlier.month());
    if later.day() < earlier.day() {
        months -= 1;
    }
    months.max(0)
}
