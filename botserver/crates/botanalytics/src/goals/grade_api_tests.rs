//! Offline tests for the grade request contract (#3248).

use super::*;

fn change(score: Option<Option<f32>>, status: Option<Option<ObjectiveStatus>>) -> GradeChange {
    normalize_change(&GradeRequest {
        score,
        status,
        reason: None,
    })
    .unwrap_or(GradeChange {
        set_score: None,
        clear_score: false,
        set_status: None,
        clear_status: false,
    })
}

#[test]
fn a_present_number_sets_the_score_override() {
    let change = change(Some(Some(0.42)), None);

    assert_eq!(change.set_score, Some(0.42));
    assert!(!change.clear_score);
    assert!(!change.is_empty());
}

#[test]
fn a_null_score_clears_the_override() {
    let change = change(Some(None), None);

    assert_eq!(change.set_score, None);
    assert!(change.clear_score);
    assert!(!change.is_empty());
}

#[test]
fn an_absent_field_leaves_the_override_alone() {
    let change = change(None, None);

    assert!(change.is_empty());
}

#[test]
fn a_status_label_sets_and_a_null_clears() {
    let set = change(None, Some(Some(ObjectiveStatus::AtRisk)));
    assert_eq!(set.set_status, Some(ObjectiveStatus::AtRisk));
    assert!(!set.clear_status);

    let clear = change(None, Some(None));
    assert_eq!(clear.set_status, None);
    assert!(clear.clear_status);
}

#[test]
fn a_score_outside_zero_to_one_is_refused() {
    let error = normalize_change(&GradeRequest {
        score: Some(Some(42.0)),
        status: None,
        reason: None,
    });

    assert!(matches!(
        error,
        Err(GoalsError::Validation(code)) if code == "invalid_score"
    ));
}

#[test]
fn a_non_finite_score_is_refused() {
    assert!(normalize_change(&GradeRequest {
        score: Some(Some(f32::NAN)),
        status: None,
        reason: None,
    })
    .is_err());
}

#[test]
fn the_double_option_deserializer_distinguishes_absent_null_and_value() {
    let absent = serde_json::from_str::<GradeRequest>(r#"{}"#);
    let absent = absent.unwrap_or(GradeRequest {
        score: Some(Some(9.0)),
        status: None,
        reason: None,
    });
    assert_eq!(absent.score, None);

    let null = serde_json::from_str::<GradeRequest>(r#"{"score": null}"#);
    let null = null.unwrap_or(absent);
    assert_eq!(null.score, Some(None));

    let value = serde_json::from_str::<GradeRequest>(r#"{"score": 0.4, "status": "at_risk"}"#);
    let value = value.unwrap_or(null);
    assert_eq!(value.score, Some(Some(0.4)));
    assert_eq!(value.status, Some(Some(ObjectiveStatus::AtRisk)));
}
