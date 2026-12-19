//! Port of botui/ui/suite/calendar/tests/month_navigation_test.js.

use super::common::js_encode_uri_component;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CivilDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn date_from_month_index(year: i32, month_one_based: i32, day: u32) -> CivilDate {
    let total = year * 12 + (month_one_based - 1);
    let normalized_year = total.div_euclid(12);
    let normalized_month = total.rem_euclid(12) as u32 + 1;
    let clamped_day = day.min(days_in_month(normalized_year, normalized_month)).max(1);
    CivilDate {
        year: normalized_year,
        month: normalized_month,
        day: clamped_day,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarState {
    pub current_view: String,
    pub current_date: CivilDate,
    pub selected_date: CivilDate,
}

impl CalendarState {
    pub fn new(year: i32, month: u32, day: u32, view: &str) -> Self {
        let date = CivilDate { year, month, day };
        Self {
            current_view: view.to_string(),
            current_date: date,
            selected_date: date,
        }
    }

    /// Rust port of `CalendarModule.navigate(direction)` in month view.
    pub fn navigate_month(&mut self, direction: i32) {
        let next = date_from_month_index(
            self.current_date.year,
            self.current_date.month as i32 + direction,
            1,
        );
        let last = days_in_month(next.year, next.month);
        let selected = CivilDate {
            year: next.year,
            month: next.month,
            day: self.selected_date.day.min(last),
        };
        self.selected_date = selected;
        self.current_date = selected;
    }

    pub fn month_view_start(&self) -> CivilDate {
        date_from_month_index(self.current_date.year, self.current_date.month as i32 - 1, 1)
    }

    pub fn month_view_end(&self) -> CivilDate {
        let total = self.current_date.year * 12 + self.current_date.month as i32;
        let year = total.div_euclid(12);
        let month = total.rem_euclid(12) as u32 + 1;
        CivilDate {
            year,
            month,
            day: days_in_month(year, month),
        }
    }
}

pub fn iso_utc_midnight(date: CivilDate) -> String {
    format!(
        "{:04}-{:02}-{:02}T00:00:00.000Z",
        date.year, date.month, date.day
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestRecord {
    pub url: String,
    pub start: String,
    pub end: String,
}

pub fn month_events_request(state: &CalendarState) -> RequestRecord {
    let start_date = state.month_view_start();
    let end_date = state.month_view_end();
    // JS uses `new Date(year, month + 2, 0)` for end: last day of the month
    // after the current month.
    let end_of_month = CivilDate {
        year: end_date.year,
        month: end_date.month,
        day: days_in_month(end_date.year, end_date.month),
    };
    let start = iso_utc_midnight(start_date);
    let end = iso_utc_midnight(end_of_month);
    RequestRecord {
        url: format!(
            "/api/calendar/events?start={}&end={}",
            js_encode_uri_component(&start),
            js_encode_uri_component(&end)
        ),
        start,
        end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: [(i32, u32, u32, i32, [i32; 3]); 4] = [
        (2026, 12, 12, 1, [2027, 1, 12]),
        (2027, 1, 31, 1, [2027, 2, 28]),
        (2028, 3, 31, -1, [2028, 2, 29]),
        (2027, 1, 1, -1, [2026, 12, 1]),
    ];

    #[test]
    fn month_navigation_handles_rollover_short_months_and_leap_years() {
        for (year, month, day, direction, expected) in CASES {
            let mut state = CalendarState::new(year, month, day, "month");
            state.navigate_month(direction);
            for date in [state.selected_date, state.current_date] {
                assert_eq!(
                    [date.year, date.month as i32, date.day as i32],
                    expected
                );
            }
            let request = month_events_request(&state);
            // The month view buffers one month on each side. `expected` is
            // [year, month, day] in JS one-based months.
            let (buffer_start_year, buffer_start_month) = if expected[1] == 1 {
                (expected[0] - 1, 12)
            } else {
                (expected[0], expected[1] - 1)
            };
            let expected_start = format!(
                "{:04}-{:02}-01T00:00:00.000Z",
                buffer_start_year, buffer_start_month
            );
            assert_eq!(request.start, expected_start);
            assert!(request.url.contains("start="));
        }
    }

    #[test]
    fn month_view_end_buffers_one_month_after_current() {
        let state = CalendarState::new(2026, 12, 12, "month");
        let request = month_events_request(&state);
        assert_eq!(request.start, "2026-11-01T00:00:00.000Z");
        assert_eq!(request.end, "2027-01-31T00:00:00.000Z");
    }
}
