//! Offline tests for the OKR scoring contract (#3248).

use super::*;

fn day(year: i32, month: u32, day_of_month: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day_of_month).unwrap_or(NaiveDate::MIN)
}

fn linear(start: f64, target: f64, current: f64, weight: f64) -> KeyResultScoreInput {
    KeyResultScoreInput::new(ScoringType::Linear, start, target, current, weight)
}

fn score_of(inputs: &[KeyResultScoreInput]) -> f32 {
    objective_score(inputs, None, day(2026, 6, 30)).score
}

#[test]
fn equal_weights_average_the_key_result_scores() {
    let inputs = [
        linear(0.0, 100.0, 100.0, 1.0),
        linear(0.0, 100.0, 50.0, 1.0),
        linear(0.0, 100.0, 0.0, 1.0),
    ];

    let result = objective_score(&inputs, None, day(2026, 6, 30));

    assert_eq!(result.score, 0.5);
    assert_eq!(result.scored, 3);
    assert_eq!(result.total_weight, 3.0);
}

#[test]
fn unequal_weights_shift_the_mean_towards_the_heavy_key_result() {
    // 1.0 * 3 + 0.0 * 1 = 3 / 4 = 0.75
    let inputs = [linear(0.0, 100.0, 100.0, 3.0), linear(0.0, 100.0, 0.0, 1.0)];

    assert_eq!(score_of(&inputs), 0.75);
}

#[test]
fn a_zero_or_negative_weight_contributes_nothing() {
    let inputs = [
        linear(0.0, 100.0, 100.0, 1.0),
        linear(0.0, 100.0, 0.0, 0.0),
        linear(0.0, 100.0, 0.0, -5.0),
    ];

    let result = objective_score(&inputs, None, day(2026, 6, 30));

    assert_eq!(result.score, 1.0);
    assert_eq!(result.scored, 1);
    assert_eq!(result.total_weight, 1.0);
}

#[test]
fn an_objective_without_a_usable_weight_scores_zero() {
    let inputs = [linear(0.0, 100.0, 100.0, 0.0)];
    assert_eq!(score_of(&inputs), 0.0);
    assert_eq!(score_of(&[]), 0.0);
    assert_eq!(ObjectiveScore::ZERO.score, 0.0);
}

#[test]
fn a_linear_key_result_clamps_below_start_and_above_target() {
    let below = KeyResultScoreInput::new(ScoringType::Linear, 10.0, 110.0, 5.0, 1.0);
    let above = KeyResultScoreInput::new(ScoringType::Linear, 10.0, 110.0, 130.0, 1.0);
    let mid = KeyResultScoreInput::new(ScoringType::Linear, 10.0, 110.0, 60.0, 1.0);

    assert_eq!(key_result_score(&below), 0.0);
    assert_eq!(key_result_score(&above), 1.0);
    assert_eq!(key_result_score(&mid), 0.5);
}

#[test]
fn a_percentage_key_result_is_measured_against_its_target_only() {
    // The start value is deliberately ignored: a percentage metric is already
    // expressed as a share of the goal.
    let input = KeyResultScoreInput::new(ScoringType::Percentage, 40.0, 80.0, 40.0, 1.0);
    assert_eq!(key_result_score(&input), 0.5);

    let full = KeyResultScoreInput::new(ScoringType::Percentage, 0.0, 80.0, 80.0, 1.0);
    assert_eq!(key_result_score(&full), 1.0);
}

#[test]
fn an_inverse_key_result_scores_a_decrease() {
    // Churn from 100 down to 20: 60 is halfway, 20 is complete, 5 overshoots.
    let halfway = KeyResultScoreInput::new(ScoringType::Inverse, 100.0, 20.0, 60.0, 1.0);
    let done = KeyResultScoreInput::new(ScoringType::Inverse, 100.0, 20.0, 20.0, 1.0);
    let overshoot = KeyResultScoreInput::new(ScoringType::Inverse, 100.0, 20.0, 5.0, 1.0);
    let worse = KeyResultScoreInput::new(ScoringType::Inverse, 100.0, 20.0, 140.0, 1.0);

    assert_eq!(key_result_score(&halfway), 0.5);
    assert_eq!(key_result_score(&done), 1.0);
    assert_eq!(key_result_score(&overshoot), 1.0);
    assert_eq!(key_result_score(&worse), 0.0);
}

#[test]
fn a_binary_key_result_is_all_or_nothing() {
    let missing = KeyResultScoreInput::new(ScoringType::Binary, 0.0, 1.0, 0.0, 1.0);
    let met = KeyResultScoreInput::new(ScoringType::Binary, 0.0, 1.0, 1.0, 1.0);

    assert_eq!(key_result_score(&missing), 0.0);
    assert_eq!(key_result_score(&met), 1.0);
}

#[test]
fn scores_are_rounded_to_four_decimals() {
    let third = KeyResultScoreInput::new(ScoringType::Linear, 0.0, 3.0, 1.0, 1.0);
    let two_thirds = KeyResultScoreInput::new(ScoringType::Linear, 0.0, 3.0, 2.0, 1.0);

    assert_eq!(key_result_score(&third), 0.3333);
    assert_eq!(key_result_score(&two_thirds), 0.6667);
    assert_eq!(round_score(0.123_456), 0.123_5);
}

#[test]
fn a_zero_span_cannot_be_interpolated() {
    let reached_target = KeyResultScoreInput::new(ScoringType::Linear, 5.0, 5.0, 5.0, 1.0);
    let below_target = KeyResultScoreInput::new(ScoringType::Linear, 5.0, 5.0, 4.0, 1.0);
    let inverse_met = KeyResultScoreInput::new(ScoringType::Inverse, 5.0, 5.0, 5.0, 1.0);

    assert_eq!(key_result_score(&reached_target), 1.0);
    assert_eq!(key_result_score(&below_target), 0.0);
    assert_eq!(key_result_score(&inverse_met), 1.0);
}

#[test]
fn a_non_finite_value_scores_zero_instead_of_poisoning_the_objective() {
    let input = KeyResultScoreInput::new(ScoringType::Linear, 0.0, 100.0, f64::NAN, 1.0);

    assert_eq!(key_result_score(&input), 0.0);
    assert_eq!(round_score(f64::INFINITY), 0.0);
    // An infinite weight is treated like a broken weight, not like "wins".
    let weighted = KeyResultScoreInput::new(ScoringType::Linear, 0.0, 100.0, 100.0, f64::INFINITY);
    assert_eq!(score_of(&[weighted]), 0.0);
}

#[test]
fn nothing_is_earned_before_the_period_starts() {
    let inputs = [linear(0.0, 100.0, 100.0, 1.0)];

    let before = objective_score(&inputs, Some(day(2026, 7, 1)), day(2026, 6, 30));
    let on_start = objective_score(&inputs, Some(day(2026, 6, 30)), day(2026, 6, 30));

    assert_eq!(before.score, 0.0);
    // The counted key results are still reported, so a UI can say "1 KR".
    assert_eq!(before.scored, 1);
    assert_eq!(on_start.score, 1.0);
}

#[test]
fn stored_progress_becomes_a_score() {
    assert_eq!(score_from_progress(45.0), 0.45);
    assert_eq!(score_from_progress(0.0), 0.0);
    assert_eq!(score_from_progress(100.0), 1.0);
    assert_eq!(score_from_progress(140.0), 1.0);
}

#[test]
fn scoring_type_labels_round_trip_and_default_to_linear() {
    for (label, expected) in [
        ("linear", ScoringType::Linear),
        ("percentage", ScoringType::Percentage),
        ("inverse", ScoringType::Inverse),
        ("binary", ScoringType::Binary),
    ] {
        assert_eq!(ScoringType::from_label(label), expected);
        assert_eq!(expected.as_str(), label);
    }
    assert_eq!(ScoringType::from_label("fibonacci"), ScoringType::Linear);
}


#[test]
fn a_reduction_goal_scores_progress_toward_its_lower_target() {
    // Retail stock cover: 60 days down to 30.
    let scoring = ScoringType::Inverse;
    let values = [75.0, 45.0, 30.0, 25.0];
    let expected_scores = [0.0, 0.5, 1.0, 1.0];
    let expected_reached = [false, false, true, true];
    let expected_progress = [0u8, 50, 100, 100];
    for (index, value) in values.into_iter().enumerate() {
        let input = KeyResultScoreInput::new(scoring, 60.0, 30.0, value, 1.0);
        assert_eq!(key_result_score(&input), expected_scores[index], "score at {value}");
        assert_eq!(
            key_result_reached(scoring, 60.0, 30.0, value),
            expected_reached[index],
            "reached at {value}"
        );
        assert_eq!(
            key_result_progress_percent(scoring, 60.0, 30.0, value),
            expected_progress[index],
            "progress at {value}"
        );
    }
}

#[test]
fn growth_progress_uses_the_shared_scoring_rules() {
    let input = KeyResultScoreInput::new(ScoringType::Linear, 40.0, 100.0, 70.0, 1.0);
    assert_eq!(key_result_score(&input), 0.5);
    assert!(!key_result_reached(ScoringType::Linear, 40.0, 100.0, 70.0));
    assert_eq!(key_result_progress_percent(ScoringType::Linear, 40.0, 100.0, 70.0), 50);
}

#[test]
fn binary_missing_and_near_threshold_values_do_not_complete_early() {
    assert!(!key_result_reached(ScoringType::Binary, 0.0, 1.0, 0.0));
    assert!(key_result_reached(ScoringType::Binary, 0.0, 1.0, 1.0));
    // Missing evidence is not a measured value and never reaches the target.
    assert!(!key_result_reached(ScoringType::Linear, 0.0, 100.0, f64::NAN));
    assert!(!key_result_reached(ScoringType::Inverse, 60.0, 30.0, f64::NAN));

    // 99.999 attains 0.99999 of a linear target, which rounds to 1.0 for
    // display but has not reached the target for stopping.
    let nearly_done = KeyResultScoreInput::new(ScoringType::Linear, 0.0, 100.0, 99.999, 1.0);
    assert_eq!(key_result_score(&nearly_done), 1.0);
    assert!(!key_result_reached(ScoringType::Linear, 0.0, 100.0, 99.999));

    // 30.001 on a reduction goal is similarly not at 30 yet.
    let nearly_there = KeyResultScoreInput::new(ScoringType::Inverse, 60.0, 30.0, 30.001, 1.0);
    assert_eq!(key_result_score(&nearly_there), 1.0);
    assert!(!key_result_reached(ScoringType::Inverse, 60.0, 30.0, 30.001));
}

#[test]
fn reduction_completion_and_progress_share_direction_and_unrounded_threshold() {
    // Display progress rounds up near the target, but only the exact (or
    // overshooting) value completes the reduction.
    assert_eq!(key_result_progress_percent(ScoringType::Inverse, 60.0, 30.0, 30.001), 100);
    assert!(!key_result_reached(ScoringType::Inverse, 60.0, 30.0, 30.001));
    assert!(key_result_reached(ScoringType::Inverse, 60.0, 30.0, 30.0));
    assert!(key_result_reached(ScoringType::Inverse, 60.0, 30.0, 25.0));

    // A linear key result with a lower target uses the same direction.
    assert_eq!(key_result_progress_percent(ScoringType::Linear, 60.0, 30.0, 45.0), 50);
    assert!(!key_result_reached(ScoringType::Linear, 60.0, 30.0, 30.001));
    assert!(key_result_reached(ScoringType::Linear, 60.0, 30.0, 30.0));

    // Missing/non-finite evidence never reads as complete.
    assert_eq!(key_result_progress_percent(ScoringType::Inverse, 60.0, 30.0, f64::NAN), 0);
    assert!(!key_result_reached(ScoringType::Inverse, 60.0, 30.0, f64::INFINITY));
    assert!(!key_result_reached(ScoringType::Linear, 0.0, 100.0, f64::NEG_INFINITY));
}
