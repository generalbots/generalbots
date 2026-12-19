//! Executed tests for the goal-run checkpoint policy (#3223).

use super::run_policy::*;
use super::scoring::ScoringType;

#[test]
fn the_demo_flag_is_off_by_default_and_off_for_unexpected_values() {
    assert!(!demo_flag(None));
    assert!(!demo_flag(Some("")));
    assert!(!demo_flag(Some("0")));
    assert!(!demo_flag(Some("no")));
    assert!(demo_flag(Some("1")));
    assert!(demo_flag(Some(" TRUE ")));
    assert!(demo_flag(Some("on")));
}

#[test]
fn run_mode_from_label_accepts_normalized_input_and_defaults_to_real() {
    assert_eq!(RunMode::from_label("demo"), RunMode::Demo);
    assert_eq!(RunMode::from_label(" DeMo "), RunMode::Demo);
    assert_eq!(RunMode::from_label("real"), RunMode::Real);
    assert_eq!(RunMode::from_label(" REAL "), RunMode::Real);
    assert_eq!(RunMode::from_label("anything-else"), RunMode::Real);
    assert_eq!(RunMode::from_label(""), RunMode::Real);
}

#[test]
fn persisted_run_modes_require_canonical_labels_and_reject_unknown_values() {
    // Persisted values are written by this crate in canonical lowercase; a
    // corrupt or newer-schema value must fail closed instead of becoming Real.
    assert_eq!(RunMode::parse_label("real"), Some(RunMode::Real));
    assert_eq!(RunMode::parse_label("demo"), Some(RunMode::Demo));
    for label in ["", "REAL", "DEMO", " real ", " DeMo ", "demo ", "future", "real-mode"] {
        assert_eq!(RunMode::parse_label(label), None, "label: {label:?}");
    }
}

#[test]
fn only_the_bots_own_tool_scheme_is_a_program() {
    assert_eq!(
        parse_program_ref("tool:restock"),
        Ok(ProgramRef {
            name: "restock".to_string()
        })
    );
    assert_eq!(
        parse_program_ref("  tool:cash-flow_2 ").map(|p| p.name),
        Ok("cash-flow_2".to_string())
    );
    assert_eq!(parse_program_ref(""), Err(ProgramRefError::Empty));
    assert_eq!(
        parse_program_ref("file:/etc/passwd"),
        Err(ProgramRefError::Unsupported)
    );
    assert_eq!(
        parse_program_ref("tool:../escape"),
        Err(ProgramRefError::InvalidName)
    );
    assert_eq!(
        parse_program_ref("tool:has space"),
        Err(ProgramRefError::InvalidName)
    );
}

#[test]
fn slots_are_stable_within_an_interval_and_always_advance() {
    let interval = 60;
    assert_eq!(slot_for(120, interval), slot_for(179, interval));
    assert_ne!(slot_for(179, interval), slot_for(180, interval));
    assert_eq!(slot_for(59, 0), 59);
    assert!(should_claim(None, 10));
    assert!(!should_claim(Some(10), 10), "same slot must not run twice");
    assert!(should_claim(Some(10), 11));
    assert!(!should_claim(Some(11), 10), "a late tick must not go back");
}

#[test]
fn timeout_and_interval_are_bounded() {
    assert_eq!(clamp_interval(0), MIN_INTERVAL_SECS);
    assert_eq!(clamp_interval(60), 60);
    assert_eq!(clamp_interval(u64::MAX), MAX_INTERVAL_SECS);
    assert_eq!(clamp_timeout(0), 1);
    assert_eq!(clamp_timeout(120), 120);
    assert_eq!(clamp_timeout(u64::MAX), MAX_TIMEOUT_SECS);
    assert!(MAX_CHECKPOINTS >= 10);
}

#[test]
fn output_is_capped_by_characters_not_bytes() {
    assert_eq!(truncate_output("abc", 3), "abc");
    assert_eq!(truncate_output("abcd", 3), "abc…");
    let long = "ç".repeat(10);
    let capped = truncate_output(&long, 4);
    assert_eq!(capped.chars().count(), 4 + 1);
}

#[test]
fn a_program_reports_its_value_as_json_or_a_bare_number() {
    assert_eq!(parse_outcome_value(r#"{"value": 42}"#), Some(42.0));
    assert_eq!(parse_outcome_value(r#"{"value": -3.5}"#), Some(-3.5));
    assert_eq!(
        parse_outcome_value("done:\n```json\n{\"value\": 2.5}\n```"),
        Some(2.5)
    );
    assert_eq!(parse_outcome_value(" 17.25 "), Some(17.25));
    assert_eq!(parse_outcome_value(r#"{"other": 1}"#), None);
    assert_eq!(parse_outcome_value(r#"{"value": "42"}"#), None);
    assert_eq!(parse_outcome_value("no numbers"), None);
    assert_eq!(parse_outcome_value("3.5 4.5"), None);
    assert_eq!(parse_outcome_value(""), None);
}

#[test]
fn demo_arithmetic_matches_the_retired_runner_rules() {
    assert_eq!(next_value(0.0, 10.0, 3.0), 3.0);
    assert_eq!(next_value(9.0, 10.0, 3.0), 10.0);
    assert_eq!(next_value(10.0, 10.0, 3.0), 10.0);
    assert_eq!(next_value(2.0, 10.0, 0.0), 2.0);
    assert!(!reached(9.0, 10.0));
    assert!(reached(10.0, 10.0));
    assert_eq!(progress_percent(0.0, 10.0, 0.0), 0);
    assert_eq!(progress_percent(0.0, 10.0, 5.0), 50);
    assert_eq!(progress_percent(0.0, 10.0, 12.0), 100);
    assert_eq!(progress_percent(5.0, 5.0, 5.0), 100);
}

#[test]
fn historical_completed_runs_are_flagged_without_restarting_automation() {
    // Linear 0 -> 100 completed at 45 is suspect.
    assert!(completion_is_suspect(
        "completed",
        ScoringType::Linear,
        0.0,
        Some(100.0),
        Some(45.0)
    ));
    assert!(!completion_is_suspect(
        "completed",
        ScoringType::Linear,
        0.0,
        Some(100.0),
        Some(100.0)
    ));
    // Reduction 60 -> 30 completed at 45 is suspect; 25 is a valid completion.
    assert!(completion_is_suspect(
        "completed",
        ScoringType::Inverse,
        60.0,
        Some(30.0),
        Some(45.0)
    ));
    assert!(!completion_is_suspect(
        "completed",
        ScoringType::Inverse,
        60.0,
        Some(30.0),
        Some(25.0)
    ));
    // A completed row with no measured value is suspect; running rows are not.
    assert!(completion_is_suspect(
        "completed",
        ScoringType::Linear,
        0.0,
        Some(100.0),
        None
    ));
    assert!(!completion_is_suspect(
        "running",
        ScoringType::Linear,
        0.0,
        Some(100.0),
        Some(45.0)
    ));
}
