use super::*;

fn definition() -> SampleInput {
    SampleInput {
        numerator: RESOLVED.to_owned(),
        denominator: TOTAL.to_owned(),
        team_id: Some(Uuid::from_u128(13)),
        days: 7,
        timezone: "America/New_York".to_owned(),
    }
}

#[test]
fn resolution_rate_sums_counts_before_dividing() -> Result<(), Box<dyn std::error::Error>> {
    let now = DateTime::parse_from_rfc3339("2026-03-10T12:00:00Z")?.to_utc();
    let period = period(&definition(), now).ok_or("invalid fixture period")?;
    let date = period.from;
    let next_date = date.succ_opt().ok_or("invalid fixture date")?;
    let sample = summarize(period, now, vec![
        DayCount { date, numerator: 9, denominator: 10, latest_update: Some(now) },
        DayCount { date: next_date, numerator: 1, denominator: 2, latest_update: Some(now) },
    ]);
    assert!(matches!(sample, Sample::Ready(Counts {
        numerator: 10, denominator: 12, value: Some(value), ..
    }) if (value * 10_000.0).round() == 8333.0));
    Ok(())
}

#[test]
fn last_seven_complete_calendar_days_follow_daylight_saving_time() -> Result<(), Box<dyn std::error::Error>> {
    let now = Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).single().ok_or("invalid fixture instant")?;
    let period = period(&definition(), now).ok_or("invalid fixture period")?;
    assert_eq!(period.from.to_string(), "2026-03-03");
    assert_eq!(period.until.to_string(), "2026-03-10");
    assert_eq!((period.until_utc - period.from_utc).num_hours(), 167);
    assert!(matches!(summarize(period, now, vec![]), Sample::ZeroDenominator(Counts {
        numerator: 0, denominator: 0, value: None, ..
    })));
    Ok(())
}

#[test]
fn only_count_subsets_with_a_compatible_denominator_are_accepted() {
    let mut input = definition();
    assert!(input.compatible());
    input.denominator = RESOLVED.to_owned();
    assert!(!input.compatible());
    input.denominator = "removed-source".to_owned();
    assert!(!input.compatible());
    input.timezone = "not/an-iana-zone".to_owned();
    assert!(!input.valid_period());
}
