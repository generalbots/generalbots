use super::*;
use chrono::NaiveDate;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("date")
}

#[test]
fn sent_quote_can_be_explicitly_accepted_before_expiry() {
    let status = evaluate_acceptance("sent", date(2026, 12, 31), date(2026, 12, 16))
        .expect("accept");
    assert_eq!(status, QuoteStatus::Accepted);
}

#[test]
fn revised_quote_can_be_accepted_only_explicitly() {
    assert!(requires_explicit_acceptance("revised"));
    let status = evaluate_acceptance("revised", date(2026, 12, 31), date(2026, 12, 16))
        .expect("explicit accept");
    assert_eq!(status, QuoteStatus::Accepted);
}

#[test]
fn expired_quote_is_not_accepted() {
    let err = evaluate_acceptance("sent", date(2026, 12, 15), date(2026, 12, 16))
        .expect_err("expired");
    assert!(matches!(err, QuoteTransitionError::Expired { .. }));
    assert_eq!(status_after_expired_accept("sent"), Some("expired"));
}

#[test]
fn already_terminal_quotes_cannot_be_accepted_again() {
    for status in ["accepted", "rejected", "converted", "expired"] {
        assert!(
            evaluate_acceptance(status, date(2026, 12, 31), date(2026, 12, 16)).is_err(),
            "{status} must not be accepted"
        );
    }
}

#[test]
fn a_past_expiry_date_never_rewrites_a_terminal_quote() {
    for status in ["accepted", "rejected", "converted"] {
        let err = evaluate_acceptance(status, date(2026, 12, 15), date(2026, 12, 16))
            .expect_err("terminal status must win over expiry");
        assert!(matches!(err, QuoteTransitionError::InvalidState { .. }));
        assert_eq!(status_after_expired_accept(status), None);
    }
}

#[test]
fn a_quote_is_still_acceptable_on_its_valid_until_date() {
    let status = evaluate_acceptance("sent", date(2026, 12, 16), date(2026, 12, 16))
        .expect("last valid day");
    assert_eq!(status, QuoteStatus::Accepted);
}

#[test]
fn unknown_status_is_refused() {
    assert!(matches!(
        evaluate_acceptance("mystery", date(2026, 12, 31), date(2026, 12, 16)),
        Err(QuoteTransitionError::UnknownStatus(_))
    ));
}

#[test]
fn accepted_and_converted_quotes_cannot_be_rejected() {
    assert!(evaluate_rejection("accepted").is_err());
    assert!(evaluate_rejection("converted").is_err());
    assert_eq!(
        evaluate_rejection("revised").expect("reject revised"),
        QuoteStatus::Rejected
    );
    assert_eq!(
        evaluate_rejection("expired").expect("close expired"),
        QuoteStatus::Rejected
    );
}

#[test]
fn status_round_trips_through_db_strings() {
    for status in [
        QuoteStatus::Draft,
        QuoteStatus::Sent,
        QuoteStatus::Revised,
        QuoteStatus::Accepted,
        QuoteStatus::Rejected,
        QuoteStatus::Expired,
        QuoteStatus::Converted,
    ] {
        assert_eq!(QuoteStatus::parse(status.as_str()), Some(status));
    }
}
