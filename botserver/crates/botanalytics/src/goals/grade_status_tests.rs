//! Offline tests for the status lifecycle and pace suggestions (#3248).

use super::*;

fn day(year: i32, month: u32, day_of_month: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day_of_month).unwrap_or(NaiveDate::MIN)
}

fn period() -> (NaiveDate, NaiveDate) {
    // A 30-day period, so "mid" is exactly one half.
    (day(2026, 1, 1), day(2026, 1, 31))
}

#[test]
fn the_lifecycle_allows_the_documented_transitions() {
    let allowed = [
        (ObjectiveStatus::Draft, ObjectiveStatus::Active),
        (ObjectiveStatus::Active, ObjectiveStatus::OnTrack),
        (ObjectiveStatus::Active, ObjectiveStatus::AtRisk),
        (ObjectiveStatus::Active, ObjectiveStatus::OffTrack),
        (ObjectiveStatus::OnTrack, ObjectiveStatus::AtRisk),
        (ObjectiveStatus::AtRisk, ObjectiveStatus::OffTrack),
        (ObjectiveStatus::OffTrack, ObjectiveStatus::OnTrack),
        (ObjectiveStatus::OnTrack, ObjectiveStatus::Completed),
        (ObjectiveStatus::Active, ObjectiveStatus::Cancelled),
        (ObjectiveStatus::OffTrack, ObjectiveStatus::Completed),
    ];

    for (from, to) in allowed {
        assert!(
            validate_transition(from, to).is_ok(),
            "{from:?} -> {to:?} must be allowed"
        );
    }
}

#[test]
fn illegal_transitions_are_rejected_with_both_ends() {
    let rejected = [
        (ObjectiveStatus::Draft, ObjectiveStatus::OnTrack),
        (ObjectiveStatus::Draft, ObjectiveStatus::Completed),
        (ObjectiveStatus::Completed, ObjectiveStatus::OnTrack),
        (ObjectiveStatus::Completed, ObjectiveStatus::Active),
        (ObjectiveStatus::Cancelled, ObjectiveStatus::Active),
        (ObjectiveStatus::Active, ObjectiveStatus::Draft),
    ];

    for (from, to) in rejected {
        let error = validate_transition(from, to).err();
        assert!(error.is_some(), "{from:?} -> {to:?} must be rejected");
        let error = error.unwrap_or(TransitionError { from, to });
        assert_eq!(error.from, from);
        assert_eq!(error.to, to);
    }
}

#[test]
fn re_applying_the_current_status_is_always_legal() {
    for status in [
        ObjectiveStatus::Draft,
        ObjectiveStatus::Active,
        ObjectiveStatus::OnTrack,
        ObjectiveStatus::AtRisk,
        ObjectiveStatus::OffTrack,
        ObjectiveStatus::Completed,
        ObjectiveStatus::Cancelled,
    ] {
        assert!(validate_transition(status, status).is_ok());
    }
}

#[test]
fn the_legacy_behind_label_is_off_track() {
    assert_eq!(
        canonical(ObjectiveStatus::Behind),
        ObjectiveStatus::OffTrack
    );
    // A legacy row may be moved on like an off_track objective.
    assert!(validate_transition(ObjectiveStatus::Behind, ObjectiveStatus::AtRisk).is_ok());
    assert!(validate_transition(ObjectiveStatus::OffTrack, ObjectiveStatus::Behind).is_ok());
}

#[test]
fn pace_is_the_elapsed_share_of_the_period() {
    let (start, end) = period();

    assert_eq!(
        expected_score(Some(start), Some(end), day(2026, 1, 1)),
        Some(0.0)
    );
    // Day 45 of 90 → halfway.
    assert_eq!(
        expected_score(Some(start), Some(end), day(2026, 1, 16)),
        Some(0.5)
    );
    // Both ends clamp.
    assert_eq!(
        expected_score(Some(start), Some(end), day(2025, 12, 1)),
        Some(0.0)
    );
    assert_eq!(
        expected_score(Some(start), Some(end), day(2026, 2, 1)),
        Some(1.0)
    );
    // A missing or empty period has no pace.
    assert_eq!(expected_score(None, None, day(2026, 1, 16)), None);
    assert_eq!(
        expected_score(Some(start), Some(start), day(2026, 1, 16)),
        None
    );
}

#[test]
fn the_badge_follows_the_score_against_the_pace() {
    // On pace.
    assert_eq!(
        status_from_signals(0.5, 0.5, false),
        ObjectiveStatus::OnTrack
    );
    // Slightly behind (gap -0.10) is at risk.
    assert_eq!(
        status_from_signals(0.4, 0.5, false),
        ObjectiveStatus::AtRisk
    );
    // Far behind (gap -0.30) is off track.
    assert_eq!(
        status_from_signals(0.2, 0.5, false),
        ObjectiveStatus::OffTrack
    );
    // A full score is complete regardless of the pace.
    assert_eq!(
        status_from_signals(1.0, 0.5, false),
        ObjectiveStatus::Completed
    );
    // A missed period is off track, never "on track" forever.
    assert_eq!(
        status_from_signals(0.8, 1.0, true),
        ObjectiveStatus::OffTrack
    );
    assert_eq!(
        status_from_signals(1.0, 0.4, true),
        ObjectiveStatus::Completed
    );
}

#[test]
fn derived_writes_never_reopen_a_closed_or_unstarted_objective() {
    assert_eq!(
        next_status(ObjectiveStatus::Draft, 1.0, Some(0.5), false),
        None
    );
    assert_eq!(
        next_status(ObjectiveStatus::Completed, 0.2, Some(0.5), false),
        None
    );
    assert_eq!(
        next_status(ObjectiveStatus::Cancelled, 0.2, Some(0.5), false),
        None
    );
    // A tracking objective only yields a write when the badge changes.
    assert_eq!(
        next_status(ObjectiveStatus::OnTrack, 0.5, Some(0.5), false),
        None
    );
    assert_eq!(
        next_status(ObjectiveStatus::OnTrack, 0.2, Some(0.5), false),
        Some(ObjectiveStatus::OffTrack)
    );
    // The legacy label is normalized by a derived write.
    assert_eq!(
        next_status(ObjectiveStatus::Behind, 0.5, Some(0.5), false),
        Some(ObjectiveStatus::OnTrack)
    );
}

#[test]
fn the_suggestion_covers_start_middle_and_end_of_the_period() {
    let (start, end) = period();

    let at_start = suggest_grade(Some(start), Some(end), 0.0, day(2026, 1, 1));
    let at_start = at_start.unwrap_or(GradeSuggestion {
        expected_score: -1.0,
        actual_score: -1.0,
        gap: 0.0,
        suggested_status: ObjectiveStatus::Cancelled,
        period_fraction: 0.0,
        days_elapsed: 0,
        days_total: 0,
    });
    assert_eq!(at_start.expected_score, 0.0);
    assert_eq!(at_start.gap, 0.0);
    assert_eq!(at_start.suggested_status, ObjectiveStatus::OnTrack);

    let middle = suggest_grade(Some(start), Some(end), 0.4, day(2026, 1, 16));
    let middle = middle.unwrap_or(at_start);
    assert_eq!(middle.expected_score, 0.5);
    assert_eq!(middle.suggested_status, ObjectiveStatus::AtRisk);
    assert!(middle.gap < 0.0);

    let at_end = suggest_grade(Some(start), Some(end), 0.3, day(2026, 1, 31));
    let at_end = at_end.unwrap_or(at_start);
    assert_eq!(at_end.expected_score, 1.0);
    assert_eq!(at_end.suggested_status, ObjectiveStatus::OffTrack);
}

#[test]
fn a_suggestion_before_the_period_proposes_draft() {
    let (start, end) = period();

    let suggestion = suggest_grade(Some(start), Some(end), 0.9, day(2025, 12, 20));

    let suggestion = suggestion.unwrap_or(GradeSuggestion {
        expected_score: -1.0,
        actual_score: -1.0,
        gap: 0.0,
        suggested_status: ObjectiveStatus::Cancelled,
        period_fraction: 0.0,
        days_elapsed: 0,
        days_total: 0,
    });
    assert_eq!(suggestion.suggested_status, ObjectiveStatus::Draft);
    assert_eq!(suggestion.days_elapsed, 0);
    assert_eq!(suggestion.days_total, 30);
}

#[test]
fn a_suggestion_needs_a_usable_period() {
    assert!(suggest_grade(None, None, 0.5, day(2026, 1, 16)).is_none());
    let (start, _) = period();
    assert!(suggest_grade(Some(start), Some(start), 0.5, day(2026, 1, 16)).is_none());
}

#[test]
fn a_manual_score_is_validated_not_silently_clamped() {
    assert_eq!(manual_score(0.0), Ok(0.0));
    assert_eq!(manual_score(0.42), Ok(0.42));
    assert_eq!(manual_score(1.0), Ok(1.0));
    assert_eq!(manual_score(1.4), Err(ScoreError::OutOfRange));
    assert_eq!(manual_score(-0.1), Err(ScoreError::OutOfRange));
    assert_eq!(manual_score(f32::NAN), Err(ScoreError::NotFinite));
}

#[test]
fn the_source_says_whether_a_human_decided() {
    assert_eq!(effective_score(0.5, None), (0.5, ScoreSource::Derived));
    assert_eq!(effective_score(0.5, Some(0.3)), (0.3, ScoreSource::Manual));

    assert_eq!(
        effective_status(ObjectiveStatus::OnTrack, None),
        (ObjectiveStatus::OnTrack, StatusSource::Derived)
    );
    assert_eq!(
        effective_status(ObjectiveStatus::OnTrack, Some(ObjectiveStatus::AtRisk)),
        (ObjectiveStatus::AtRisk, StatusSource::Manual)
    );
}


#[test]
fn key_result_status_uses_unrounded_attainment() {
    let nearly_done = KeyResultScoreInput::new(ScoringType::Linear, 0.0, 100.0, 99.999, 1.0);
    assert_eq!(key_result_status_for_input(&nearly_done), KRStatus::InProgress);
    let done = KeyResultScoreInput::new(ScoringType::Linear, 0.0, 100.0, 100.0, 1.0);
    assert_eq!(key_result_status_for_input(&done), KRStatus::Completed);
    let reduction = KeyResultScoreInput::new(ScoringType::Inverse, 60.0, 30.0, 45.0, 1.0);
    assert_eq!(key_result_status_for_input(&reduction), KRStatus::InProgress);
    let reduction_done = KeyResultScoreInput::new(ScoringType::Inverse, 60.0, 30.0, 30.0, 1.0);
    assert_eq!(key_result_status_for_input(&reduction_done), KRStatus::Completed);
}

#[test]
fn effective_status_filters_match_legacy_and_manual_labels() {
    assert!(status_filter_matches(ObjectiveStatus::AtRisk, "at_risk"));
    assert!(!status_filter_matches(ObjectiveStatus::AtRisk, "on_track"));
    assert!(status_filter_matches(ObjectiveStatus::OffTrack, "behind"));
    assert!(status_filter_matches(ObjectiveStatus::Behind, "off_track"));
    assert!(status_filter_matches(ObjectiveStatus::Completed, "completed"));
    assert!(status_filter_matches(ObjectiveStatus::OnTrack, "all"));
    assert!(!status_filter_matches(ObjectiveStatus::Draft, "not-a-status"));
}

#[test]
fn reduction_key_result_status_uses_unrounded_attainment() {
    let nearly_there = KeyResultScoreInput::new(ScoringType::Inverse, 60.0, 30.0, 30.001, 1.0);
    assert_eq!(
        key_result_status_for_input(&nearly_there),
        KRStatus::InProgress
    );
    let done = KeyResultScoreInput::new(ScoringType::Inverse, 60.0, 30.0, 30.0, 1.0);
    assert_eq!(key_result_status_for_input(&done), KRStatus::Completed);
    let missing = KeyResultScoreInput::new(ScoringType::Inverse, 60.0, 30.0, f64::NAN, 1.0);
    assert_eq!(key_result_status_for_input(&missing), KRStatus::NotStarted);
}

#[test]
fn status_filter_is_case_insensitive_and_trims_known_labels() {
    assert!(status_filter_matches(ObjectiveStatus::Behind, " OFF_TRACK "));
    assert!(status_filter_matches(ObjectiveStatus::Cancelled, "Cancelled"));
    assert!(!status_filter_matches(ObjectiveStatus::Behind, "completed"));
    assert!(status_filter_matches(ObjectiveStatus::AtRisk, ""));
}
