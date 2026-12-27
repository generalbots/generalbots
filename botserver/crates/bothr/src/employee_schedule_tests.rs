//! Offline tests for the #4531 employee shift/break lookup.

use chrono::{Duration, NaiveDate, NaiveTime};
use uuid::Uuid;

use crate::employee_schedule::{
    break_windows, build_employee_shift, weekday_matches, ShiftBreakSpec, ShiftSchedule,
};

fn time(hour: u32, minute: u32) -> Option<NaiveTime> {
    NaiveTime::from_hms_opt(hour, minute, 0)
}

fn date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, day)
}

fn schedule(
    weekday: i32,
    start: NaiveTime,
    end: NaiveTime,
    break_minutes: i32,
) -> ShiftSchedule {
    ShiftSchedule {
        id: Uuid::from_u128(1),
        employee_id: Uuid::from_u128(2),
        weekday,
        start_time: start,
        end_time: end,
        break_minutes,
        effective_from: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or(NaiveDate::MIN),
        effective_until: None,
    }
}

#[test]
fn day_shift_subtracts_the_unpaid_break() {
    let Some(start) = time(9, 0) else {
        assert!(false, "valid start time");
        return;
    };
    let Some(end) = time(18, 0) else {
        assert!(false, "valid end time");
        return;
    };
    let Some(workday) = date(2026, 12, 14) else {
        assert!(false, "valid workday");
        return;
    };
    match build_employee_shift(&schedule(1, start, end, 60), workday) {
        Some(value) => {
            assert_eq!(value.scheduled_work_minutes, 480);
            assert_eq!(value.break_minutes, 60);
            assert_eq!(value.breaks.len(), 1);
            assert!(!value.crosses_midnight());
        }
        None => assert!(false, "Monday schedule applies"),
    }
}

#[test]
fn overnight_shift_and_explicit_midnight_break_stay_on_one_workday() {
    let Some(workday) = date(2026, 12, 14) else {
        assert!(false, "valid workday");
        return;
    };
    let Some(start) = time(22, 0) else {
        assert!(false, "valid start time");
        return;
    };
    let Some(end) = time(6, 0) else {
        assert!(false, "valid end time");
        return;
    };
    match build_employee_shift(&schedule(1, start, end, 30), workday) {
        Some(value) => {
            assert_eq!(value.workday, workday);
            assert!(value.crosses_midnight());
            assert_eq!(value.starts_at.date_naive(), workday);
            assert_eq!(value.ends_at.date_naive(), workday + Duration::days(1));
            assert_eq!(value.scheduled_work_minutes, 450);
            assert_eq!(value.break_minutes, 30);
            assert_eq!(value.breaks.len(), 1);
        }
        None => assert!(false, "overnight schedule applies"),
    }
    let Some(shift_start) = workday.and_hms_opt(22, 0, 0).map(|naive| naive.and_utc()) else {
        assert!(false, "valid shift start");
        return;
    };
    let Some(shift_end) = (workday + Duration::days(1))
        .and_hms_opt(6, 0, 0)
        .map(|naive| naive.and_utc())
    else {
        assert!(false, "valid shift end");
        return;
    };
    let Some(midnight) = time(0, 0) else {
        assert!(false, "valid midnight time");
        return;
    };
    let explicit = break_windows(
        shift_start,
        shift_end,
        30,
        &[ShiftBreakSpec {
            start: midnight,
            duration_minutes: 30,
        }],
    );
    assert_eq!(explicit.len(), 1);
    match explicit.first() {
        Some(window) => {
            assert_eq!(window.start.date_naive(), workday + Duration::days(1));
            assert_eq!(window.unpaid_minutes, 30);
            assert_eq!(window.exact_seconds(), 1800);
        }
        None => assert!(false, "explicit break exists"),
    }
}

#[test]
fn weekday_and_effective_window_filter_schedules() {
    let Some(workday) = date(2026, 12, 15) else {
        assert!(false, "valid workday");
        return;
    };
    let Some(start) = time(9, 0) else {
        assert!(false, "valid start time");
        return;
    };
    let Some(end) = time(17, 0) else {
        assert!(false, "valid end time");
        return;
    };
    let base = schedule(1, start, end, 60);
    assert!(
        build_employee_shift(&base, workday).is_none(),
        "Tuesday is not Monday"
    );
    let mut sunday = base.clone();
    sunday.weekday = 0;
    let Some(sunday_date) = date(2026, 12, 20) else {
        assert!(false, "valid Sunday");
        return;
    };
    assert!(
        build_employee_shift(&sunday, sunday_date).is_some(),
        "0 maps to Sunday"
    );
    let mut expired = base;
    expired.effective_until = date(2026, 12, 1);
    assert!(
        build_employee_shift(&expired, workday).is_none(),
        "effective window filters"
    );
    assert!(weekday_matches(2, workday));
}
