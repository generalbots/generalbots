//! Offline tests for the effective dashboard aggregate (#4219).

use super::*;

fn view(status: ObjectiveStatus, score: f32) -> ObjectiveGradeView {
    ObjectiveGradeView {
        derived_score: score,
        score,
        score_source: ScoreSource::Derived,
        status,
        status_source: StatusSource::Derived,
        pace: None,
        grade: None,
        suggestion: None,
        key_results: 1,
    }
}

#[test]
fn tile_counts_and_average_derive_from_effective_views() {
    let views = vec![
        view(ObjectiveStatus::OnTrack, 0.4),
        view(ObjectiveStatus::AtRisk, 0.4),
        view(ObjectiveStatus::Completed, 1.0),
        view(ObjectiveStatus::Cancelled, 0.0),
    ];
    let (total, completed, at_risk, average) = summarize_views(&views);
    assert_eq!(total, 4);
    assert_eq!(completed, 1);
    assert_eq!(at_risk, 1);
    assert_eq!(average, 0.45);

    let (empty_total, _, _, empty_average) = summarize_views(&[]);
    assert_eq!(empty_total, 0);
    assert_eq!(empty_average, 0.0);
}
