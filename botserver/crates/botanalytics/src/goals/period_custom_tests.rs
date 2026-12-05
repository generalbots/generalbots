//! Executed tests for the custom period registry contract (#3250): field
//! validation, the overlap refusal and key immutability.

use chrono::NaiveDate;

use super::{
    ensure_key_immutable, find_overlap, spans_overlap, validate_custom_range, validate_key,
    validate_label, CustomPeriodInput,
};
use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    match NaiveDate::from_ymd_opt(year, month, day) {
        Some(value) => value,
        None => panic!("test date {year}-{month}-{day} must be valid"),
    }
}

fn code(error: GoalsError) -> &'static str {
    match error {
        GoalsError::InvalidPeriod { code, .. } => code,
        other => panic!("expected an invalid_period refusal, got {other:?}"),
    }
}

#[test]
fn a_custom_period_accepts_the_fiscal_range_from_the_issue() {
    let input = match CustomPeriodInput::validate(
        " Aug-Nov-2026 ",
        "Aug 15 – Nov 30",
        date(2026, 8, 15),
        date(2026, 11, 30),
        "America/Sao_Paulo",
    ) {
        Ok(input) => input,
        Err(error) => panic!("the fiscal range must validate: {error}"),
    };
    assert_eq!(input.key, "aug-nov-2026");
    assert_eq!(input.label, "Aug 15 – Nov 30");
    assert_eq!(input.start_date, date(2026, 8, 15));
    assert_eq!(input.end_date, date(2026, 11, 30));
    assert_eq!(input.timezone, "America/Sao_Paulo");
}

#[test]
fn keys_are_lowercase_bounded_and_identifier_safe() {
    assert_eq!(
        validate_key("Q2-2026").unwrap_or_default(),
        "q2-2026",
        "a key is canonicalized once"
    );
    for raw in ["", "   ", "current", "ALL", "rolling:quarter"] {
        assert!(
            validate_key(raw).is_err(),
            "{raw:?} must be refused as a key"
        );
    }
    for raw in ["aug nov", "aug/nov", "-leading", "aug@nov"] {
        assert_eq!(code(match validate_key(raw) {
            Ok(key) => panic!("{raw:?} must be refused, got {key}"),
            Err(error) => error,
        }), "key_charset");
    }
    let too_long = "a".repeat(51);
    assert_eq!(code(match validate_key(&too_long) {
        Ok(_) => panic!("51 characters must be refused"),
        Err(error) => error,
    }), "key_too_long");
    assert_eq!(code(match validate_key(" ") {
        Ok(_) => panic!("blank must be refused"),
        Err(error) => error,
    }), "key_required");
}

#[test]
fn labels_are_required_and_bounded() {
    assert_eq!(validate_label("  Fiscal 2026  ").ok(), Some("Fiscal 2026".to_string()));
    assert_eq!(code(match validate_label("   ") {
        Ok(_) => panic!("a blank label must be refused"),
        Err(error) => error,
    }), "label_required");
    let too_long = "x".repeat(201);
    assert_eq!(code(match validate_label(&too_long) {
        Ok(_) => panic!("201 characters must be refused"),
        Err(error) => error,
    }), "label_too_long");
}

#[test]
fn the_end_must_be_strictly_after_the_start() {
    assert!(validate_custom_range(date(2026, 8, 15), date(2026, 11, 30)).is_ok());
    for (start, end) in [
        (date(2026, 8, 15), date(2026, 8, 15)),
        (date(2026, 11, 30), date(2026, 8, 15)),
    ] {
        let error = match validate_custom_range(start, end) {
            Ok(()) => panic!("{start}..{end} must be refused"),
            Err(error) => error,
        };
        assert_eq!(code(error), "range_inverted");
    }
}

#[test]
fn an_overlapping_period_is_refused_by_key() {
    let existing = [
        ("q1-2026", date(2026, 1, 1), date(2026, 3, 31)),
        ("aug-nov-2026", date(2026, 8, 15), date(2026, 11, 30)),
    ];
    // The exact range and a touching range both collide (inclusive bounds).
    assert_eq!(
        find_overlap(date(2026, 8, 15), date(2026, 11, 30), existing, None),
        Some("aug-nov-2026".to_string())
    );
    assert_eq!(
        find_overlap(date(2026, 11, 30), date(2027, 1, 31), existing, None),
        Some("aug-nov-2026".to_string())
    );
    // A range that merely follows the existing one does not.
    assert_eq!(
        find_overlap(date(2026, 12, 1), date(2027, 2, 28), existing, None),
        None
    );
    // Editing a row is not blocked by itself, only by its neighbour.
    assert_eq!(
        find_overlap(
            date(2026, 8, 15),
            date(2026, 11, 30),
            existing,
            Some("aug-nov-2026")
        ),
        None
    );
    assert_eq!(
        find_overlap(
            date(2026, 3, 1),
            date(2026, 3, 31),
            existing,
            Some("aug-nov-2026")
        ),
        Some("q1-2026".to_string())
    );
    assert!(spans_overlap(
        date(2026, 1, 1),
        date(2026, 3, 31),
        date(2026, 3, 31),
        date(2026, 4, 30)
    ));
}

#[test]
fn a_key_change_is_refused_but_echoing_the_same_key_is_fine() {
    assert!(ensure_key_immutable("q3-2026", None).is_ok());
    assert!(ensure_key_immutable("q3-2026", Some("q3-2026")).is_ok());
    assert!(ensure_key_immutable("q3-2026", Some(" Q3-2026 ")).is_ok());
    let error = match ensure_key_immutable("q3-2026", Some("q4-2026")) {
        Ok(()) => panic!("a rename must be refused"),
        Err(error) => error,
    };
    match error {
        GoalsError::PeriodKeyImmutable { key } => assert_eq!(key, "q3-2026"),
        other => panic!("expected period_key_immutable, got {other:?}"),
    }
}

#[test]
fn an_unknown_timezone_is_a_field_error() {
    let error = match CustomPeriodInput::validate(
        "aug-nov-2026",
        "Fiscal",
        date(2026, 8, 15),
        date(2026, 11, 30),
        "Mars/Olympus",
    ) {
        Ok(_) => panic!("an unknown zone must be refused"),
        Err(error) => error,
    };
    assert_eq!(code(error), "timezone_invalid");
}
