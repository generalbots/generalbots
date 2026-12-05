//! Executed tests for the rollover's next-window derivation (#3250).
//!
//! The derivation is pure, so the target a preview shows is exactly the target
//! the confirm creates, for both a preset cycle and a custom fiscal range.

use chrono::NaiveDate;

use super::derive_next;
use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    match NaiveDate::from_ymd_opt(year, month, day) {
        Some(value) => value,
        None => panic!("test date {year}-{month}-{day} must be valid"),
    }
}

fn window(
    key: &str,
    source: PeriodSource,
    start: NaiveDate,
    end: NaiveDate,
) -> PeriodWindow {
    PeriodWindow {
        key: key.to_string(),
        label: key.to_string(),
        source,
        rule: None,
        start_date: start,
        end_date: end,
        timezone: "America/Sao_Paulo".to_string(),
        is_current: true,
        next_start_date: start,
        next_end_date: end,
    }
}

fn code(error: GoalsError) -> &'static str {
    match error {
        GoalsError::InvalidPeriod { code, .. } => code,
        GoalsError::RollRefused { code } => code,
        other => panic!("expected a typed period refusal, got {other:?}"),
    }
}

#[test]
fn a_preset_rolls_to_the_next_preset() {
    let q2 = window(
        "q2-2026",
        PeriodSource::Preset,
        date(2026, 4, 1),
        date(2026, 6, 30),
    );
    let derived = match derive_next(&q2, None, None) {
        Ok(value) => value,
        Err(error) => panic!("q2 must roll: {error}"),
    };
    assert_eq!(derived.0, "q3-2026");
    assert_eq!(derived.2, date(2026, 7, 1));
    assert_eq!(derived.3, date(2026, 9, 30));

    let q4 = window(
        "q4-2026",
        PeriodSource::Preset,
        date(2026, 10, 1),
        date(2026, 12, 31),
    );
    let derived = match derive_next(&q4, None, None) {
        Ok(value) => value,
        Err(error) => panic!("q4 must roll: {error}"),
    };
    assert_eq!(derived.0, "q1-2027");
    assert_eq!(derived.2, date(2027, 1, 1));
    assert_eq!(derived.3, date(2027, 3, 31));
}

#[test]
fn a_custom_range_rolls_to_the_same_length() {
    let fiscal = window(
        "aug-nov-2026",
        PeriodSource::Custom,
        date(2026, 8, 15),
        date(2026, 11, 30),
    );
    let derived = match derive_next(&fiscal, None, Some("Dec – Mar")) {
        Ok(value) => value,
        Err(error) => panic!("the fiscal range must roll: {error}"),
    };
    assert_eq!(derived.0, "next-aug-nov-2026");
    assert_eq!(derived.1, "Dec – Mar");
    assert_eq!(derived.2, date(2026, 12, 1));
    assert_eq!(
        super::super::period_rule::span_days(derived.2, derived.3),
        super::super::period_rule::span_days(fiscal.start_date, fiscal.end_date)
    );
}

#[test]
fn a_calendar_rule_derives_a_whole_unit_after_the_source() {
    let fiscal = window(
        "aug-nov-2026",
        PeriodSource::Custom,
        date(2026, 8, 15),
        date(2026, 11, 30),
    );
    let derived = match derive_next(&fiscal, Some("rolling:quarter"), None) {
        Ok(value) => value,
        Err(error) => panic!("the calendar rule must derive: {error}"),
    };
    assert_eq!(derived.2, date(2027, 1, 1));
    assert_eq!(derived.3, date(2027, 3, 31));

    let derived = match derive_next(&fiscal, Some("rolling:days:30"), None) {
        Ok(value) => value,
        Err(error) => panic!("the trailing rule must derive: {error}"),
    };
    assert_eq!(derived.2, date(2026, 12, 1));
    assert_eq!(super::super::period_rule::span_days(derived.2, derived.3), 30);
}

#[test]
fn an_unknown_rule_or_unrollable_key_is_refused() {
    let fiscal = window(
        "aug-nov-2026",
        PeriodSource::Custom,
        date(2026, 8, 15),
        date(2026, 11, 30),
    );
    let error = match derive_next(&fiscal, Some("rolling:fortnight"), None) {
        Ok(_) => panic!("an unknown rule must be refused"),
        Err(error) => error,
    };
    assert_eq!(code(error), "rule_invalid");

    let long_key = window(
        &"a".repeat(50),
        PeriodSource::Custom,
        date(2026, 8, 15),
        date(2026, 11, 30),
    );
    let error = match derive_next(&long_key, None, None) {
        Ok(_) => panic!("a derived key over the limit must be refused"),
        Err(error) => error,
    };
    assert_eq!(code(error), "key_too_long");
}
